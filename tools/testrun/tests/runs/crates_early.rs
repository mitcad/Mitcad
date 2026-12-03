// SPDX-License-Identifier: MIT
//! The crates' tests by crate (mitcad#2906): a crate's test starts as soon
//! as the cargo test build has linked its crate's test binaries, before the
//! build has ended.
//!
//! A build tree of its own with the two kinds of ctest of
//! `core/cargo-tests.cmake`, run by a fake script of that name: its
//! `build` writes a mark that it has linked, the test binary and the
//! binary's `compiler-artifact` message into
//! `MITCAD_CARGO_MESSAGES/debug.json`, then takes four seconds more and
//! writes its list and a mark of its end; its `run` passes only with the
//! crate's table (`MITCAD_CARGO_BINARIES`) naming the crate, and notes
//! whether this build had linked and whether it had ended. The
//! workspace's test targets come from a fake cargo's `metadata`. The
//! crate's test must start before the build has ended, with the table,
//! and the run pass.
//!
//! mitcad#3021: with an earlier run's messages and binary left in the run's
//! folder (the build links two seconds later, `link-later`), and with the
//! message two seconds before its binary (`message-first`), the crate's
//! test must still start only after this build has linked its binary.
//!
//! The ctest and cmake to run: `MITCAD_TESTRUN_CTEST` and
//! `MITCAD_TESTRUN_CMAKE` (the build's own), else `ctest` and `cmake` on
//! the PATH. Unix only: the fake cargo is a shell script.
#![cfg(unix)]

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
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
    fs::create_dir_all(root.join("fake")).unwrap();
    root
}

/// The fake `core/cargo-tests.cmake`.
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
  file(READ "${ROOT}/message.json" message)
  file(MAKE_DIRECTORY "$ENV{MITCAD_CARGO_MESSAGES}")
  if(EXISTS "${ROOT}/link-later")
    execute_process(COMMAND "${CMAKE_COMMAND}" -E sleep 2)
  endif()
  # The mark first: a test that sees this build's binary sees the mark.
  if(EXISTS "${ROOT}/message-first")
    file(WRITE "$ENV{MITCAD_CARGO_MESSAGES}/debug.json" "${message}")
    execute_process(COMMAND "${CMAKE_COMMAND}" -E sleep 2)
    file(WRITE "${ROOT}/linked" "")
    file(WRITE "${ROOT}/fake_pkg-0123" "this build's")
  else()
    file(WRITE "${ROOT}/linked" "")
    file(WRITE "${ROOT}/fake_pkg-0123" "this build's")
    file(WRITE "$ENV{MITCAD_CARGO_MESSAGES}/debug.json" "${message}")
  endif()
  execute_process(COMMAND "${CMAKE_COMMAND}" -E sleep 4)
  file(WRITE "${LIST}" "fake-pkg\t${ROOT}\tlib fake_pkg\t${ROOT}/fake_pkg-0123\n")
  file(WRITE "${ROOT}/build-ended" "")
elseif(mode STREQUAL "run")
  if("$ENV{MITCAD_CARGO_BINARIES}" STREQUAL "")
    message(FATAL_ERROR "no table of the crate's binaries")
  endif()
  file(READ "$ENV{MITCAD_CARGO_BINARIES}" table)
  if(NOT table MATCHES "^fake-pkg\t")
    message(FATAL_ERROR "the table does not name the crate: ${table}")
  endif()
  if(NOT EXISTS "${ROOT}/linked")
    file(WRITE "${ROOT}/started" "before this build linked its binary")
  elseif(EXISTS "${ROOT}/build-ended")
    file(WRITE "${ROOT}/started" "after the build")
  else()
    file(WRITE "${ROOT}/started" "before the build ended")
  endif()
endif()
"#;

fn build_tree(root: &Path, cmake: &str) {
    fs::write(root.join("fake/cargo-tests.cmake"), SCRIPT).unwrap();
    let cargo = root.join("fake/cargo");
    let metadata = r#"{"packages": [{"name": "fake-pkg", "id": "path+file:///x#fake-pkg@0.1.0", "targets": [{"kind": ["lib"], "name": "fake_pkg", "test": true}]}]}"#;
    fs::write(root.join("metadata.json"), metadata).unwrap();
    // A fake cargo that needs only /bin/sh and its builtins (the cluster's
    // nodes have bs6's packages, not every interpreter), written, synced and
    // closed before anything runs it.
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
    let message = format!(
        "{{\"reason\":\"compiler-artifact\",\"package_id\":\"path+file:///x#fake-pkg@0.1.0\",\"manifest_path\":\"{root}/Cargo.toml\",\"target\":{{\"kind\":[\"lib\"],\"name\":\"fake_pkg\"}},\"profile\":{{\"test\":true}},\"executable\":\"{root}/fake_pkg-0123\"}}\n",
        root = root.display()
    );
    fs::write(root.join("message.json"), message).unwrap();
    let cmake = bracket(Path::new(cmake));
    let script = bracket(&root.join("fake/cargo-tests.cmake"));
    let list = root.join("build/tests-debug.tsv");
    // A bracket argument only counts as one at the start of an argument:
    // each whole `-DNAME=value` goes into brackets (`-DCARGO=[==[...]==]`
    // kept the brackets in the value, and the runner found no such cargo).
    let define = |name: &str, path: &Path| format!("[==[-D{name}={}]==]", path.display());
    let defines = format!("{} {}", define("LIST", &list), define("ROOT", root));
    let tests = format!(
        "add_test([==[fake.cargo_build]==] {cmake} {} {} {defines} -P {script} -- build fake-pkg)\n\
         add_test([==[fake.crate]==] {cmake} {defines} -P {script} -- run fake-pkg)\n\
         set_tests_properties([==[fake.cargo_build]==] PROPERTIES FIXTURES_SETUP cargo_tests_debug)\n\
         set_tests_properties([==[fake.crate]==] PROPERTIES FIXTURES_REQUIRED cargo_tests_debug)\n",
        define("CARGO", &cargo),
        define("MANIFEST", &root.join("Cargo.toml")),
    );
    fs::write(root.join("build/CTestTestfile.cmake"), tests).unwrap();
}

