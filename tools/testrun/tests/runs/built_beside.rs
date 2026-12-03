// SPDX-License-Identifier: MIT
//! The crates' test build beside the run (mitcad#3025,
//! `--built-beside-phase`): while the caller's own run of the cargo test
//! build still builds, the runner's run of the same ctest (named
//! `--built-beside`) does not start, so that the build never runs twice at
//! once; the crates' tests whose binaries that build has linked start
//! meanwhile. Once its state file says it has ended (`ok`, or `failed`),
//! the runner's run starts.
//!
//! A build tree of its own: the cargo test build (`fake.cargo_build`, a
//! fake `core/cargo-tests.cmake build`, notes the state it saw) and a
//! crate's test of `fake-pkg` (`fake.crate`). The caller's build beside
//! the run has written the crate's messages (`--cargo-messages`) and its
//! state file says `running`. `fake.crate` notes the state it saw and then
//! writes the next one into the file itself, as the check script does when
//! its group ends. The fake cargo answers `metadata`.
//!
//! The ctest and cmake to run: `MITCAD_TESTRUN_CTEST` and
//! `MITCAD_TESTRUN_CMAKE` (the build's own), else `ctest` and `cmake` on
//! the PATH. Unix only: the fake cargo is a shell script.
#![cfg(unix)]

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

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
    fs::create_dir_all(root.join("fake")).unwrap();
    fs::create_dir_all(root.join("messages")).unwrap();
    root
}

/// The fake `core/cargo-tests.cmake`: `build` lists the crate's binary and
/// notes the state of the build beside it saw in `seen-build`; `run
/// <package>` needs its crate's table, notes the state it saw in
/// `seen-<package>` and then writes NEXT into the state file.
const SCRIPT: &str = r#"
set(args)
set(after FALSE)
math(EXPR last "${CMAKE_ARGC} - 1")
foreach(i RANGE ${last})
  if(after)
    list(APPEND args "${CMAKE_ARGV${i}}")
  elseif("${CMAKE_ARGV${i}}" STREQUAL "--")
    set(after TRUE)
  endif()
endforeach()
list(GET args 0 mode)
if(mode STREQUAL "build")
  file(WRITE "${LIST}" "fake-pkg\t${ROOT}\tlib fake_pkg\t${ROOT}/fake_pkg-0123\n")
  file(READ "${ROOT}/phase" state)
  string(STRIP "${state}" state)
  file(WRITE "${ROOT}/seen-build" "${state}")
elseif(mode STREQUAL "run")
  list(GET args 1 package)
  if("$ENV{MITCAD_CARGO_BINARIES}" STREQUAL "")
    message(FATAL_ERROR "no table of the crate's binaries")
  endif()
  file(READ "${ROOT}/phase" state)
  string(STRIP "${state}" state)
  file(WRITE "${ROOT}/seen-${package}" "${state}")
  file(WRITE "${ROOT}/phase" "${NEXT}\n")
endif()
"#;

fn build_tree(root: &Path, cmake: &str, next: &str) {
    fs::write(root.join("fake/cargo-tests.cmake"), SCRIPT).unwrap();
    let cargo = root.join("fake/cargo");
    let metadata = r#"{"packages": [
        {"name": "fake-pkg", "id": "path+file:///x#fake-pkg@0.1.0", "dependencies": [],
         "targets": [{"kind": ["lib"], "name": "fake_pkg", "test": true}]}
    ]}"#;
    fs::write(root.join("metadata.json"), metadata).unwrap();
    // A fake cargo that needs only /bin/sh and its builtins, written,
    // synced and closed before anything runs it.
    {
        let mut file = fs::File::create(&cargo).unwrap();
        let metadata = root.join("metadata.json");
        write!(
            file,
            "#!/bin/sh\nwhile IFS= read -r line || [ -n \"$line\" ]; do printf '%s\\n' \"$line\"; done < '{}'\n",
            metadata.display()
        )
        .unwrap();
        file.set_permissions(fs::Permissions::from_mode(0o755))
            .unwrap();
        file.sync_all().unwrap();
    }
    // The caller's cargo test build beside the run has linked the crate's
    // test binaries and still builds.
    let message = format!(
        "{{\"reason\":\"compiler-artifact\",\"package_id\":\"path+file:///x#fake-pkg@0.1.0\",\"manifest_path\":\"{root}/Cargo.toml\",\"target\":{{\"kind\":[\"lib\"],\"name\":\"fake_pkg\"}},\"profile\":{{\"test\":true}},\"executable\":\"{root}/fake_pkg-0123\"}}\n",
        root = root.display()
    );
    fs::write(root.join("messages/debug.json"), message).unwrap();
    // The binary the message names (mitcad#3021: the crate's tests wait
    // until it exists, and without it the run waited for ever).
    fs::write(root.join("fake_pkg-0123"), "").unwrap();
    fs::write(root.join("phase"), "running\n").unwrap();
    let cmake = bracket(Path::new(cmake));
    let script = bracket(&root.join("fake/cargo-tests.cmake"));
    let list = root.join("build/tests-debug.tsv");
    let define = |name: &str, value: &str| format!("[==[-D{name}={value}]==]");
    let path = |p: &Path| p.display().to_string();
    let defines = format!(
        "{} {} {}",
        define("LIST", &path(&list)),
        define("ROOT", &path(root)),
        define("NEXT", next)
    );
    let tests = format!(
        "add_test([==[fake.cargo_build]==] {cmake} {} {} {defines} -P {script} -- build fake-pkg)\n\
         add_test([==[fake.crate]==] {cmake} {defines} -P {script} -- run fake-pkg)\n\
         set_tests_properties([==[fake.cargo_build]==] PROPERTIES FIXTURES_SETUP cargo_tests_debug)\n\
         set_tests_properties([==[fake.crate]==] PROPERTIES FIXTURES_REQUIRED cargo_tests_debug)\n",
        define("CARGO", &path(&cargo)),
        define("MANIFEST", &path(&root.join("Cargo.toml"))),
    );
    fs::write(root.join("build/CTestTestfile.cmake"), tests).unwrap();
}

