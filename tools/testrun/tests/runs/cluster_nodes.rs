// SPDX-License-Identifier: MIT
//! The placement on cluster nodes (mitcad#2870), with fake nodes.
//!
//! Two nodes listed at loopback addresses of their own (127.0.0.2 and
//! 127.0.0.3), each with a fake agent of this test answering on a port of
//! its own (`MITCAD_CLUSTER_AGENT_PORT`), and a fake `ssh` first on the
//! `PATH` that runs the node's command here: a node's tests run on this
//! machine, but the runner places them, counts them and reports them as
//! the node's. The build tree: six short tests, a fixture's setup and a
//! test that needs it, a RUN_SERIAL test and four UI entries.
//!
//! - Nodes first (the default): every test that may leave the machine of
//!   the run runs on a node, the fixture's setup and the RUN_SERIAL test
//!   here, and the four UI entries two on each node.
//! - The fallback: with both nodes' processors full (their agents tell
//!   100 % load) no node admits a test and everything runs here.
//! - `MITCAD_CLUSTER_LOCAL_FIRST=1` keeps the old order, and the report
//!   says so.
//! - A node left out while it runs tests (mitcad#3517): node-a's ssh
//!   ends without an answer once its probe has passed (the fake `ssh`
//!   says the connection closed), node-b answers but its processors are
//!   full, so no node is ever idle for the tests that come back. They run
//!   here and the run finishes; before, they waited for an idle node and
//!   the run slept for good.
//! - Two tests that fail on nodes at 80 % load (mitcad#7480) run again once
//!   a host is calm: the one that passes then gets the timing-sensitive
//!   mark in the profiles, the one that fails again does not, and the run
//!   reports both failures.
//!
//! The ctest and cmake to run: `MITCAD_TESTRUN_CTEST` and
//! `MITCAD_TESTRUN_CMAKE` (the build's own), else `ctest` and `cmake` on
//! the PATH. Linux only: the other loopback addresses are not there on
//! macOS, and the cluster is a Linux check's.
#![cfg(target_os = "linux")]

use std::collections::BTreeMap;
use std::fs;
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::tree::{bracket, program, reading, scratch, serve};

/// The nodes' addresses and names.
const NODES: [(&str, &str); 2] = [("127.0.0.2", "node-a"), ("127.0.0.3", "node-b")];
/// How long a run may take before it counts as hung and is killed (each
/// run here takes seconds).
const RUN_WAIT: Duration = Duration::from_secs(180);

/// The build tree: each test sleeps a second.
fn build_tree(root: &Path, cmake: &str) {
    let cmake = bracket(Path::new(cmake));
    // The first leaves a folder in its temporary folder, as a test whose
    // Qt temporary folder is not removed (mitcad#4615).
    let mut tests = String::from(
        "add_test([==[fake.1]==] sh -c [==[mkdir \"$TMPDIR/Mitcad-left\" && echo x > \"$TMPDIR/Mitcad-left/file\" && sleep 1]==])\n",
    );
    let mut add = |name: &str| {
        tests.push_str(&format!("add_test([==[{name}]==] {cmake} -E sleep 1)\n"));
    };
    for i in 2..=6 {
        add(&format!("fake.{i}"));
    }
    add("fake.setup");
    add("fake.uses");
    add("fake.serial");
    for i in 1..=4 {
        add(&format!("app.ui-fake-{i}"));
    }
    tests.push_str(
        "set_tests_properties([==[fake.setup]==] PROPERTIES FIXTURES_SETUP fx)\n\
         set_tests_properties([==[fake.uses]==] PROPERTIES FIXTURES_REQUIRED fx)\n\
         set_tests_properties([==[fake.serial]==] PROPERTIES RUN_SERIAL TRUE)\n",
    );
    fs::write(root.join("build/CTestTestfile.cmake"), tests).unwrap();
}

