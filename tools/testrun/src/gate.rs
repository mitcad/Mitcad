// SPDX-License-Identifier: MIT
//! The caller's build step beside the run (mitcad#2964, `--build-gate`,
//! README.md "Tests beside the build step"). The check script starts its
//! ctest step right after the configure, beside its build step, so that the
//! crates' tests run while the C++ build still runs. Until the build step
//! has passed, only the early tests may start: a crate's test
//! (`core/cargo-tests.cmake run|parts <package>`) whose test binaries cargo
//! has reported linked (`crates::Watch`), of a crate that does not link the
//! C++ bridge (`crates::bridged`), and with no variable of its own naming a
//! path in the build folder. Everything else needs what the build step
//! makes (C++ test executables, the bridge library, mitcad-cli, the
//! application, generated files) and waits for it; when in doubt a test
//! waits. The state file holds the build step's state as its first word:
//! `ok` opens the gate, `failed` stops the run's running tests and leaves
//! the rest not run, anything else (`running`, empty, a missing file) holds
//! the tests that are not early.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// The build step's state as the run sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    /// The build step runs (or its state is not known yet): only the
    /// early tests start.
    Held,
    /// The build step passed: every test may start.
    Open,
    /// The build step failed: nothing more starts.
    Failed,
}

/// The state written in the file's text (its first word).
pub fn parse(text: &str) -> Gate {
    match text.split_whitespace().next() {
        Some("ok") => Gate::Open,
        Some("failed") => Gate::Failed,
        _ => Gate::Held,
    }
}

/// The state file's state; a file that cannot be read holds the tests.
pub fn read(path: &Path) -> Gate {
    fs::read_to_string(path).map_or(Gate::Held, |text| parse(&text))
}

/// Whether a test may start in this state (its other dependencies aside):
/// any once the build step has passed, only an early one while it runs,
/// none after it failed.
pub fn may_start(gate: Gate, early: bool) -> bool {
    match gate {
        Gate::Open => true,
        Gate::Held => early,
        Gate::Failed => false,
    }
}

/// A path as compared here: forward slashes, no slash at its end.
fn plain(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_owned()
}

/// Whether one of the test's variables (`NAME=value`, as ctest lists its
/// ENVIRONMENT) names a path in the build folder: a program or file the
/// build step makes. `builds` are the build folder's spellings (as given,
/// and resolved).
pub fn names_build(environment: &[String], builds: &[String]) -> bool {
    let folders: Vec<String> = builds
        .iter()
        .map(|b| plain(b))
        .filter(|b| !b.is_empty() && b != ".")
        .collect();
    environment.iter().any(|variable| {
        let value = plain(variable.split_once('=').map_or("", |(_, v)| v));
        folders.iter().any(|folder| {
            value.match_indices(folder.as_str()).any(|(at, _)| {
                // The folder itself or a path below it, not a longer name
                // that begins the same; a relative spelling only where a
                // path begins (an absolute one anywhere: when in doubt the
                // test waits).
                let before = value[..at].chars().next_back();
                let after = value[at + folder.len()..].chars().next();
                let starts = before.is_none_or(|c| matches!(c, ';' | ':' | '=' | ' ' | ','))
                    || folder.starts_with('/');
                starts && after.is_none_or(|c| matches!(c, '/' | ';' | ':' | ' ' | ','))
            })
        })
    })
}

/// Whether a crate's test may start before the build step has passed: its
/// package does not link the C++ bridge and none of its variables names
/// the build folder. (That cargo has linked the package's test binaries is
/// the runner's other condition, `crates::Watch`.)
pub fn early(
    package: &str,
    bridged: &BTreeSet<String>,
    environment: &[String],
    builds: &[String],
) -> bool {
    !bridged.contains(package) && !names_build(environment, builds)
}

