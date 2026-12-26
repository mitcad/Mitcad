// SPDX-License-Identifier: MIT
//! A failed build of the crates' tests is reported with the compiler's
//! error, and a test that waits for it names it and nothing else
//! (mitcad#6882).
//!
//! A build tree of its own with two ctests: a fixture's setup that writes
//! what a failed cargo build writes and fails, and a test that requires the
//! fixture. The runner's program runs them, and its `failures.tsv` and
//! report are read.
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

/// The build tree: the setup's and the test's scripts and ctest's test file.
fn build_tree(root: &Path, cmake: &str) {
    fs::write(
        root.join("setup.cmake"),
        "message(NOTICE [==[\n\
         \x20  Compiling fake-pkg v0.1.0\n\
         error[E0063]: missing field `b` in initializer of `A`\n\
         \x20 --> fake/src/lib.rs:7:5\n\
         \x20  |\n\
         \n\
         error: could not compile `fake-pkg` (lib test) due to 1 previous error]==])\n\
         message(FATAL_ERROR \"cargo test --no-run failed (101)\")\n",
    )
    .unwrap();
    fs::write(
        root.join("crate.cmake"),
        "message(STATUS \"the crate's test ran\")\n",
    )
    .unwrap();
    let cmake = bracket(Path::new(cmake));
    let tests = format!(
        "add_test([==[fake.build]==] {cmake} -P {})\n\
         add_test([==[fake.crate]==] {cmake} -P {})\n\
         set_tests_properties([==[fake.build]==] PROPERTIES FIXTURES_SETUP fake_tests)\n\
         set_tests_properties([==[fake.crate]==] PROPERTIES FIXTURES_REQUIRED fake_tests)\n",
        bracket(&root.join("setup.cmake")),
        bracket(&root.join("crate.cmake")),
    );
    fs::write(root.join("build/CTestTestfile.cmake"), tests).unwrap();
}

#[test]
fn a_failed_build_is_quoted_and_the_test_waiting_for_it_names_it() {
    let root = scratch("a_failed_build_is_quoted");
    let ctest = program("MITCAD_TESTRUN_CTEST", "ctest");
    let cmake = program("MITCAD_TESTRUN_CMAKE", "cmake");
    build_tree(&root, &cmake);
    let out = root.join("out");
    let run = Command::new(env!("CARGO_BIN_EXE_mitcad-testrun"))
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
        ])
        .arg("--ctest")
        .arg(&ctest)
        .output()
        .unwrap();
    let said = format!(
        "{}\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(run.status.code(), Some(1), "{said}");

    // The build's error with its place, the crate and how cargo ended; the
    // test that waited has no row.
    let failures = fs::read_to_string(out.join("failures.tsv")).unwrap();
    let rows: Vec<&str> = failures.lines().skip(1).collect();
    assert_eq!(
        rows,
        [
            "fake.build\tfailed\tfake/src/lib.rs:7:5: error[E0063]: missing field `b` in \
             initializer of `A`",
            "fake.build\tfailed\terror: could not compile `fake-pkg` (lib test) due to 1 \
             previous error",
            "fake.build\tfailed\tcargo test --no-run failed (101)",
        ],
        "{said}"
    );
    // It names the setup it waited for.
    let report = fs::read_to_string(out.join("report.txt")).unwrap();
    assert!(
        report.contains("fake.crate: its fixture's setup fake.build failed"),
        "{report}"
    );
    fs::remove_dir_all(&root).unwrap();
}
