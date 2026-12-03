// SPDX-License-Identifier: MIT
//! The tests beside the caller's build step (mitcad#2964, `--build-gate`):
//! while the build step runs, only a crate's test whose test binaries cargo
//! has reported linked starts, and only when its crate does not link the
//! C++ bridge; everything else waits for the build step to pass, and
//! nothing more starts once it has failed.
//!
//! A build tree of its own: the cargo test build (`fake.cargo_build`, a
//! fake `core/cargo-tests.cmake build`), a crate's test of `fake-pkg`
//! (`fake.crate`), one of `fake-glue`, which depends on a package that
//! links native code (`fake.glue`), and a test that is no crate's
//! (`fake.cpp`, as a C++ test). The caller's cargo build beside the run
//! has written both crates' messages (`--cargo-messages`); the build
//! step's state file says `running`. `fake.crate` is the only test that
//! may start: it notes the state it saw and writes the next one into the
//! file itself (`ok` or `failed`), as the check script does when its build
//! step ends. Each other test notes the state it saw. The fake cargo
//! answers `metadata`.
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

/// The fake `core/cargo-tests.cmake`: `build` lists both crates' binaries;
/// `run <package>` needs its crate's table, notes the build step's state it
/// saw in `seen-<package>`, and for `fake-pkg` then writes NEXT into the
/// state file.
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
  file(WRITE "${LIST}" "fake-glue\t${ROOT}\tlib fake_glue\t${ROOT}/fake_glue-0123\nfake-pkg\t${ROOT}\tlib fake_pkg\t${ROOT}/fake_pkg-0123\n")
  file(READ "${ROOT}/gate" state)
  string(STRIP "${state}" state)
  file(WRITE "${ROOT}/seen-build" "${state}")
elseif(mode STREQUAL "run")
  list(GET args 1 package)
  if("$ENV{MITCAD_CARGO_BINARIES}" STREQUAL "")
    message(FATAL_ERROR "no table of the crate's binaries")
  endif()
  file(READ "${ROOT}/gate" state)
  string(STRIP "${state}" state)
  file(WRITE "${ROOT}/seen-${package}" "${state}")
  if(package STREQUAL "fake-pkg")
    file(WRITE "${ROOT}/gate" "${NEXT}\n")
  endif()
endif()
"#;

/// The fake C++ test: notes the build step's state it saw.
const OTHER: &str = r#"
file(READ "${ROOT}/gate" state)
string(STRIP "${state}" state)
file(WRITE "${ROOT}/seen-cpp" "${state}")
"#;

fn message(root: &Path, package: &str, target: &str) -> String {
    format!(
        "{{\"reason\":\"compiler-artifact\",\"package_id\":\"path+file:///x#{package}@0.1.0\",\"manifest_path\":\"{root}/Cargo.toml\",\"target\":{{\"kind\":[\"lib\"],\"name\":\"{target}\"}},\"profile\":{{\"test\":true}},\"executable\":\"{root}/{target}-0123\"}}\n",
        root = root.display()
    )
}

