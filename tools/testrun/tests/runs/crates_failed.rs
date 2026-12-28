// SPDX-License-Identifier: MIT
//! A cargo test build that fails: the tests of the crates it has linked run
//! all the same, the other crates' are not run.
//!
//! A build tree of its own: a cargo test build (`fake.cargo_build`, a fake
//! `core/cargo-tests.cmake build`) names `linked-pkg`'s test binary in its
//! messages right before it fails, and leaves an earlier build's list, which
//! names a binary of both crates. `fake.linked` and `fake.unlinked` are the
//! crates' tests, and `fake.linked_and_more` a test of `linked-pkg` that
//! requires a second setup, which fails too. Each notes the table it read.
//! The fake cargo answers `metadata`.
//!
//! The build's own script, `core/cargo-tests.cmake`, is run with a cargo
//! that notes its arguments and fails.
//!
//! The ctest and cmake to run: `MITCAD_TESTRUN_CTEST` and
//! `MITCAD_TESTRUN_CMAKE` (the build's own), else `ctest` and `cmake` on
//! the PATH. Unix only: the fake cargo is a shell script.
#![cfg(unix)]

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use crate::tree::{bracket, program, scratch};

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
  file(WRITE "$ENV{MITCAD_CARGO_MESSAGES}/debug.json" "${message}")
  message(FATAL_ERROR "cargo build --tests failed (101)")
elseif(mode STREQUAL "run")
  file(WRITE "${ROOT}/ran-${NAME}" "$ENV{MITCAD_CARGO_BINARIES}")
endif()
"#;

/// An executable shell script, written, synced and closed before anything
/// runs it.
fn shell_script(path: &Path, body: &str) {
    let mut file = fs::File::create(path).unwrap();
    write!(file, "#!/bin/sh\n{body}").unwrap();
    file.set_permissions(fs::Permissions::from_mode(0o755))
        .unwrap();
    file.sync_all().unwrap();
}

fn define(name: &str, value: &Path) -> String {
    format!("[==[-D{name}={}]==]", value.display())
}

fn build_tree(root: &Path, cmake: &str) {
    fs::write(root.join("fake/cargo-tests.cmake"), SCRIPT).unwrap();
    let metadata = r#"{"packages": [
        {"name": "linked-pkg", "id": "path+file:///x#linked-pkg@0.1.0", "dependencies": [],
         "targets": [{"kind": ["lib"], "name": "linked_pkg", "test": true}]},
        {"name": "broken-pkg", "id": "path+file:///x#broken-pkg@0.1.0", "dependencies": [],
         "targets": [{"kind": ["lib"], "name": "broken_pkg", "test": true}]}
    ]}"#;
    fs::write(root.join("metadata.json"), metadata).unwrap();
    let cargo = root.join("fake/cargo");
    shell_script(
        &cargo,
        &format!(
            "while IFS= read -r line || [ -n \"$line\" ]; do printf '%s\\n' \"$line\"; done < '{}'\n",
            root.join("metadata.json").display()
        ),
    );
    let message = format!(
        "{{\"reason\":\"compiler-artifact\",\"package_id\":\"path+file:///x#linked-pkg@0.1.0\",\"manifest_path\":\"{root}/Cargo.toml\",\"target\":{{\"kind\":[\"lib\"],\"name\":\"linked_pkg\"}},\"profile\":{{\"test\":true}},\"executable\":\"{root}/linked_pkg-0123\"}}\n",
        root = root.display()
    );
    fs::write(root.join("message.json"), message).unwrap();
    fs::write(root.join("linked_pkg-0123"), "this build's").unwrap();
    fs::write(root.join("old-0456"), "an earlier build's").unwrap();
    let list = root.join("build/tests-debug.tsv");
    let old = |package: &str| {
        format!(
            "{package}\t{root}\tlib x\t{root}/old-0456\n",
            root = root.display()
        )
    };
    fs::write(&list, old("broken-pkg") + &old("linked-pkg")).unwrap();
    let cmake = bracket(Path::new(cmake));
    let script = bracket(&root.join("fake/cargo-tests.cmake"));
    let defines = format!("{} {}", define("LIST", &list), define("ROOT", root));
    let run = |name: &str, package: &str| {
        format!(
            "add_test([==[fake.{name}]==] {cmake} {defines} -DNAME={name} -P {script} -- run {package})\n"
        )
    };
    let tests = format!(
        "add_test([==[fake.cargo_build]==] {cmake} {} {} {defines} -P {script} -- build linked-pkg broken-pkg)\n\
         add_test([==[fake.more]==] {cmake} -E false)\n\
         {}{}{}\
         set_tests_properties([==[fake.cargo_build]==] PROPERTIES FIXTURES_SETUP cargo_tests_debug)\n\
         set_tests_properties([==[fake.more]==] PROPERTIES FIXTURES_SETUP more)\n\
         set_tests_properties([==[fake.linked]==] [==[fake.unlinked]==] PROPERTIES FIXTURES_REQUIRED cargo_tests_debug)\n\
         set_tests_properties([==[fake.linked_and_more]==] PROPERTIES FIXTURES_REQUIRED \"cargo_tests_debug;more\")\n",
        define("CARGO", &cargo),
        define("MANIFEST", &root.join("Cargo.toml")),
        run("linked", "linked-pkg"),
        run("unlinked", "broken-pkg"),
        run("linked_and_more", "linked-pkg"),
    );
    fs::write(root.join("build/CTestTestfile.cmake"), tests).unwrap();
}

