// SPDX-License-Identifier: MIT
//! With the cluster's switch off the run is as without a cluster
//! (mitcad#2843).
//!
//! A build tree of its own with two passing ctests, run in scheduling mode
//! without a cluster, with a cluster folder whose switch is off (named by
//! `--cluster` and by `MITCAD_CLUSTER`) although it lists a node, and with
//! the switch on but `--no-cluster`: every run gives the same results in
//! the same table (no host column), names no cluster and asks no node (no
//! probe's files). A dry run with the switch on names it without asking
//! the nodes.
//!
//! The ctest and cmake to run: `MITCAD_TESTRUN_CTEST` and
//! `MITCAD_TESTRUN_CMAKE` (the build's own), else `ctest` and `cmake` on
//! the PATH.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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

/// Two passing tests.
fn build_tree(root: &Path, cmake: &str) {
    fs::write(root.join("a.cmake"), "message(STATUS \"a\")\n").unwrap();
    fs::write(root.join("b.cmake"), "message(STATUS \"b\")\n").unwrap();
    let cmake = bracket(Path::new(cmake));
    let tests = format!(
        "add_test([==[fake.a]==] {cmake} -P {})\n\
         add_test([==[fake.b]==] {cmake} -P {})\n",
        bracket(&root.join("a.cmake")),
        bracket(&root.join("b.cmake")),
    );
    fs::write(root.join("build/CTestTestfile.cmake"), tests).unwrap();
}

/// One scheduled run into `out` with the extra arguments and, when given,
/// `MITCAD_CLUSTER`; its exit status, its output and its results' rows
/// without their times (name, result, the columns' count).
fn run(
    root: &Path,
    out: &str,
    extra: &[&str],
    variable: Option<&Path>,
) -> (Option<i32>, String, Vec<String>) {
    let ctest = program("MITCAD_TESTRUN_CTEST", "ctest");
    let out = root.join(out);
    let mut command = Command::new(env!("CARGO_BIN_EXE_mitcad-testrun"));
    command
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
        ])
        .arg("--ctest")
        .arg(&ctest)
        .args(extra);
    command.env_remove("MITCAD_CLUSTER");
    if let Some(dir) = variable {
        command.env("MITCAD_CLUSTER", dir);
    }
    let output = command.output().unwrap();
    let said = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let rows = if extra.contains(&"--dry-run") {
        Vec::new()
    } else {
        let table = fs::read_to_string(out.join("results.tsv")).unwrap();
        let report = fs::read_to_string(out.join("report.txt")).unwrap();
        assert!(!report.contains("Cluster"), "{report}");
        // No node was asked: no probe's files.
        assert!(!out.join("nodes").exists(), "{said}");
        table
            .lines()
            .map(|line| {
                let fields: Vec<&str> = line.split('\t').collect();
                format!("{} {} {}", fields[0], fields[1], fields.len())
            })
            .collect()
    };
    (output.status.code(), said, rows)
}

#[test]
fn a_run_with_the_switch_off_is_unchanged() {
    let root = scratch("a_run_with_the_switch_off_is_unchanged");
    let cmake = program("MITCAD_TESTRUN_CMAKE", "cmake");
    build_tree(&root, &cmake);
    // A cluster folder that lists a node (an address that answers nothing)
    // but whose switch is off.
    let cluster = root.join("cluster");
    fs::create_dir_all(&cluster).unwrap();
    fs::write(
        cluster.join("nodes.txt"),
        "192.0.2.5 aa:bb:cc:dd:ee:05 node-a 2026-11-30T12:00:00+02:00\n",
    )
    .unwrap();
    let dir = cluster.to_string_lossy().into_owned();

    let (code, said, plain) = run(&root, "plain", &[], None);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(
        plain,
        ["name result 10", "fake.a passed 10", "fake.b passed 10"],
        "{said}"
    );
    assert!(!said.contains("Cluster"), "{said}");

    let (code, said, rows) = run(&root, "option", &["--cluster", &dir], None);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(rows, plain, "{said}");
    assert!(!said.contains("Cluster"), "{said}");

    let (code, said, rows) = run(&root, "variable", &[], Some(&cluster));
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(rows, plain, "{said}");
    assert!(!said.contains("Cluster"), "{said}");

    // The switch on: --no-cluster still runs everything here.
    fs::write(cluster.join("enabled"), "").unwrap();
    let (code, said, rows) = run(&root, "refused", &["--no-cluster"], Some(&cluster));
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(rows, plain, "{said}");
    assert!(!said.contains("Cluster"), "{said}");

    // A dry run names the switch and asks no node.
    let (code, said, _) = run(&root, "dry", &["--dry-run"], Some(&cluster));
    assert_eq!(code, Some(0), "{said}");
    assert!(
        said.contains("Cluster switched on: 1 nodes listed"),
        "{said}"
    );
    assert!(!root.join("dry/nodes").exists(), "{said}");
    fs::remove_dir_all(&root).unwrap();
}
