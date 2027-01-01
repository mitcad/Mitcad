// SPDX-License-Identifier: MIT
//! The time limits of a run on a full node (W-144), with made-up waits for a
//! processor (`MITCAD_TESTRUN_WAIT_FILES`) in place of a loaded machine: what
//! a test waited does not count, three times the limit is the end, and a test
//! that ran out of its time runs once more alone before it is reported.
//!
//! The ctest to run as in `kept_log`. Linux only: elsewhere the wait is not
//! known and ctest keeps the limits.
#![cfg(target_os = "linux")]

use std::collections::BTreeMap;
use std::fs;
use std::process::Command;

use crate::tree::{program, scratch};

#[test]
fn a_wait_for_a_processor_does_not_count_and_a_stopped_test_runs_again_alone() {
    let root = scratch("time_limit", &["build", "waits"]);
    // fake.waits takes twice its limit, more than that of it waiting;
    // fake.once hangs in its first run only; fake.asleep hangs without a
    // wait, fake.bound while it waits for ever. fake.loaded has no made-up
    // wait but a real one: two loops on one processor (W-757).
    let ran = root.join("ran");
    let tests = format!(
        "add_test([==[fake.waits]==] sh -c [==[exec sleep 4]==])\n\
         add_test([==[fake.once]==] sh -c [==[test -e '{0}' && exit 0; : > '{0}'; exec sleep 60]==])\n\
         add_test([==[fake.asleep]==] sh -c [==[exec sleep 60]==])\n\
         add_test([==[fake.bound]==] sh -c [==[exec sleep 60]==])\n\
         add_test([==[fake.loaded]==] sh -c [==[cpu=$(cut -d' ' -f39 /proc/self/stat); for i in 1 2; do taskset -c $cpu timeout 2 sh -c 'while :; do :; done' & done; wait]==])\n\
         set_tests_properties([==[fake.waits]==] [==[fake.once]==] [==[fake.asleep]==] PROPERTIES TIMEOUT 2)\n\
         set_tests_properties([==[fake.bound]==] PROPERTIES TIMEOUT 1)\n",
        ran.display()
    );
    fs::write(root.join("build/CTestTestfile.cmake"), tests).unwrap();
    let wait = |log: &str, seconds: u64| {
        let text = format!("some avg10=0.00 avg60=0.00 avg300=0.00 total={seconds}000000\n");
        fs::write(root.join("waits").join(log), text).unwrap();
    };
    wait("fake.waits.log", 3);
    wait("fake.bound.log", 1000);
    wait("fake.bound.calm.log", 1000);

    let out = Command::new(env!("CARGO_BIN_EXE_mitcad-testrun"))
        .current_dir(&root)
        .arg("--build")
        .arg(root.join("build"))
        .arg("--out")
        .arg(root.join("out"))
        .arg("--profiles")
        .arg(root.join("profiles.json"))
        // Whatever else loads this machine, the tests start.
        .args([
            "--schedule",
            "--no-cgroup",
            "--disk-floor",
            "0",
            "--memory-floor",
            "0",
            "--cpu-gate",
            "9",
            "--sensitive-load",
            "9",
        ])
        .arg("--ctest")
        .arg(program("MITCAD_TESTRUN_CTEST", "ctest"))
        .env("MITCAD_TESTRUN_WAIT_FILES", root.join("waits"))
        .env_remove("MITCAD_CLUSTER")
        .output()
        .unwrap();
    let said = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.status.code(), Some(1), "{said}");
    let table = fs::read_to_string(root.join("out/results.tsv")).unwrap();
    let results: BTreeMap<&str, &str> = table
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut fields = line.split('\t');
            Some((fields.next()?, fields.next()?))
        })
        .collect();
    let expected = [
        ("fake.asleep", "timeout"),
        ("fake.bound", "timeout"),
        ("fake.loaded", "passed"),
        ("fake.once", "passed"),
        ("fake.waits", "passed"),
    ];
    assert_eq!(results, BTreeMap::from(expected), "{said}");

    // Each stopped test ran twice, the one that waited once.
    let status = fs::read_to_string(root.join("out/status.txt")).unwrap();
    for (name, again) in [
        ("fake.asleep", true),
        ("fake.bound", true),
        ("fake.once", true),
        ("fake.waits", false),
    ] {
        let told = status.contains(&format!("time\t{name}: over its time limit"));
        assert_eq!(told, again, "{name}: {status}");
    }
    let report = fs::read_to_string(root.join("out/report.txt")).unwrap();
    for line in [
        "Run again after its time limit: fake.once passed: stopped once at its time limit",
        "stopped at its time limit of 2 s; stopped once",
        "stopped at 3 times its time limit of 1 s; it waited",
    ] {
        assert!(report.contains(line), "{line}: {report}");
    }

    // The wait is in the history, where the prediction takes it out.
    let text = fs::read_to_string(root.join("profiles.json")).unwrap();
    let saved: serde_json::Value = serde_json::from_str(&text).unwrap();
    let run = &saved["tests"]["fake.waits"]["runs"][0];
    assert_eq!(run["waited"], 3.0, "{text}");
    let run = &saved["tests"]["fake.loaded"]["runs"][0];
    assert!(run["waited"].as_f64().is_some_and(|s| s > 0.2), "{text}");
    fs::remove_dir_all(&root).unwrap();
}