/// The caller's crates' test build beside the run (`--built-beside-phase`,
/// mitcad#3025): whether its state file says it still builds, `planning`
/// or `running` as its first word. Until it has ended, the tests named
/// `--built-beside` (the same ctests, `core.cargo_build*`) do not start, so
/// that one such build runs at a time; any other word (`ok`, `none`), an
/// empty file or none lets them start: they then find the build done.
/// A second word is the process of the group that writes the file
/// (2.12.2026): when it is gone while the file still says it builds, the
/// group was killed before it could write its end (`beside_ended`).
pub fn beside_builds(text: &str) -> bool {
    matches!(text.split_whitespace().next(), Some("planning" | "running")) && !writer_gone(text)
}

/// Whether the caller's crates' test build beside the run has failed
/// (2.12.2026, check pipeline plan G3): its state file says `failed`, or
/// says it still builds while its writer's process is gone (killed). Its
/// tests named `--built-beside` are then not run: one owner per build, no
/// second build of it in the same check (on 2.12. the rebuilds after a kill
/// were killed again under the same memory pressure).
pub fn beside_failed(text: &str) -> bool {
    match text.split_whitespace().next() {
        Some("failed") => true,
        Some("planning" | "running") => writer_gone(text),
        _ => false,
    }
}

/// The state's second word, a process id, names a process that has ended
/// (on Linux and macOS; elsewhere never).
fn writer_gone(text: &str) -> bool {
    let Some(pid) = text
        .split_whitespace()
        .nth(1)
        .and_then(|w| w.parse::<u32>().ok())
    else {
        return false;
    };
    process_gone(pid)
}

/// Whether no process has the id: signal 0 finds none (ESRCH). Every Unix,
/// not only Linux's /proc: on macOS a killed group's state was otherwise
/// waited for until the run was stopped (0.80.0's macOS gate).
#[cfg(unix)]
fn process_gone(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    if pid <= 0 {
        return false;
    }
    // SAFETY: signal 0 only asks whether the process exists.
    let status = unsafe { libc::kill(pid, 0) };
    status != 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
}

#[cfg(not(unix))]
fn process_gone(_pid: u32) -> bool {
    false
}

/// The state file's answer (`beside_builds`); a file that cannot be read
/// holds nothing.
pub fn beside_read(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|text| beside_builds(&text))
}

