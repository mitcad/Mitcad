// SPDX-License-Identifier: MIT
//! One test queue for the cluster (mitcad#2906): the service and its
//! clients as the check script runs them.
//!
//! The service (`--serve`, without a cluster) on a socket of this test;
//! two scheduled runs of a build tree of their own at once, as two checks
//! (`--queue`, `MITCAD_QUEUE_CHECK` and `MITCAD_QUEUE_SINCE`), each placing
//! its tests through the queue and running them itself: both pass with the
//! same results table as without the queue (no host column), and their
//! reports name the placement. A run whose queue lets one question pass
//! without an answer goes back to it (mitcad#7521). The check script's UI entries
//! (`--queue-ui`) get their host, and `--queue-done` ends that client. A
//! run whose queue does not answer places its own tests and passes.
//!
//! The ctest and cmake to run: `MITCAD_TESTRUN_CTEST` and
//! `MITCAD_TESTRUN_CMAKE` (the build's own), else `ctest` and `cmake` on
//! the PATH. Unix only: the queue's socket is a Unix socket.
#![cfg(unix)]

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::tree::{bracket, program, scratch};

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
    let root = scratch("two_checks_through_one_queue", &["build"]);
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
        "name result 11",
        "fake.1 passed 11",
        "fake.2 passed 11",
        "fake.3 passed 11",
        "fake.4 passed 11",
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
    // The state file for the dashboard, once the service has written it.
    let asked = Instant::now();
    loop {
        let written = fs::read_to_string(root.join("queue.json")).unwrap_or_default();
        if written.contains("\"format\":1") {
            break;
        }
        assert!(asked.elapsed() < Duration::from_secs(20), "{written}");
        thread::sleep(Duration::from_millis(50));
    }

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

/// Between a run and the service at `queue`, on the socket `front`: passes
/// each question on and its answer back, but the first one on what may start
/// gets no answer. The questions on what may start that were answered are
/// counted.
fn one_answer_missing(front: &Path, queue: &Path) -> Arc<AtomicUsize> {
    let listener = UnixListener::bind(front).unwrap();
    let queue = queue.to_owned();
    let answered = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&answered);
    thread::spawn(move || {
        let mut unanswered = Vec::new();
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut question = String::new();
            BufReader::new(&stream).read_line(&mut question).unwrap();
            let asks = question.contains("\"kind\":\"ask\"");
            if asks && unanswered.is_empty() {
                // The queue closed without an answer: the run gives it up (one
                // that stays silent is busy and asked again, mitcad#7560).
                unanswered.push(stream.shutdown(std::net::Shutdown::Both));
                continue;
            }
            let mut service = UnixStream::connect(&queue).unwrap();
            service.write_all(question.as_bytes()).unwrap();
            let mut answer = String::new();
            BufReader::new(&service).read_line(&mut answer).unwrap();
            let _ = stream.write_all(answer.as_bytes());
            count.fetch_add(usize::from(asks), Ordering::SeqCst);
        }
    });
    answered
}

#[test]
fn a_run_goes_back_to_the_queue_after_an_answer_that_did_not_come() {
    // mitcad#7521: the first question gets no answer, the run places its own
    // tests and asks again 5 s later, while its long test still runs; the last
    // test, which waits for that one, goes through the queue again.
    let root = scratch("back_to_the_queue", &["build"]);
    let cmake = bracket(Path::new(&program("MITCAD_TESTRUN_CMAKE", "cmake")));
    fs::write(
        root.join("build/CTestTestfile.cmake"),
        format!(
            "add_test(fake.long {cmake} -E sleep 8)\nadd_test(fake.last {cmake} -E sleep 1)\n\
             set_tests_properties(fake.last PROPERTIES DEPENDS fake.long)\n"
        ),
    )
    .unwrap();
    let folder = std::env::temp_dir();
    let queue = folder.join(format!("mitcad-tqs-{}.sock", std::process::id()));
    let front = folder.join(format!("mitcad-tqf-{}.sock", std::process::id()));
    let _service = service(&root, &queue);
    let answered = one_answer_missing(&front, &queue);
    let output = run(&root, "run", &front, "check-a", 100)
        .wait_with_output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert!(answered.load(Ordering::SeqCst) > 0, "{}", said(&output));
    let report = fs::read_to_string(root.join("run/report.txt")).unwrap();
    let placement = report
        .lines()
        .find(|line| line.starts_with("Placement: through the cluster's test queue"))
        .unwrap_or_default();
    let own = placement
        .split_once("by this run's own rules from ")
        .map(|(_, times)| times);
    assert!(own.is_some_and(|times| times.contains(" to ")), "{report}");
}
