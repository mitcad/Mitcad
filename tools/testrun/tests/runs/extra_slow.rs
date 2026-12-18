// SPDX-License-Identifier: MIT
//! The tests labelled `extra-slow` run only on request (mitcad#5264).
//!
//! A build tree of its own with two passing ctests, one labelled
//! `extra-slow`. A plain run leaves that one out, names it in one line and
//! does not count it among the tests that did not run; `--extra-slow` runs
//! both, `--only-extra-slow` only it; a list that names only it runs
//! nothing and is an error, never a run that passes.
//!
//! The ctest and cmake to run: `MITCAD_TESTRUN_CTEST` and
//! `MITCAD_TESTRUN_CMAKE` (the build's own, set by core/CMakeLists.txt for
//! the ctest `tools.testrun`), else `ctest` and `cmake` on the PATH.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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

/// The build tree: a quick test and one labelled extra-slow, both passing.
fn build_tree(root: &Path, cmake: &str) {
    fs::write(root.join("pass.cmake"), "message(STATUS \"a line\")\n").unwrap();
    let cmake = bracket(Path::new(cmake));
    let script = bracket(&root.join("pass.cmake"));
    let tests = format!(
        "add_test([==[fake.quick]==] {cmake} -P {script})\n\
         add_test([==[fake.slow]==] {cmake} -P {script})\n\
         set_tests_properties([==[fake.slow]==] PROPERTIES LABELS \"cli;extra-slow\")\n"
    );
    fs::write(root.join("build/CTestTestfile.cmake"), tests).unwrap();
}

/// The runner on the build tree with the arguments, into `out`.
fn run(root: &Path, out: &str, extra: &[&str]) -> (Output, String, PathBuf) {
    let ctest = program("MITCAD_TESTRUN_CTEST", "ctest");
    let out = root.join(out);
    let output = Command::new(env!("CARGO_BIN_EXE_mitcad-testrun"))
        .arg("--build")
        .arg(root.join("build"))
        .arg("--out")
        .arg(&out)
        .arg("--profiles")
        .arg(root.join("profiles.json"))
        .args([
            "--measure",
            "-j",
            "1",
            "--no-record",
            "--no-cgroup",
            "--disk-floor",
            "0",
            "--no-cluster",
        ])
        .arg("--ctest")
        .arg(&ctest)
        .args(extra)
        .output()
        .unwrap();
    let said = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output, said, out)
}

/// The names of the tests in the run's `results.tsv`.
fn ran(out: &Path) -> Vec<String> {
    let results = fs::read_to_string(out.join("results.tsv")).unwrap();
    results
        .lines()
        .skip(1)
        .filter_map(|line| line.split('\t').next())
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

#[test]
fn extra_slow_tests_run_only_on_request() {
    let root = scratch("extra_slow_tests_run_only_on_request");
    let cmake = program("MITCAD_TESTRUN_CMAKE", "cmake");
    build_tree(&root, &cmake);

    // A plain run: the extra-slow test left out, in one line, and the run
    // passes (it is not a test that did not run).
    let (output, said, out) = run(&root, "plain", &[]);
    assert_eq!(output.status.code(), Some(0), "{said}");
    let lines: Vec<&str> = said
        .lines()
        .filter(|l| l.contains("left out: extra-slow"))
        .collect();
    assert_eq!(lines.len(), 1, "{said}");
    assert!(lines[0].contains("fake.slow"), "{said}");
    assert_eq!(ran(&out), ["fake.quick"], "{said}");
    let report = fs::read_to_string(out.join("report.txt")).unwrap();
    assert!(!report.contains("fake.slow"), "{report}");

    // On request: with the others, or alone.
    let (output, said, out) = run(&root, "added", &["--extra-slow"]);
    assert_eq!(output.status.code(), Some(0), "{said}");
    let mut both = ran(&out);
    both.sort();
    assert_eq!(both, ["fake.quick", "fake.slow"], "{said}");
    assert!(!said.contains("left out: extra-slow"), "{said}");
    let (output, said, out) = run(&root, "only", &["--only-extra-slow"]);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert_eq!(ran(&out), ["fake.slow"], "{said}");

    // A list that names only the extra-slow test runs nothing: an error.
    let list = root.join("list.txt");
    fs::write(&list, "fake.slow\n").unwrap();
    let list = list.display().to_string();
    let (output, said, _) = run(&root, "listed", &["--tests-from", &list]);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(said.contains("left out"), "{said}");
    let (output, said, out) = run(
        &root,
        "listed-added",
        &["--tests-from", &list, "--extra-slow"],
    );
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert_eq!(ran(&out), ["fake.slow"], "{said}");
}
