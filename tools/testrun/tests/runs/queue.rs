// SPDX-License-Identifier: MIT
//! One test queue for the cluster (mitcad#2906): the service and its
//! clients as the check script runs them.
//!
//! The service (`--serve`, without a cluster) on a socket of this test;
//! two scheduled runs of a build tree of their own at once, as two checks
//! (`--queue`, `MITCAD_QUEUE_CHECK` and `MITCAD_QUEUE_SINCE`), each placing
//! its tests through the queue and running them itself: both pass with the
//! same results table as without the queue (no host column), and their
//! reports name the placement. The check script's UI entries
//! (`--queue-ui`) get their host, and `--queue-done` ends that client. A
//! run whose queue does not answer places its own tests and passes.
//!
//! The ctest and cmake to run: `MITCAD_TESTRUN_CTEST` and
//! `MITCAD_TESTRUN_CMAKE` (the build's own), else `ctest` and `cmake` on
//! the PATH. Unix only: the queue's socket is a Unix socket.
#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::thread;
use std::time::Duration;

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

/// Four tests of a second each.
fn build_tree(root: &Path, cmake: &str) {
    let cmake = bracket(Path::new(cmake));
    let tests: String = (1..=4)
        .map(|i| format!("add_test([==[fake.{i}]==] {cmake} -E sleep 1)\n"))
        .collect();
    fs::write(root.join("build/CTestTestfile.cmake"), tests).unwrap();
}

/// The service, stopped when this goes.
struct Service(Child);

impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The queue on its own socket (short: a Unix socket's path has a limit),
/// once it answers.
fn service(root: &Path, socket: &Path) -> Service {
    let child = Command::new(env!("CARGO_BIN_EXE_mitcad-testrun"))
        .arg("--serve")
        .arg("--no-cluster")
        .arg("--queue-socket")
        .arg(socket)
        .arg("--queue-state")
        .arg(root.join("queue.json"))
        .env_remove("MITCAD_CLUSTER")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let service = Service(child);
    for _ in 0..100 {
        if mitcad_testrun::queue::ping(socket).is_ok() {
            return service;
        }
        thread::sleep(Duration::from_millis(100));
    }
    panic!("the queue does not answer at {}", socket.display());
}

/// A scheduled run into `out` through the queue at `socket`, as the check
/// `check` since `since`.
fn run(root: &Path, out: &str, socket: &Path, check: &str, since: u64) -> Child {
    let ctest = program("MITCAD_TESTRUN_CTEST", "ctest");
    Command::new(env!("CARGO_BIN_EXE_mitcad-testrun"))
        .arg("--build")
        .arg(root.join("build"))
        .arg("--out")
        .arg(root.join(out))
        .arg("--profiles")
        .arg(root.join(format!("{out}.profiles.json")))
        .args([
            "--schedule",
            "--queue",
            "--no-record",
            "--no-cgroup",
            "--no-cluster",
            "--disk-floor",
            "0",
        ])
        .arg("--queue-socket")
        .arg(socket)
        .arg("--ctest")
        .arg(&ctest)
        .env("MITCAD_QUEUE_CHECK", check)
        .env("MITCAD_QUEUE_SINCE", since.to_string())
        .env_remove("MITCAD_CLUSTER")
        .env_remove("MITCAD_TEST_QUEUE")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn said(output: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// The results' rows without their times: name, result, the columns'
/// count.
fn rows(out: &Path) -> Vec<String> {
    fs::read_to_string(out.join("results.tsv"))
        .unwrap_or_default()
        .lines()
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            format!("{} {} {}", fields[0], fields[1], fields.len())
        })
        .collect()
}

#[test]
fn two_checks_place_their_tests_through_one_queue() {
    let root = scratch("two_checks_through_one_queue");
    let cmake = program("MITCAD_TESTRUN_CMAKE", "cmake");
    build_tree(&root, &cmake);
    let socket = std::env::temp_dir().join(format!("mitcad-tq-{}.sock", std::process::id()));
    let _service = service(&root, &socket);

    // Two checks at once, the older one first in the queue.
    let older = run(&root, "older", &socket, "check-a", 100);
    let newer = run(&root, "newer", &socket, "check-b", 200);
    let older = older.wait_with_output().unwrap();
    let newer = newer.wait_with_output().unwrap();
    let expected = [
        "name result 10",
        "fake.1 passed 10",
        "fake.2 passed 10",
        "fake.3 passed 10",
        "fake.4 passed 10",
    ];
    for (name, output, check) in [("older", &older, "check-a"), ("newer", &newer, "check-b")] {
        assert_eq!(output.status.code(), Some(0), "{}", said(output));
        let mut got = rows(&root.join(name));
        got[1..].sort();
        assert_eq!(got, expected, "{}", said(output));
        let report = fs::read_to_string(root.join(name).join("report.txt")).unwrap();
        assert!(
            report.contains("Placement: through the cluster's test queue"),
            "{report}"
        );
        assert!(
            report.contains(&format!("as {name} of the check {check}")),
            "{report}"
        );
    }

    // The check script's UI entries: one to start, here (no node).
    let file = root.join("ui-queue.tsv");
    fs::write(&file, "ready\tpick\t30\t\t0\t0\n").unwrap();
    let ui = Command::new(env!("CARGO_BIN_EXE_mitcad-testrun"))
        .arg("--queue-ui")
        .arg(&file)
        .arg("--queue-socket")
        .arg(&socket)
        .args(["--queue-check", "check-c", "--ui-max", "4"])
        .output()
        .unwrap();
    assert_eq!(ui.status.code(), Some(0), "{}", said(&ui));
    assert_eq!(String::from_utf8_lossy(&ui.stdout), "pick\tlocal\n");
    let state = mitcad_testrun::queue::exchange(&socket, &mitcad_testrun::queue::Request::State)
        .unwrap()
        .state
        .unwrap();
    assert_eq!(state["checks"][0]["check"], "check-c", "{state}");
    assert_eq!(state["checks"][0]["running"], 1, "{state}");
    let done = Command::new(env!("CARGO_BIN_EXE_mitcad-testrun"))
        .arg("--queue-done")
        .arg("--queue-socket")
        .arg(&socket)
        .args(["--queue-check", "check-c"])
        .output()
        .unwrap();
    assert_eq!(done.status.code(), Some(0), "{}", said(&done));
    let line = mitcad_testrun::queue::ping(&socket).unwrap();
    assert!(line.contains("0 checks"), "{line}");
    // The state file for the dashboard.
    thread::sleep(Duration::from_millis(1500));
    let written = fs::read_to_string(root.join("queue.json")).unwrap();
    assert!(written.contains("\"format\":1"), "{written}");

    // No queue at another socket: the run places its own tests.
    let alone = run(&root, "alone", &root.join("none.sock"), "check-d", 300)
        .wait_with_output()
        .unwrap();
    assert_eq!(alone.status.code(), Some(0), "{}", said(&alone));
    assert_eq!(rows(&root.join("alone")).len(), 5, "{}", said(&alone));
    let report = fs::read_to_string(root.join("alone").join("report.txt")).unwrap();
    assert!(
        report.contains("the cluster's test queue does not answer"),
        "{report}"
    );
}