fn build_tree(root: &Path, cmake: &str, next: &str) {
    fs::write(root.join("fake/cargo-tests.cmake"), SCRIPT).unwrap();
    fs::write(root.join("fake/other.cmake"), OTHER).unwrap();
    let cargo = root.join("fake/cargo");
    let metadata = r#"{"packages": [
        {"name": "fake-pkg", "id": "path+file:///x#fake-pkg@0.1.0", "dependencies": [],
         "targets": [{"kind": ["lib"], "name": "fake_pkg", "test": true}]},
        {"name": "fake-glue", "id": "path+file:///x#fake-glue@0.1.0",
         "dependencies": [{"name": "fake-native", "kind": null}],
         "targets": [{"kind": ["lib"], "name": "fake_glue", "test": true}]},
        {"name": "fake-native", "id": "path+file:///x#fake-native@0.1.0", "links": "native", "dependencies": [],
         "targets": [{"kind": ["lib"], "name": "fake_native", "test": false}]}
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
    // The caller's cargo test build beside the run has linked both crates'
    // test binaries: they are there (cargo names a binary once it is
    // linked; the runner holds a crate whose binary it does not see,
    // mitcad#3021).
    fs::write(root.join("fake_pkg-0123"), "").unwrap();
    fs::write(root.join("fake_glue-0123"), "").unwrap();
    let mut messages = message(root, "fake-pkg", "fake_pkg");
    messages.push_str(&message(root, "fake-glue", "fake_glue"));
    fs::write(root.join("messages/debug.json"), messages).unwrap();
    // The build step runs.
    fs::write(root.join("gate"), "running\n").unwrap();
    let cmake = bracket(Path::new(cmake));
    let script = bracket(&root.join("fake/cargo-tests.cmake"));
    let other = bracket(&root.join("fake/other.cmake"));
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
        "add_test([==[fake.cargo_build]==] {cmake} {} {} {defines} -P {script} -- build fake-pkg fake-glue)\n\
         add_test([==[fake.crate]==] {cmake} {defines} -P {script} -- run fake-pkg)\n\
         add_test([==[fake.glue]==] {cmake} {defines} -P {script} -- run fake-glue)\n\
         add_test([==[fake.cpp]==] {cmake} {} -P {other})\n\
         set_tests_properties([==[fake.cargo_build]==] PROPERTIES FIXTURES_SETUP cargo_tests_debug)\n\
         set_tests_properties([==[fake.crate]==] [==[fake.glue]==] PROPERTIES FIXTURES_REQUIRED cargo_tests_debug)\n",
        define("CARGO", &path(&cargo)),
        define("MANIFEST", &path(&root.join("Cargo.toml"))),
        define("ROOT", &path(root)),
    );
    fs::write(root.join("build/CTestTestfile.cmake"), tests).unwrap();
}

/// Runs the runner on the tree with the gate; what it said, its exit code.
/// A run that has not ended in two minutes (a test held for good) is
/// stopped and fails the test.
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
            // The machine's own load and memory must not decide which test
            // starts first: under a busy check (0.80.0-rc1's release gate,
            // the system at 100 % CPU) the CPU gate held the crate's test
            // until the build had ended, and it ran without its table.
            "--cpu-gate",
            "2",
            "--memory-floor",
            "0",
        ])
        .arg("--cargo-messages")
        .arg(root.join("messages"))
        .arg("--build-gate")
        .arg(root.join("gate"))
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
fn only_the_crates_tests_run_while_the_build_step_runs() {
    let root = scratch("only_the_crates_tests_run_beside_the_build");
    let cmake = program("MITCAD_TESTRUN_CMAKE", "cmake");
    build_tree(&root, &cmake, "ok");
    let (said, code) = run(&root);
    assert_eq!(code, Some(0), "{said}");
    assert!(
        said.contains("1 of them may start before the build step beside the run has passed"),
        "{said}"
    );
    // The crate's test ran while the build step ran; the crate that links
    // native code, the cargo test build and the test that is no crate's
    // waited for it to pass.
    assert_eq!(seen(&root, "fake-pkg"), "running", "{said}");
    assert_eq!(seen(&root, "fake-glue"), "ok", "{said}");
    assert_eq!(seen(&root, "build"), "ok", "{said}");
    assert_eq!(seen(&root, "cpp"), "ok", "{said}");
    assert!(
        said.contains("the build step beside the run has passed"),
        "{said}"
    );
}

#[test]
fn a_failed_build_step_leaves_the_waiting_tests_not_run() {
    let root = scratch("a_failed_build_step_stops_the_run");
    let cmake = program("MITCAD_TESTRUN_CMAKE", "cmake");
    build_tree(&root, &cmake, "failed");
    let (said, code) = run(&root);
    assert_ne!(code, Some(0), "{said}");
    assert!(code.is_some(), "the run did not end: {said}");
    assert!(
        said.contains("the build step beside the run failed"),
        "{said}"
    );
    assert_eq!(seen(&root, "fake-pkg"), "running", "{said}");
    for what in ["fake-glue", "build", "cpp"] {
        assert_eq!(seen(&root, what), "not run", "{what}: {said}");
    }
    let results = fs::read_to_string(root.join("out/results.tsv")).unwrap();
    for name in ["fake.glue", "fake.cargo_build", "fake.cpp"] {
        assert!(
            results
                .lines()
                .any(|line| line.starts_with(&format!("{name}\tnot run"))),
            "{name}: {results}"
        );
    }
}