/// The state file's answer (`beside_failed`); a file that cannot be read
/// has not failed.
pub fn beside_failed_read(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|text| beside_failed(&text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_state_file_opens_holds_or_fails() {
        assert_eq!(parse("ok\n"), Gate::Open);
        assert_eq!(parse("  failed\n"), Gate::Failed);
        assert_eq!(parse("running\n"), Gate::Held);
        assert_eq!(parse(""), Gate::Held);
        // A word that only begins the same is not the state.
        assert_eq!(parse("okay"), Gate::Held);
        let missing = std::env::temp_dir().join(format!(
            "mitcad-testrun-gate-missing-{}",
            std::process::id()
        ));
        assert_eq!(read(&missing), Gate::Held);
        let file = std::env::temp_dir().join(format!("mitcad-testrun-gate-{}", std::process::id()));
        fs::write(&file, "running\n").unwrap();
        assert_eq!(read(&file), Gate::Held);
        fs::write(&file, "ok\n").unwrap();
        assert_eq!(read(&file), Gate::Open);
        fs::write(&file, "failed\n").unwrap();
        assert_eq!(read(&file), Gate::Failed);
    }

    #[test]
    fn only_the_early_tests_start_while_the_build_runs() {
        // While the build step runs: the early tests, nothing else.
        assert!(may_start(Gate::Held, true));
        assert!(!may_start(Gate::Held, false));
        // Once it has passed: every test.
        assert!(may_start(Gate::Open, true));
        assert!(may_start(Gate::Open, false));
        // After it failed: none.
        assert!(!may_start(Gate::Failed, true));
        assert!(!may_start(Gate::Failed, false));
    }

    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn a_variable_naming_the_build_folder_makes_a_test_wait() {
        let builds = words("/src/build/dev /real/build/dev/");
        // A number, a program outside the build folder: early.
        assert!(!names_build(&words("MITCAD_RECOMPUTE_WORKERS=4"), &builds));
        assert!(!names_build(
            &words("MITCAD_TESTRUN_CTEST=/usr/bin/ctest MITCAD_TESTRUN_MAKE=/usr/bin/ninja"),
            &builds
        ));
        // A folder that only begins the same is another one.
        assert!(!names_build(&words("OUT=/src/build/dev2/x"), &builds));
        // The build folder, a file below it, either spelling, in a list.
        assert!(names_build(
            &words("MITCAD_CLI=/src/build/dev/tools/cli/mitcad-cli"),
            &builds
        ));
        assert!(names_build(&words("DIR=/real/build/dev"), &builds));
        assert!(names_build(
            &words("PATH=/usr/bin:/src/build/dev/bin"),
            &builds
        ));
        assert!(names_build(
            &words("LIB=C:\\src\\build\\dev\\bin\\bridge.dll"),
            &words("C:/src/build/dev")
        ));
        // A relative spelling counts where it starts a value.
        assert!(names_build(&words("FILE=build/dev/x"), &words("build/dev")));
        assert!(!names_build(
            &words("FILE=other/build/dev/x"),
            &words("build/dev")
        ));
        // No build folder given: nothing names it.
        assert!(!names_build(&words("X=/src/build/dev"), &words(". /")));
    }

    #[test]
    fn a_crate_that_links_the_bridge_waits() {
        let bridged: BTreeSet<String> =
            ["mitcad-ffi".to_owned(), "mitcad-app-tests".to_owned()].into();
        let builds = words("/b");
        assert!(early("mitcad-model", &bridged, &[], &builds));
        assert!(!early("mitcad-app-tests", &bridged, &[], &builds));
        assert!(!early(
            "mitcad-model",
            &bridged,
            &words("CLI=/b/cli"),
            &builds
        ));
    }

    #[test]
    fn the_build_beside_holds_its_tests_until_it_has_ended() {
        // Still planning or building: the tests built beside wait.
        assert!(beside_builds("planning\n"));
        assert!(beside_builds("running\n"));
        let me = std::process::id();
        assert!(beside_builds(&format!("  running {me}\n")));
        // Ended (passed or failed), never started, or nothing said.
        assert!(!beside_builds("ok\n"));
        assert!(!beside_builds("failed\n"));
        assert!(!beside_builds("none\n"));
        assert!(!beside_builds(""));
        assert!(!beside_builds("runningx"));
        let missing = std::env::temp_dir().join(format!(
            "mitcad-testrun-beside-missing-{}",
            std::process::id()
        ));
        assert!(!beside_read(&missing));
        let file =
            std::env::temp_dir().join(format!("mitcad-testrun-beside-{}", std::process::id()));
        fs::write(&file, "running\n").unwrap();
        assert!(beside_read(&file));
        fs::write(&file, "ok\n").unwrap();
        assert!(!beside_read(&file));
        fs::write(&file, "failed\n").unwrap();
        assert!(!beside_read(&file));
        assert!(beside_failed_read(&file));
    }

    #[test]
    fn a_build_beside_that_failed_or_was_killed_has_failed() {
        assert!(beside_failed("failed\n"));
        assert!(!beside_failed("ok\n"));
        assert!(!beside_failed("none\n"));
        assert!(!beside_failed(""));
        let me = std::process::id();
        assert!(!beside_failed(&format!("running {me}\n")));
        assert!(!beside_failed("running\n"));
        // Its writer's process has ended while the file says it builds
        // (Unix only, where signal 0 tells; `true` is no program on
        // Windows, mitcad#3145).
        if cfg!(unix) {
            let mut child = std::process::Command::new("true").spawn().unwrap();
            let gone = child.id();
            child.wait().unwrap();
            assert!(beside_failed(&format!("running {gone}\n")));
            assert!(beside_failed(&format!("planning {gone}\n")));
            assert!(!beside_builds(&format!("running {gone}\n")));
        }
    }
}