/// A fake `ssh` in `bin`: the options and the address dropped, the
/// command after `--` run here, with the nodes' temporary folder
/// `node-tmp` beside `bin` (a node's `/tmp`). With `FAKE_SSH_LOSES` (an address) and
/// `FAKE_SSH_LOSES_MARK` (a file) set, the first ssh to that address (the
/// start's probe) runs and leaves the mark; every later one ends at once as
/// a lost connection does (exit 255, ssh's words), without an answer.
fn fake_ssh(bin: &Path) {
    fs::create_dir_all(bin).unwrap();
    let script = bin.join("ssh");
    fs::write(
        &script,
        "#!/bin/sh\n\
         address=\n\
         while [ $# -gt 0 ] && [ \"$1\" != -- ]; do address=\"$1\"; shift; done\n\
         shift\n\
         if [ -n \"$FAKE_SSH_LOSES\" ] && [ \"$address\" = \"$FAKE_SSH_LOSES\" ]; then\n\
         \x20 if [ -e \"$FAKE_SSH_LOSES_MARK\" ]; then\n\
         \x20   echo \"Connection to $address closed by remote host.\" >&2\n\
         \x20   exit 255\n\
         \x20 fi\n\
         \x20 : > \"$FAKE_SSH_LOSES_MARK\"\n\
         fi\n\
         TMPDIR=\"${0%/bin/ssh}/node-tmp\"\n\
         export TMPDIR\n\
         mkdir -p \"$TMPDIR\"\n\
         exec sh -c \"$*\"\n",
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
}

/// The fake agents, on one port at both addresses; the port.
fn agents(json: &Arc<Mutex<String>>) -> u16 {
    agents_each(json, json)
}

/// The fake agents, on one port at both addresses, each node's telling
/// its own JSON; the port.
fn agents_each(first_json: &Arc<Mutex<String>>, second_json: &Arc<Mutex<String>>) -> u16 {
    for _ in 0..50 {
        let first = TcpListener::bind((NODES[0].0, 0)).unwrap();
        let port = first.local_addr().unwrap().port();
        let Ok(second) = TcpListener::bind((NODES[1].0, port)) else {
            continue;
        };
        serve(first, Arc::clone(first_json));
        serve(second, Arc::clone(second_json));
        return port;
    }
    panic!("no port free at both loopback addresses");
}

/// The cluster's folder in `root`: both nodes listed, the switch on.
fn cluster_dir(root: &Path) {
    let cluster = root.join("cluster");
    fs::create_dir_all(&cluster).unwrap();
    let listed: String = NODES
        .iter()
        .enumerate()
        .map(|(i, (ip, name))| format!("{ip} aa:bb:cc:dd:ee:0{i} {name} seen\n"))
        .collect();
    fs::write(cluster.join("nodes.txt"), listed).unwrap();
    fs::write(cluster.join("enabled"), "").unwrap();
}

/// Each test's result and host, by its name.
type Rows = BTreeMap<String, (String, String)>;

/// One scheduled run into `out` with the cluster on that records nothing in
/// the profiles; its exit status, its output, its report and each test's
/// host.
fn run(
    root: &Path,
    out: &str,
    port: u16,
    extra_env: &[(&str, &str)],
) -> (Option<i32>, String, String, Rows) {
    run_with(root, out, port, extra_env, &["--no-record"])
}

/// `run` with these arguments instead of `--no-record`.
fn run_with(
    root: &Path,
    out: &str,
    port: u16,
    extra_env: &[(&str, &str)],
    extra_args: &[&str],
) -> (Option<i32>, String, String, Rows) {
    let ctest = program("MITCAD_TESTRUN_CTEST", "ctest");
    let stdout = root.join(format!("{out}.stdout"));
    let stderr = root.join(format!("{out}.stderr"));
    let out = root.join(out);
    let path = format!(
        "{}:{}",
        root.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    // The machine of the run's temporary folder (its `/tmp`).
    let here_tmp = root.join("here-tmp");
    fs::create_dir_all(&here_tmp).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_mitcad-testrun"));
    command
        .current_dir(root)
        .env("TMPDIR", &here_tmp)
        .arg("--build")
        .arg(root.join("build"))
        .arg("--out")
        .arg(&out)
        .arg("--profiles")
        .arg(root.join("profiles.json"))
        .args([
            "--schedule",
            "--no-cgroup",
            "--disk-floor",
            "0",
            "--ui-max",
            "4",
        ])
        .args(extra_args)
        .arg("--cluster")
        .arg(root.join("cluster"))
        .arg("--ctest")
        .arg(&ctest)
        .env("PATH", path)
        .env("MITCAD_CLUSTER_AGENT_PORT", port.to_string())
        .env_remove("MITCAD_CLUSTER")
        .env_remove("MITCAD_CLUSTER_USER")
        .env_remove("MITCAD_CLUSTER_LOCAL_FIRST")
        .env_remove("MITCAD_UI_JOBS");
    for (name, value) in extra_env {
        command.env(name, value);
    }
    // Into files, and killed after `RUN_WAIT`: a run that hangs fails the
    // test instead of hanging it.
    command
        .stdout(fs::File::create(&stdout).unwrap())
        .stderr(fs::File::create(&stderr).unwrap());
    let mut child = command.spawn().unwrap();
    let deadline = Instant::now() + RUN_WAIT;
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        thread::sleep(Duration::from_millis(100));
    };
    let mut said = format!(
        "{}\n{}",
        fs::read_to_string(&stdout).unwrap_or_default(),
        fs::read_to_string(&stderr).unwrap_or_default()
    );
    if status.is_none() {
        said.push_str(&format!(
            "\nthe run did not finish within {} s and was killed",
            RUN_WAIT.as_secs()
        ));
    }
    let report = fs::read_to_string(out.join("report.txt")).unwrap_or_default();
    let table = fs::read_to_string(out.join("results.tsv")).unwrap_or_default();
    let rows = table
        .lines()
        .skip(1)
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let host = fields.last().copied().unwrap_or_default().to_owned();
            (fields[0].to_owned(), (fields[1].to_owned(), host))
        })
        .collect();
    (status.and_then(|s| s.code()), said, report, rows)
}

