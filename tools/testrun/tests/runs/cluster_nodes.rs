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
//!
//! The ctest and cmake to run: `MITCAD_TESTRUN_CTEST` and
//! `MITCAD_TESTRUN_CMAKE` (the build's own), else `ctest` and `cmake` on
//! the PATH. Linux only: the other loopback addresses are not there on
//! macOS, and the cluster is a Linux check's.
#![cfg(target_os = "linux")]

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// The nodes' addresses and names.
const NODES: [(&str, &str); 2] = [("127.0.0.2", "node-a"), ("127.0.0.3", "node-b")];

/// What an idle node of 16 GiB and 20 threads tells, with `cpu` % load.
fn reading(cpu: f64) -> String {
    let cores = vec!["0.0"; 20].join(", ");
    format!(
        "{{\"cpu\": {cpu}, \"cores\": [{cores}], \"mem\": {{\"total\": {}, \"available\": {}}}}}",
        16_u64 << 30,
        12_u64 << 30
    )
}

fn program(variable: &str, default: &str) -> String {
    std::env::var(variable)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_owned())
}

/// A path as a CMake bracket argument.
fn bracket(path: &Path) -> String {
    format!("[==[{}]==]", path.display())
}

/// The scratch folder of a test, empty.
fn scratch(test: &str) -> PathBuf {
    let root =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{test}-{}", std::process::id()));
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    fs::create_dir_all(root.join("build")).unwrap();
    root
}

/// The build tree: each test sleeps a second.
fn build_tree(root: &Path, cmake: &str) {
    let cmake = bracket(Path::new(cmake));
    let mut tests = String::new();
    let mut add = |name: &str| {
        tests.push_str(&format!("add_test([==[{name}]==] {cmake} -E sleep 1)\n"));
    };
    for i in 1..=6 {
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
/// command after `--` run here.
fn fake_ssh(bin: &Path) {
    fs::create_dir_all(bin).unwrap();
    let script = bin.join("ssh");
    fs::write(
        &script,
        "#!/bin/sh\nwhile [ $# -gt 0 ] && [ \"$1\" != -- ]; do shift; done\nshift\nexec sh -c \"$*\"\n",
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
}

/// Answers each connection with the agent's JSON of the moment.
fn serve(listener: TcpListener, json: Arc<Mutex<String>>) {
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
            let mut request = Vec::new();
            let mut buffer = [0_u8; 512];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buffer) {
                    Ok(n) if n > 0 => request.extend_from_slice(&buffer[..n]),
                    _ => break,
                }
            }
            let body = json.lock().unwrap().clone();
            let _ = write!(
                stream,
                "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\n\r\n{body}"
            );
        }
    });
}

/// The fake agents, on one port at both addresses; the port.
fn agents(json: &Arc<Mutex<String>>) -> u16 {
    for _ in 0..50 {
        let first = TcpListener::bind((NODES[0].0, 0)).unwrap();
        let port = first.local_addr().unwrap().port();
        let Ok(second) = TcpListener::bind((NODES[1].0, port)) else {
            continue;
        };
        serve(first, Arc::clone(json));
        serve(second, Arc::clone(json));
        return port;
    }
    panic!("no port free at both loopback addresses");
}

/// Each test's result and host, by its name.
type Rows = BTreeMap<String, (String, String)>;

/// One scheduled run into `out` with the cluster on; its exit status, its
/// output, its report and each test's host.
fn run(
    root: &Path,
    out: &str,
    port: u16,
    extra_env: &[(&str, &str)],
) -> (Option<i32>, String, String, Rows) {
    let ctest = program("MITCAD_TESTRUN_CTEST", "ctest");
    let out = root.join(out);
    let path = format!(
        "{}:{}",
        root.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut command = Command::new(env!("CARGO_BIN_EXE_mitcad-testrun"));
    command
        .current_dir(root)
        .arg("--build")
        .arg(root.join("build"))
        .arg("--out")
        .arg(&out)
        .arg("--profiles")
        .arg(root.join("profiles.json"))
        .args([
            "--schedule",
            "--no-record",
            "--no-cgroup",
            "--disk-floor",
            "0",
            "--ui-max",
            "4",
        ])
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
    let output = command.output().unwrap();
    let said = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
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
    (output.status.code(), said, report, rows)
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
    let root = scratch("the_nodes_first");
    let cmake = program("MITCAD_TESTRUN_CMAKE", "cmake");
    build_tree(&root, &cmake);
    fake_ssh(&root.join("bin"));
    let cluster = root.join("cluster");
    fs::create_dir_all(&cluster).unwrap();
    let listed: String = NODES
        .iter()
        .enumerate()
        .map(|(i, (ip, name))| format!("{ip} aa:bb:cc:dd:ee:0{i} {name} seen\n"))
        .collect();
    fs::write(cluster.join("nodes.txt"), listed).unwrap();
    fs::write(cluster.join("enabled"), "").unwrap();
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