/// Runs the runner on the tree with the build beside it; what it said, its
/// exit code. A run that has not ended in two minutes (a test held for
/// good) is stopped and fails the test.
fn run(root: &Path) -> (String, Option<i32>) {
    let ctest = program("MITCAD_TESTRUN_CTEST", "ctest");
    let mut child = Command::new(env!("CARGO_BIN_EXE_mitcad-testrun"))
        .arg("--build")
        .arg(root.join("build"))
        .arg("--out")
        .arg(root.join("out"))
        .arg("--profiles")
        .arg(root.join("profiles.json"))
        .args([
            "--schedule",
            "--no-record",
            "--no-cgroup",
            "--no-cluster",
            "--disk-floor",
            "0",
            "--built-beside",
            "fake.cargo_build",
        ])
        .arg("--cargo-messages")
        .arg(root.join("messages"))
        .arg("--built-beside-phase")
        .arg(root.join("phase"))
        .arg("--ctest")
        .arg(&ctest)
        .env_remove("MITCAD_CLUSTER")
        .env_remove("MITCAD_CARGO_MESSAGES")
        .env_remove("MITCAD_CARGO_BINARIES")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(120);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let output = child.wait_with_output().unwrap();
    let said = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (said, output.status.code())
}

fn seen(root: &Path, what: &str) -> String {
    fs::read_to_string(root.join(format!("seen-{what}"))).unwrap_or_else(|_| "not run".to_owned())
}

#[test]
fn the_build_starts_only_after_the_build_beside_has_ended() {
    let root = scratch("the_build_waits_for_the_build_beside");
    let cmake = program("MITCAD_TESTRUN_CMAKE", "cmake");
    build_tree(&root, &cmake, "ok");
    let (said, code) = run(&root);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("Crates' test build beside the run"), "{said}");
    // The crate's test ran from the build beside while it still built; the
    // runner's own run of the build waited for its end.
    assert_eq!(seen(&root, "fake-pkg"), "running", "{said}");
    assert_eq!(seen(&root, "build"), "ok", "{said}");
    assert!(
        said.contains("the crates' test build beside the run has ended"),
        "{said}"
    );
}

#[test]
fn a_failed_build_beside_is_not_built_again() {
    // One owner per build (2.12.2026, check pipeline plan G3): after the
    // build beside failed, the runner does not build it again in the same
    // run; its row is not run and says why.
    let root = scratch("a_failed_build_beside_is_not_built_again");
    let cmake = program("MITCAD_TESTRUN_CMAKE", "cmake");
    build_tree(&root, &cmake, "failed");
    let (said, _) = run(&root);
    assert_eq!(seen(&root, "fake-pkg"), "running", "{said}");
    assert_eq!(seen(&root, "build"), "not run", "{said}");
    assert!(said.contains("not built again in this run"), "{said}");
}

#[test]
fn a_killed_build_beside_is_not_waited_for() {
    // The group beside was killed before it wrote its end: its state still
    // says it builds, with a process that is gone. The run neither waits for
    // ever nor builds it again.
    let root = scratch("a_killed_build_beside_is_not_waited_for");
    let cmake = program("MITCAD_TESTRUN_CMAKE", "cmake");
    build_tree(&root, &cmake, "running");
    let mut child = Command::new("true").spawn().unwrap();
    let gone = child.id();
    child.wait().unwrap();
    fs::write(root.join("phase"), format!("running {gone}\n")).unwrap();
    let (said, code) = run(&root);
    assert!(
        code.is_some(),
        "the run was stopped after two minutes: {said}"
    );
    assert_eq!(seen(&root, "build"), "not run", "{said}");
    assert!(said.contains("failed or was killed"), "{said}");
}