/// The entries a temporary folder holds, but the sweep's stamp (whose
/// name starts with a point).
fn leftovers(tmp: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(tmp)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|name| !name.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// The files a run of tests leaves in the build tree's
/// `Testing/Temporary` (mitcad#5011): its cost data, its checkpoint and its
/// list of failed tests. The runner's listing of the tests (`--show-only`)
/// writes only `LastTest.log` there, once a run.
fn ctest_files(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root.join("build/Testing/Temporary"))
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with("CTest") || name.starts_with("LastTestsFailed"))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// The tests that ran on each host.
fn by_host(rows: &Rows) -> BTreeMap<String, Vec<String>> {
    let mut hosts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (name, (_, host)) in rows {
        hosts.entry(host.clone()).or_default().push(name.clone());
    }
    hosts
}

#[test]
fn the_nodes_first_this_machine_for_what_stays_and_when_they_are_full() {
    let root = scratch("the_nodes_first", &["build"]);
    let cmake = program("MITCAD_TESTRUN_CMAKE", "cmake");
    build_tree(&root, &cmake);
    fake_ssh(&root.join("bin"));
    cluster_dir(&root);
    let json = Arc::new(Mutex::new(reading(5.0)));
    let port = agents(&json);

    // Nodes first.
    let (code, said, report, rows) = run(&root, "first", port, &[]);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(rows.len(), 13, "{said}");
    assert!(
        rows.values().all(|(result, _)| result == "passed"),
        "{rows:?}"
    );
    assert!(
        report.contains("Cluster: 2 of 2 listed nodes take tests"),
        "{report}"
    );
    assert!(report.contains("Placement: the nodes first"), "{report}");
    assert!(report.contains("Per host"), "{report}");
    let hosts = by_host(&rows);
    // Only the fixture's setup and the RUN_SERIAL test stay here.
    assert_eq!(
        hosts.get("local").cloned().unwrap_or_default(),
        ["fake.serial", "fake.setup"],
        "{said}"
    );
    // The UI entries spread evenly: two on each node.
    for (_, node) in NODES {
        let ui = hosts[node]
            .iter()
            .filter(|n| n.starts_with("app.ui-"))
            .count();
        assert_eq!(ui, 2, "{node}: {hosts:?}");
        assert!(report.contains(&format!("  {node}: ")), "{report}");
    }
    // mitcad#4615: each test had a temporary folder of its own, gone with
    // what it left there (fake.1's Mitcad-left), on the nodes and here.
    for tmp in ["node-tmp", "here-tmp"] {
        assert_eq!(
            leftovers(&root.join(tmp)),
            Vec::<String>::new(),
            "{tmp}: {said}"
        );
    }
    // mitcad#5011: no test's ctest wrote its cost data or checkpoint in the
    // build tree (on the nodes a shared file system); each wrote them in
    // its own temporary folder, gone with it (above).
    assert_eq!(ctest_files(&root), Vec::<String>::new(), "{said}");

    // Both nodes' processors full: no node admits a test, all run here.
    *json.lock().unwrap() = reading(100.0);
    let (code, said, report, rows) = run(&root, "full", port, &[]);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(rows.len(), 13, "{said}");
    assert!(
        rows.values().all(|(result, _)| result == "passed"),
        "{rows:?}"
    );
    assert!(
        rows.values().all(|(_, host)| host == "local"),
        "{rows:?}\n{said}"
    );
    assert!(report.contains("  node-a: 0 tests"), "{report}");
    assert_eq!(ctest_files(&root), Vec::<String>::new(), "{said}");

    // The old order, by the variable.
    *json.lock().unwrap() = reading(5.0);
    let (code, said, report, rows) =
        run(&root, "old", port, &[("MITCAD_CLUSTER_LOCAL_FIRST", "1")]);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(rows.len(), 13, "{said}");
    assert!(
        rows.values().all(|(result, _)| result == "passed"),
        "{rows:?}"
    );
    assert!(report.contains("Placement: this machine first"), "{report}");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_node_left_out_while_it_runs_tests_and_the_run_still_finishes() {
    let root = scratch("a_node_left_out", &["build"]);
    let cmake = program("MITCAD_TESTRUN_CMAKE", "cmake");
    build_tree(&root, &cmake);
    fake_ssh(&root.join("bin"));
    cluster_dir(&root);
    // node-a admits tests; node-b answers, but its processors are full: it
    // admits none, and it is never idle for a rerun either.
    let calm = Arc::new(Mutex::new(reading(5.0)));
    let full = Arc::new(Mutex::new(reading(100.0)));
    let port = agents_each(&calm, &full);
    let mark = root.join("node-a.probed");
    let mark = mark.to_string_lossy();
    let (code, said, report, rows) = run(
        &root,
        "lost",
        port,
        &[
            ("FAKE_SSH_LOSES", NODES[0].0),
            ("FAKE_SSH_LOSES_MARK", &mark),
        ],
    );
    // The run finishes, every test passed, and the tests that came back
    // from node-a ran here.
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(rows.len(), 13, "{said}");
    assert!(
        rows.values().all(|(result, _)| result == "passed"),
        "{rows:?}"
    );
    assert!(
        rows.values().all(|(_, host)| host == "local"),
        "{rows:?}\n{said}"
    );
    assert!(said.contains("node node-a left out"), "{said}");
    assert!(said.contains("its node node-a was lost"), "{said}");
    let status = fs::read_to_string(root.join("lost/status.txt")).unwrap_or_default();
    assert!(status.contains("node\tnode-a left out"), "{status}");
    assert!(status.contains("finished"), "{status}");
    assert!(report.contains("  node-a: "), "{report}");
    assert!(report.contains("left out at"), "{report}");
    assert!(report.contains("of its tests ran again"), "{report}");
    assert!(report.contains("  node-b: 0 tests"), "{report}");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_failure_under_load_runs_again_calm_and_only_a_pass_then_marks_the_test() {
    let root = scratch("a_failure_under_load", &["build"]);
    fake_ssh(&root.join("bin"));
    cluster_dir(&root);
    // The fake nodes' processor is this machine's: each of its threads
    // counts in full, so that 80 % load is 0.8 of a node on any machine,
    // under load and still below the CPU gate (0.9). By the default shares
    // a hybrid processor is full at 80 %, and no node takes a test.
    fs::write(
        root.join("cluster/processor-shares"),
        "second-thread 1\nefficiency-core 1\n",
    )
    .unwrap();
    // fake.slow fails in its first run only, fake.wrong in every one. Both
    // run only on nodes, so that the load of this machine decides nothing.
    let ran = root.join("ran");
    let tests = format!(
        "add_test([==[fake.slow]==] sh -c [==[test -e '{0}' && exit 0; : > '{0}'; sleep 2; exit 1]==])\n\
         add_test([==[fake.wrong]==] sh -c [==[sleep 2; exit 1]==])\n\
         set_tests_properties([==[fake.slow]==] [==[fake.wrong]==] PROPERTIES LABELS node-only)\n",
        ran.display()
    );
    fs::write(root.join("build/CTestTestfile.cmake"), tests).unwrap();
    // Both have passed before.
    let passed = r#"{"runs":[{"when":1,"result":"passed","wall":2,"cpu":0.1,"peak":9000000}]}"#;
    let profiles = root.join("profiles.json");
    fs::write(
        &profiles,
        format!(r#"{{"format":1,"tests":{{"fake.slow":{passed},"fake.wrong":{passed}}}}}"#),
    )
    .unwrap();
    // The nodes at 80 % load until both have failed there, calm then.
    let json = Arc::new(Mutex::new(reading(80.0)));
    let port = agents(&json);
    let status = root.join("again/status.txt");
    let calm = thread::spawn(move || {
        let deadline = Instant::now() + RUN_WAIT;
        while Instant::now() < deadline {
            let said = fs::read_to_string(&status).unwrap_or_default();
            if said.contains("failed\tfake.slow") && said.contains("failed\tfake.wrong") {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        *json.lock().unwrap() = reading(5.0);
    });
    let (code, said, report, rows) = run_with(&root, "again", port, &[], &[]);
    calm.join().unwrap();
    // The failures stand, each with what its rerun told.
    assert_eq!(code, Some(1), "{said}");
    assert_eq!(rows.len(), 2, "{said}");
    for (result, host) in rows.values() {
        assert_eq!(result, "failed", "{rows:?}\n{said}");
        assert_ne!(host, "local", "{rows:?}\n{said}");
    }
    assert!(report.contains("so the load was the cause"), "{report}");
    assert!(report.contains("so not by the load"), "{report}");
    let text = fs::read_to_string(&profiles).unwrap();
    let saved: serde_json::Value = serde_json::from_str(&text).unwrap();
    for (name, marked) in [("fake.slow", true), ("fake.wrong", false)] {
        let test = &saved["tests"][name];
        assert_eq!(test["sensitive"], marked, "{name}: {text}\n{said}");
        assert_eq!(test["runs"].as_array().map(Vec::len), Some(3), "{text}");
    }
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_time_limit_under_load_runs_again_calm_and_that_result_counts() {
    // W-133: with a node's processor booked past what it runs at full speed
    // a sound test can go over its time limit there.
    let root = scratch("a_time_limit_under_load", &["build"]);
    fake_ssh(&root.join("bin"));
    cluster_dir(&root);
    // The settings of the owner's kind, the nodes at full load: before them
    // no node took a test at 100 %.
    fs::write(
        root.join("cluster/processor-shares"),
        "tests-per-thread 2\ncpu-gate 2\n",
    )
    .unwrap();
    // fake.late hangs in its first run only, fake.hang in every one;
    // fake.waits takes twice its limit, but waited for a processor meanwhile
    // (W-144, a made-up wait). All run only on nodes, so that the load of
    // this machine decides nothing.
    let ran = root.join("ran");
    let tests = format!(
        "add_test([==[fake.late]==] sh -c [==[test -e '{0}' && exit 0; : > '{0}'; exec sleep 30]==])\n\
         add_test([==[fake.hang]==] sh -c [==[exec sleep 30]==])\n\
         add_test([==[fake.waits]==] sh -c [==[exec sleep 4]==])\n\
         set_tests_properties([==[fake.late]==] [==[fake.hang]==] [==[fake.waits]==] PROPERTIES LABELS node-only TIMEOUT 2)\n",
        ran.display()
    );
    fs::write(root.join("build/CTestTestfile.cmake"), tests).unwrap();
    let waits = root.join("waits");
    fs::create_dir_all(&waits).unwrap();
    fs::write(waits.join("fake.waits.log"), "some total=3000000\n").unwrap();
    let json = Arc::new(Mutex::new(reading(100.0)));
    let port = agents(&json);
    let status = root.join("late/status.txt");
    let calm = thread::spawn(move || {
        let deadline = Instant::now() + RUN_WAIT;
        while Instant::now() < deadline {
            let said = fs::read_to_string(&status).unwrap_or_default();
            if said.contains("time\tfake.late") && said.contains("time\tfake.hang") {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        *json.lock().unwrap() = reading(5.0);
    });
    let (code, said, report, rows) = run(
        &root,
        "late",
        port,
        &[("MITCAD_TESTRUN_WAIT_FILES", &waits.to_string_lossy())],
    );
    calm.join().unwrap();
    assert_eq!(code, Some(1), "{said}");
    assert_eq!(rows["fake.late"].0, "passed", "{rows:?}\n{said}");
    assert_eq!(rows["fake.hang"].0, "timeout", "{rows:?}\n{said}");
    assert_eq!(rows["fake.waits"].0, "passed", "{rows:?}\n{said}");
    assert!(!said.contains("fake.waits: over its time limit"), "{said}");
    for (name, result) in [("fake.late", "passed"), ("fake.hang", "timeout")] {
        let line = format!("Run again after its time limit: {name} {result} (on node-");
        assert!(report.contains(&line), "{report}");
    }
    assert!(report.contains("passed 2, timeout 1"), "{report}");
    fs::remove_dir_all(&root).unwrap();
}

/// W-540: `--on-node` with a time limit, as the check script runs its UI tests:
/// the wait for a processor does not count and is told to the caller, and a
/// command over its limit can still clean up.
#[test]
fn a_commands_time_limit_on_a_node_does_not_count_its_wait() {
    let root = scratch("on_node_time_limit", &["waits"]);
    fake_ssh(&root.join("bin"));
    fs::write(root.join("waits/ui-waits.log"), "some total=3000000\n").unwrap();
    let path = format!(
        "{}:{}",
        root.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let start = |name: &str, limit: &str, script: &str| {
        Command::new(env!("CARGO_BIN_EXE_mitcad-testrun"))
            .current_dir(&root)
            .args(["--on-node", NODES[0].0, "--time-limit", limit, "--log"])
            .arg(format!("{name}.log"))
            .args(["--", "sh", "-c", script])
            .env("PATH", &path)
            .env("MITCAD_TESTRUN_WAIT_FILES", root.join("waits"))
            .env_remove("MITCAD_CLUSTER_USER")
            .stderr(fs::File::create(root.join(format!("{name}.node.log"))).unwrap())
            .spawn()
            .unwrap()
    };
    // At once: one takes longer than its limit by a wait, one hangs, and one
    // has a real wait, two loops on one processor (W-757).
    let mut loaded = start(
        "ui-loaded",
        "20",
        "cpu=$(cut -d' ' -f39 /proc/self/stat); \
         for i in 1 2; do taskset -c $cpu timeout 2 sh -c 'while :; do :; done' & done; wait",
    );
    let mut waits = start("ui-waits", "2", "sleep 3");
    let mut hangs = start(
        "ui-hangs",
        "1",
        "trap 'echo cleaned up; exit 143' TERM; sleep 60 & wait",
    );
    let read = |name: &str| fs::read_to_string(root.join(name)).unwrap();
    let code = waits.wait().unwrap().code();
    assert_eq!(code, Some(0), "{}", read("ui-waits.node.log"));
    let usage = read("ui-waits.log.usage");
    assert_eq!(usage.split_whitespace().nth(2), Some("3.000"), "{usage}");
    let code = loaded.wait().unwrap().code();
    assert_eq!(code, Some(0), "{}", read("ui-loaded.node.log"));
    let usage = read("ui-loaded.log.usage");
    let waited = usage.split_whitespace().nth(2).unwrap().parse::<f64>();
    assert!(waited.unwrap() > 0.2, "{usage}");

    // As `timeout` ends it: asked first, with timeout's exit status.
    let code = hangs.wait().unwrap().code();
    let said = read("ui-hangs.node.log");
    assert_eq!(code, Some(124), "{said}");
    assert!(
        said.contains(": stopped at its time limit of 1 s"),
        "{said}"
    );
    let log = read("ui-hangs.log");
    assert!(log.lines().any(|line| line == "cleaned up"), "{log}");
    fs::remove_dir_all(&root).unwrap();
}

/// What a node of `total` bytes and 20 threads tells, with `cpu` % load and
/// three quarters of its memory available.
fn reading_of(cpu: f64, total: u64) -> String {
    let cores = vec!["0.0"; 20].join(", ");
    format!(
        "{{\"cpu\": {cpu}, \"cores\": [{cores}], \"mem\": {{\"total\": {total}, \"available\": {}}}}}",
        total / 4 * 3
    )
}

/// The build tree of the node-only label (mitcad#5268): three short tests
/// and one labelled node-only (beside another label), each sleeping a
/// second.
fn node_only_tree(root: &Path, cmake: &str) {
    let cmake = bracket(Path::new(cmake));
    let mut tests = String::new();
    for name in ["fake.1", "fake.2", "fake.3", "fake.node"] {
        tests.push_str(&format!("add_test([==[{name}]==] {cmake} -E sleep 1)\n"));
    }
    tests.push_str("set_tests_properties([==[fake.node]==] PROPERTIES LABELS \"cli;node-only\")\n");
    fs::write(root.join("build/CTestTestfile.cmake"), tests).unwrap();
}

/// The line a test labelled node-only says when it runs here.
const NODE_ONLY_HERE: &str = "is labelled node-only but runs on this machine";

#[test]
fn a_test_labelled_node_only_waits_for_a_node_and_runs_here_only_when_none_could() {
    let root = scratch("a_node_only_test", &["build"]);
    let cmake = program("MITCAD_TESTRUN_CMAKE", "cmake");
    node_only_tree(&root, &cmake);
    fake_ssh(&root.join("bin"));
    cluster_dir(&root);

    // Both nodes' processors full for the first seconds: the other tests
    // run here (no node admits them), the labelled one waits and runs on a
    // node once they are calm.
    let json = Arc::new(Mutex::new(reading(100.0)));
    let port = agents(&json);
    let later = Arc::clone(&json);
    let calm = thread::spawn(move || {
        thread::sleep(Duration::from_secs(5));
        *later.lock().unwrap() = reading(5.0);
    });
    let (code, said, _, rows) = run(&root, "waits", port, &[]);
    calm.join().unwrap();
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(rows.len(), 4, "{said}");
    assert!(
        rows.values().all(|(result, _)| result == "passed"),
        "{rows:?}"
    );
    for name in ["fake.1", "fake.2", "fake.3"] {
        assert_eq!(rows[name].1, "local", "{rows:?}\n{said}");
    }
    let host = &rows["fake.node"].1;
    assert!(
        NODES.iter().any(|(_, node)| node == host),
        "{rows:?}\n{said}"
    );
    assert!(said.contains("Node-only (node-only): fake.node"), "{said}");
    assert!(!said.contains(NODE_ONLY_HERE), "{said}");

    // Nodes too small for any test (1 GiB, less than their reserve): no
    // node could take the labelled test, so it runs here at once (the
    // strand rule, mitcad#4852) and says so in one line.
    *json.lock().unwrap() = reading_of(5.0, 1 << 30);
    let (code, said, _, rows) = run(&root, "stranded", port, &[]);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(rows.len(), 4, "{said}");
    assert!(
        rows.values()
            .all(|(result, host)| result == "passed" && host == "local"),
        "{rows:?}\n{said}"
    );
    let lines: Vec<&str> = said
        .lines()
        .filter(|l| l.contains(NODE_ONLY_HERE))
        .collect();
    assert_eq!(lines.len(), 1, "{said}");
    assert!(lines[0].contains("fake.node"), "{said}");
    assert!(lines[0].contains("no node could take it"), "{said}");
    fs::remove_dir_all(&root).unwrap();
}