#[test]
fn a_failed_build_leaves_the_tests_of_the_crates_it_linked() {
    let root = scratch("a_failed_build_leaves_linked_crates", &["build", "fake"]);
    let cmake = program("MITCAD_TESTRUN_CMAKE", "cmake");
    build_tree(&root, &cmake);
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
        ])
        .arg("--ctest")
        .arg(program("MITCAD_TESTRUN_CTEST", "ctest"))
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
    assert_eq!(output.status.code(), Some(1), "{said}");
    // It ran from its crate's own table, though the message came last and the
    // list named an earlier build's binary.
    let table = fs::read_to_string(root.join("ran-linked")).unwrap_or_default();
    assert!(
        table.ends_with("cargo/debug/linked-pkg.tsv"),
        "{table}\n{said}"
    );
    // The crate that was not linked, and the test with another failed setup.
    assert!(!root.join("ran-unlinked").exists(), "{said}");
    assert!(!root.join("ran-linked_and_more").exists(), "{said}");
}

#[test]
fn the_build_empties_its_list_and_builds_what_cargo_test_does() {
    let root = scratch("the_build_empties_its_list", &["fake"]);
    let cargo = root.join("fake/cargo");
    shell_script(
        &cargo,
        &format!("echo \"$*\" > '{}/arguments'\nexit 101\n", root.display()),
    );
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core/cargo-tests.cmake");
    let list = root.join("tests.tsv");
    // The test profile's units and the examples; --release takes its place.
    for (release, profile) in [
        (
            None,
            "build --profile test --tests --examples --keep-going ",
        ),
        (
            Some("--release"),
            "build --release --tests --examples --keep-going ",
        ),
    ] {
        fs::write(&list, "fake-pkg\t/x\tlib fake_pkg\t/x/earlier-0123\n").unwrap();
        let output = Command::new(program("MITCAD_TESTRUN_CMAKE", "cmake"))
            .arg(format!("-DCARGO={}", cargo.display()))
            .arg(format!("-DMANIFEST={}/Cargo.toml", root.display()))
            .arg(format!("-DLIST={}", list.display()))
            .arg("-P")
            .arg(&script)
            .args(["--", "build"])
            .args(release)
            .arg("fake-pkg")
            .env_remove("MITCAD_CARGO_MESSAGES")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{said}");
        assert!(said.contains("cargo build --tests failed (101)"), "{said}");
        let arguments = fs::read_to_string(root.join("arguments")).unwrap();
        assert!(arguments.starts_with(profile), "{arguments}");
        assert!(arguments.contains(" -p fake-pkg "), "{arguments}");
        assert_eq!(fs::read_to_string(&list).unwrap(), "");
    }
}
