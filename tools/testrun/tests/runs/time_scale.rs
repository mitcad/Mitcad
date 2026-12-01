// SPDX-License-Identifier: MIT
//! The time scale of a slower machine (mitcad#2683): a build configured
//! with MITCAD_TEST_TIME_SCALE carries its tests' timeouts that many times
//! as long (cmake/TestTimeScale.cmake), and the runner names the factor,
//! and a build configured with another one, in its report's head.
//!
//! A project of its own with two tests, one with a TIMEOUT of 10 s and one
//! without, configured with the factor 3 and without it; ctest's listing
//! and the runner's dry run are read.
//!
//! The ctest and cmake to run as in `kept_log`, and the build's generator
//! and its build program (`MITCAD_TESTRUN_GENERATOR`,
//! `MITCAD_TESTRUN_MAKE`), else CMake's default generator.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const VARIABLE: &str = "MITCAD_TEST_TIME_SCALE";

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

/// The scratch folder of a test, empty, with the project's source folder.
fn scratch(test: &str) -> PathBuf {
    let root =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{test}-{}", std::process::id()));
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    fs::create_dir_all(root.join("source")).unwrap();
    root
}

/// The project: two tests and the time scale's module, as the root
/// CMakeLists.txt includes it, last.
fn project(root: &Path) {
    let module = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cmake/TestTimeScale.cmake");
    let text = format!(
        "cmake_minimum_required(VERSION 3.24)\n\
         project(time_scale NONE)\n\
         enable_testing()\n\
         add_test(NAME fake.limited COMMAND ${{CMAKE_COMMAND}} -E true)\n\
         set_tests_properties(fake.limited PROPERTIES TIMEOUT 10)\n\
         add_test(NAME fake.unlimited COMMAND ${{CMAKE_COMMAND}} -E true)\n\
         include({})\n\
         mitcad_scale_test_timeouts()\n",
        bracket(&module)
    );
    fs::write(root.join("source/CMakeLists.txt"), text).unwrap();
}

/// Configures the project into `build` with the factor (None: unset).
fn configure(root: &Path, scale: Option<&str>) {
    let cmake = program("MITCAD_TESTRUN_CMAKE", "cmake");
    let mut command = Command::new(&cmake);
    command
        .arg("-S")
        .arg(root.join("source"))
        .arg("-B")
        .arg(root.join("build"));
    let set = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    if let Some(generator) = set("MITCAD_TESTRUN_GENERATOR") {
        command.arg("-G").arg(generator);
        if let Some(make) = set("MITCAD_TESTRUN_MAKE") {
            command.arg(format!("-DCMAKE_MAKE_PROGRAM={make}"));
        }
    }
    match scale {
        Some(value) => command.env(VARIABLE, value),
        None => command.env_remove(VARIABLE),
    };
    let out = command.output().unwrap();
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Each test's TIMEOUT in ctest's listing (None: none).
fn timeouts(root: &Path) -> Vec<(String, Option<f64>)> {
    let ctest = program("MITCAD_TESTRUN_CTEST", "ctest");
    let out = Command::new(&ctest)
        .arg("--test-dir")
        .arg(root.join("build"))
        .arg("--show-only=json-v1")
        .output()
        .unwrap();
    assert!(out.status.success());
    let listing: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let mut found = Vec::new();
    for test in listing["tests"].as_array().unwrap() {
        let name = test["name"].as_str().unwrap().to_owned();
        let timeout = test["properties"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|p| p["name"] == "TIMEOUT")
            .and_then(|p| p["value"].as_f64());
        found.push((name, timeout));
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

/// The runner's dry run on the build with the factor of its own run.
fn dry_run(root: &Path, scale: Option<&str>) -> String {
    let ctest = program("MITCAD_TESTRUN_CTEST", "ctest");
    let mut command = Command::new(env!("CARGO_BIN_EXE_mitcad-testrun"));
    command
        .arg("--build")
        .arg(root.join("build"))
        .arg("--out")
        .arg(root.join("out"))
        .arg("--profiles")
        .arg(root.join("profiles.json"))
        .args([
            "--measure",
            "--dry-run",
            "--no-record",
            "--no-cgroup",
            "--disk-floor",
            "0",
        ])
        .arg("--ctest")
        .arg(&ctest);
    match scale {
        Some(value) => command.env(VARIABLE, value),
        None => command.env_remove(VARIABLE),
    };
    let out = command.output().unwrap();
    let said = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    said
}

#[test]
fn a_build_configured_with_a_time_scale_has_its_timeouts_that_many_times_as_long() {
    let root = scratch("time_scale");
    project(&root);
    let configured = root.join("build/test-time-scale.txt");

    // Configured with 3: both timeouts three times as long (ctest's default
    // of 1500 s for the test without one), the factor in the build's file.
    configure(&root, Some("3"));
    assert_eq!(
        timeouts(&root),
        vec![
            ("fake.limited".to_owned(), Some(30.0)),
            ("fake.unlimited".to_owned(), Some(4500.0)),
        ]
    );
    assert_eq!(fs::read_to_string(&configured).unwrap().trim(), "3");
    // The runner with the same factor names it; without the variable it
    // names the build's other factor.
    let same = dry_run(&root, Some("3"));
    assert!(
        same.contains(
            "Time scale 3 (MITCAD_TEST_TIME_SCALE): the ctests' timeouts and the tests' own speed checks \
             3 times as long"
        ),
        "{same}"
    );
    let other = dry_run(&root, None);
    assert!(
        other.contains(
            "Time scale 1 (MITCAD_TEST_TIME_SCALE), but the build's ctest timeouts were configured with \
             time scale 3"
        ),
        "{other}"
    );

    // Configured without it: the timeouts as written, no line.
    configure(&root, None);
    assert_eq!(
        timeouts(&root),
        vec![
            ("fake.limited".to_owned(), Some(10.0)),
            ("fake.unlimited".to_owned(), None),
        ]
    );
    assert_eq!(fs::read_to_string(&configured).unwrap().trim(), "1");
    let unset = dry_run(&root, None);
    assert!(!unset.contains("Time scale"), "{unset}");
    fs::remove_dir_all(&root).unwrap();
}