/// Runs the runner on the tree; what it said, its exit code.
fn run(root: &Path) -> (String, Option<i32>) {
    let ctest = program("MITCAD_TESTRUN_CTEST", "ctest");
    let output = Command::new(env!("CARGO_BIN_EXE_mitcad-testrun"))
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
            // The machine's own load and memory must not hold the crate's
            // test back until the build has ended: under a busy check
            // (0.80.0-rc1's release gate, the system at 100 % CPU) the CPU
            // gate held it, it started after the build without its table
            // and the test failed for the host, not the runner.
            "--cpu-gate",
            "2",
            "--memory-floor",
            "0",
        ])
        .arg("--ctest")
        .arg(&ctest)
        .env_remove("MITCAD_CLUSTER")
        .env_remove("MITCAD_CARGO_MESSAGES")
        .env_remove("MITCAD_CARGO_BINARIES")
        .output()
        .unwrap();
    let said = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (said, output.status.code())
}

fn started(root: &Path) -> String {
    fs::read_to_string(root.join("started")).unwrap_or_default()
}

#[test]
fn a_crates_tests_start_once_its_binaries_are_linked() {
    let root = scratch("a_crates_tests_start_early");
    let cmake = program("MITCAD_TESTRUN_CMAKE", "cmake");
    build_tree(&root, &cmake);
    let (said, code) = run(&root);
    assert_eq!(code, Some(0), "{said}");
    assert!(
        said.contains("Crates' tests by crate: 1 tests of 1 crates"),
        "{said}"
    );
    assert!(
        said.contains("fake-pkg: its test binaries are linked"),
        "{said}"
    );
    assert_eq!(started(&root), "before the build ended", "{said}");
    // The crate's table, in the form of the build's list.
    let table = fs::read_to_string(root.join("out/cargo/debug/fake-pkg.tsv")).unwrap();
    assert_eq!(
        table,
        format!(
            "fake-pkg\t{}\tlib fake_pkg\t{}/fake_pkg-0123\n",
            root.display(),
            root.display()
        )
    );
}

#[test]
fn an_earlier_runs_build_does_not_start_a_crates_tests() {
    // mitcad#3021: the check slot's previous run left its build's messages
    // in the run's folder, naming the crate's binary, which is still there
    // from that build. This run's build links it again two seconds after
    // it starts: the crate's test waits for that, not runs the old binary.
    let root = scratch("an_earlier_runs_build_does_not_count");
    let cmake = program("MITCAD_TESTRUN_CMAKE", "cmake");
    build_tree(&root, &cmake);
    fs::write(root.join("link-later"), "").unwrap();
    fs::write(root.join("fake_pkg-0123"), "the earlier build's").unwrap();
    let earlier = root.join("out/cargo/fake.cargo_build");
    fs::create_dir_all(&earlier).unwrap();
    fs::copy(root.join("message.json"), earlier.join("debug.json")).unwrap();
    let (said, code) = run(&root);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(started(&root), "before the build ended", "{said}");
}

#[test]
fn a_crates_tests_wait_for_a_binary_not_yet_there() {
    // mitcad#3021: the messages name the crate's binary two seconds before
    // it is there (no earlier build's binary either, as after `cargo
    // clean`): the crate's test waits for it rather than fail on a missing
    // file, and still starts before the build has ended.
    let root = scratch("a_crates_tests_wait_for_their_binary");
    let cmake = program("MITCAD_TESTRUN_CMAKE", "cmake");
    build_tree(&root, &cmake);
    fs::write(root.join("message-first"), "").unwrap();
    let (said, code) = run(&root);
    assert_eq!(code, Some(0), "{said}");
    assert!(
        said.contains("is not there yet; its tests wait for it"),
        "{said}"
    );
    assert_eq!(started(&root), "before the build ended", "{said}");
}
