// SPDX-License-Identifier: MIT
//! What the runner takes from ctest: the tests and their properties
//! (`ctest --show-only=json-v1`), the command line that runs one test,
//! and the result line ctest prints for it.

use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use crate::limit;

/// One test of the build tree, with the properties the scheduler needs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TestDef {
    pub name: String,
    /// Has a command (ctest lists tests of other configurations without).
    pub available: bool,
    pub disabled: bool,
    pub depends: Vec<String>,
    pub fixtures_setup: Vec<String>,
    pub fixtures_cleanup: Vec<String>,
    pub fixtures_required: Vec<String>,
    pub resource_locks: Vec<String>,
    pub run_serial: bool,
    pub processors: f64,
    pub timeout: Option<f64>,
    pub labels: Vec<String>,
    /// The command's words and ENVIRONMENT (changed.rs).
    pub command: Vec<String>,
    pub environment: Vec<String>,
}

/// The label of a test that measures its own time (mitcad#2953): its
/// RUN_SERIAL keeps the processors to itself, not the build tree.
pub const TIMING_LABEL: &str = "timing";

impl TestDef {
    /// A timed test: RUN_SERIAL with the `timing` label (the CLI's
    /// recompute and meshing timings). The runner counts it as
    /// timing-sensitive and runs it alone on its own host (a node below
    /// the sensitive threshold, or the machine of the run) rather than
    /// alone across every host of the run: under plain `ctest -j` its
    /// RUN_SERIAL holds as before.
    pub fn timed(&self) -> bool {
        self.run_serial && self.labels.iter().any(|l| l == TIMING_LABEL)
    }

    /// RUN_SERIAL across all the hosts of the run (the build tree is
    /// shared): every RUN_SERIAL test but a timed one.
    pub fn serial_across(&self) -> bool {
        self.run_serial && !self.timed()
    }

    /// A test that runs only on request (the `extra-slow` label,
    /// mitcad#5264).
    pub fn extra_slow(&self) -> bool {
        self.labels.iter().any(|l| l == EXTRA_SLOW_LABEL)
    }

    /// A test that runs only on a cluster node (the `node-only` label,
    /// mitcad#5268).
    pub fn node_only(&self) -> bool {
        self.labels.iter().any(|l| l == NODE_ONLY_LABEL)
    }

    /// A test that runs only on the machine of the run (the `here-only`
    /// label, mitcad#5694).
    pub fn here_only(&self) -> bool {
        self.labels.iter().any(|l| l == HERE_ONLY_LABEL)
    }

    /// Whether the test keeps to the machine of the run in a run with
    /// nodes: it sets up or cleans up a fixture, or is labelled here-only
    /// (`cluster::Movable::fixture`). A fixture's test labelled node-only
    /// goes to a node as any other (mitcad#7329): what it leaves is in the
    /// build tree, which the hosts share.
    pub fn keeps_here(&self) -> bool {
        let fixture = !self.fixtures_setup.is_empty() || !self.fixtures_cleanup.is_empty();
        self.here_only() || (fixture && !self.node_only())
    }
}

/// The label of the tests that run only on the machine of the run
/// (mitcad#5694): one that uses what the nodes lack, such as a graphics
/// adapter with its driver, and that a node would only skip. No node takes
/// it, by the run's own rules or through the queue; a run without nodes
/// runs it as any other test. With `node-only` too, this label wins.
pub const HERE_ONLY_LABEL: &str = "here-only";

/// The label of the tests that run only on a cluster node (mitcad#5268):
/// in a run with nodes such a test waits for a node and never starts on
/// the machine of the run, but one that no node could take (the runner's
/// strand rule, mitcad#4852) or that keeps to that machine anyway (it sets
/// up or cleans up a fixture, it lost its node twice). A run without nodes
/// runs it as any other test. One `LABELS node-only` in a test's
/// `set_tests_properties` moves it there; it combines with other labels
/// (`extra-slow`).
pub const NODE_ONLY_LABEL: &str = "node-only";

/// The label of the tests that run only on request (mitcad#5264): a run
/// leaves them out unless `--extra-slow` adds them or `--only-extra-slow`
/// runs only them (`split_extra_slow`). One `LABELS extra-slow` in a test's
/// `set_tests_properties` moves it there.
pub const EXTRA_SLOW_LABEL: &str = "extra-slow";

/// What a run does with the `extra-slow` tests of its selection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExtraSlow {
    /// Leaves them out (the default of every run).
    #[default]
    Leave,
    /// `--extra-slow`: runs them with the others.
    Add,
    /// `--only-extra-slow`: runs only them (with the setup and cleanup
    /// tests of the fixtures they require).
    Only,
}

/// The tests a run keeps by its `ExtraSlow`, in the listing's order, and
/// the names of the `extra-slow` tests it leaves out.
pub fn split_extra_slow(defs: Vec<TestDef>, mode: ExtraSlow) -> (Vec<TestDef>, Vec<String>) {
    let mut keep: Vec<bool> = match mode {
        ExtraSlow::Add => return (defs, Vec::new()),
        ExtraSlow::Leave => defs.iter().map(|def| !def.extra_slow()).collect(),
        ExtraSlow::Only => defs.iter().map(TestDef::extra_slow).collect(),
    };
    if mode == ExtraSlow::Only && keep.iter().any(|&k| k) {
        add_fixture_tests(&defs, &mut keep);
    }
    let mut left_out = Vec::new();
    let mut kept = Vec::new();
    for (def, k) in defs.into_iter().zip(keep) {
        if k {
            kept.push(def);
        } else if def.extra_slow() {
            left_out.push(def.name);
        }
    }
    (kept, left_out)
}

/// The line that names the `extra-slow` tests a run left out (at most 10
/// names, then a count of the rest).
pub fn extra_slow_note(left_out: &[String]) -> Option<String> {
    if left_out.is_empty() {
        return None;
    }
    let shown: Vec<&str> = left_out.iter().take(10).map(String::as_str).collect();
    let more = left_out.len() - shown.len();
    let rest = if more > 0 {
        format!(" and {more} more")
    } else {
        String::new()
    };
    Some(format!(
        "left out: {EXTRA_SLOW_LABEL} {}{rest} (run on request: --extra-slow or --only-extra-slow)",
        shown.join(", ")
    ))
}

/// A property's value as a list of strings: a JSON list, or one string
/// (ctest writes lists as arrays; a single value may come as a string).
fn strings(value: &Value) -> Vec<String> {
    match value {
        Value::Array(items) => items
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        Value::String(s) if !s.is_empty() => s.split(';').map(str::to_owned).collect(),
        _ => Vec::new(),
    }
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|v| v != 0.0),
        Value::String(s) => true_word(s),
        _ => false,
    }
}

/// CMake's true constants that ctest might pass through as text.
fn true_word(s: &str) -> bool {
    let upper = s.trim().to_ascii_uppercase();
    upper == "1" || upper == "ON" || upper == "TRUE" || upper == "YES"
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// The tests of `ctest --show-only=json-v1`, in ctest's order.
pub fn parse_tests(json: &str) -> Result<Vec<TestDef>, String> {
    let root: Value =
        serde_json::from_str(json).map_err(|e| format!("ctest's JSON does not parse: {e}"))?;
    let Some(tests) = root.get("tests").and_then(Value::as_array) else {
        return Err("ctest's JSON has no tests".into());
    };
    let mut defs = Vec::new();
    for test in tests {
        let Some(name) = test.get("name").and_then(Value::as_str) else {
            continue;
        };
        let mut def = TestDef {
            name: name.to_owned(),
            available: test.get("command").is_some_and(|c| !strings(c).is_empty()),
            command: test.get("command").map(strings).unwrap_or_default(),
            ..TestDef::default()
        };
        let properties = test.get("properties").and_then(Value::as_array);
        for property in properties.into_iter().flatten() {
            let Some(key) = property.get("name").and_then(Value::as_str) else {
                continue;
            };
            let Some(value) = property.get("value") else {
                continue;
            };
            match key {
                "DEPENDS" => def.depends = strings(value),
                "FIXTURES_SETUP" => def.fixtures_setup = strings(value),
                "FIXTURES_CLEANUP" => def.fixtures_cleanup = strings(value),
                "FIXTURES_REQUIRED" => def.fixtures_required = strings(value),
                "RESOURCE_LOCK" => def.resource_locks = strings(value),
                "RUN_SERIAL" => def.run_serial = truthy(value),
                "DISABLED" => def.disabled = truthy(value),
                "PROCESSORS" => def.processors = number(value).unwrap_or(0.0),
                "TIMEOUT" => def.timeout = number(value),
                "LABELS" => def.labels = strings(value),
                "ENVIRONMENT" => def.environment = strings(value),
                _ => {}
            }
        }
        defs.push(def);
    }
    Ok(defs)
}

/// The tests a list of names selects (`--tests-from`, mitcad#2579), and
/// the names the listing does not have.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Named {
    pub tests: Vec<TestDef>,
    pub missing: Vec<String>,
}

/// The names of a test list: one exact test name a line; empty lines are
/// left out and a line's ends trimmed (a list written on Windows).
pub fn read_names(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The tests of the listing that the list names, in the listing's order,
/// with the tests that set up or clean up the fixtures they require (as
/// ctest adds them to a `-R` selection; a setup's own fixtures too). A
/// list that names no test, or none of the listing's, is refused: a run
/// that was to run tests never passes by running none.
pub fn select_named(defs: Vec<TestDef>, names: &[String]) -> Result<Named, String> {
    use std::collections::HashSet;
    if names.is_empty() {
        return Err("the test list names no tests".into());
    }
    let wanted: HashSet<&str> = names.iter().map(String::as_str).collect();
    let mut keep: Vec<bool> = defs
        .iter()
        .map(|def| wanted.contains(def.name.as_str()))
        .collect();
    let named = keep.iter().filter(|&&k| k).count();
    if named == 0 {
        return Err(format!(
            "none of the {} tests of the test list is in the build tree's selection",
            wanted.len()
        ));
    }
    add_fixture_tests(&defs, &mut keep);
    let listed: HashSet<&str> = defs.iter().map(|def| def.name.as_str()).collect();
    let mut missing: Vec<String> = Vec::new();
    for name in names {
        if !listed.contains(name.as_str()) && !missing.contains(name) {
            missing.push(name.clone());
        }
    }
    let tests = defs
        .into_iter()
        .zip(keep)
        .filter_map(|(def, k)| k.then_some(def))
        .collect();
    Ok(Named { tests, missing })
}

/// The tests of the listing without those the list names
/// (`--exclude-from-file`), as ctest's option of this name leaves them out:
/// a setup or cleanup test of a fixture that a kept test requires stays;
/// names the listing does not have say nothing.
pub fn leave_out(defs: Vec<TestDef>, names: &[String]) -> Vec<TestDef> {
    use std::collections::HashSet;
    let out: HashSet<&str> = names.iter().map(String::as_str).collect();
    let mut keep: Vec<bool> = defs
        .iter()
        .map(|def| !out.contains(def.name.as_str()))
        .collect();
    add_fixture_tests(&defs, &mut keep);
    defs.into_iter()
        .zip(keep)
        .filter_map(|(def, k)| k.then_some(def))
        .collect()
}

/// Marks the tests that set up or clean up a fixture a kept test requires,
/// until no more join (a setup's own fixtures too), as ctest adds them to a
/// `-R` selection.
fn add_fixture_tests(defs: &[TestDef], keep: &mut [bool]) {
    use std::collections::HashSet;
    loop {
        let required: HashSet<&str> = defs
            .iter()
            .zip(keep.iter())
            .filter(|pair| *pair.1)
            .flat_map(|(def, _)| def.fixtures_required.iter().map(String::as_str))
            .collect();
        let mut added = false;
        for (def, k) in defs.iter().zip(keep.iter_mut()) {
            if *k {
                continue;
            }
            let serves = def
                .fixtures_setup
                .iter()
                .chain(&def.fixtures_cleanup)
                .any(|f| required.contains(f.as_str()));
            if serves {
                *k = true;
                added = true;
            }
        }
        if !added {
            break;
        }
    }
}

/// The test name as a regular expression that matches only it.
pub fn exact_regex(name: &str) -> String {
    let mut out = String::from("^");
    for c in name.chars() {
        if "\\.^$|()[]{}*+?".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('$');
    out
}

/// ctest's arguments that run one test of the build tree alone: no
/// fixtures added (the runner orders the setup and cleanup tests itself),
/// every line the test writes in the log.
///
/// `-V`, not `--output-on-failure` (mitcad#2614): ctest prints a failed
/// test's output under `--output-on-failure` only after the test, from
/// what it kept of it, and it keeps 300 KiB of a failed test's output
/// (`CTEST_CUSTOM_MAXIMUM_FAILED_TEST_OUTPUT_SIZE`), so a long output lost
/// lines there. Under `-V` it prints each line of stdout and stderr (one
/// pipe, in the order the test wrote them) as it comes, `<index>: <line>`,
/// with nothing left out, passed or failed.
pub fn run_args(build: &str, config: Option<&str>, name: &str) -> Vec<String> {
    let mut args = vec![
        "--test-dir".to_owned(),
        build.to_owned(),
        "-R".to_owned(),
        exact_regex(name),
        "-FA".to_owned(),
        ".*".to_owned(),
        "-V".to_owned(),
        "--no-tests=error".to_owned(),
    ];
    if let Some(config) = config {
        args.push("-C".to_owned());
        args.push(config.to_owned());
    }
    args
}

/// The folder of a test's own temporary folder that ctest takes as its
/// test folder (`own_test_dir`, mitcad#5011).
pub const OWN_TEST_DIR: &str = ".ctest";

/// The ctest configuration files of a build tree (ctest reads the first
/// that is there); their `BuildDirectory:` line sets ctest's binary folder,
/// where it writes `Testing/`, over the test folder it was given.
const CONFIGURATIONS: [&str; 2] = ["CTestConfiguration.ini", "DartConfiguration.tcl"];

/// A build tree's custom ctest settings (ctest reads the first that is
/// there, from its binary folder).
const CUSTOMS: [&str; 2] = ["CTestCustom.cmake", "CTestCustom.ctest"];

/// Whether `program` is a ctest (`ctest`, `ctest.exe`, a path to one).
pub fn is_ctest(program: &str) -> bool {
    Path::new(program)
        .file_stem()
        .is_some_and(|stem| stem.eq_ignore_ascii_case("ctest"))
}

/// One ctest run of a test with its `Testing/` folder outside the shared
/// build tree (mitcad#5011, README.md "ctest's own files").
///
/// ctest writes `Testing/Temporary` in its binary folder on every run:
/// `LastTest.log`, `CTestCheckpoint.txt` (appended, then removed) and
/// `CTestCostData.txt` (written as `.tmp` and renamed over the old one).
/// With one ctest per test, every test replaced those files in the build
/// tree; on the nodes the build tree is on NFS, each replaced file a new
/// inode with a new open state at the server, and a CLOSE that failed left
/// that state behind for good (about 168 000 held states on 15.12.2026).
///
/// When `program` is a ctest and `args` name `--test-dir BUILD` (relative
/// to `cwd`), this makes `dir/.ctest` (`dir`: the test's own temporary
/// folder, on the node's local disk) a test folder that holds only:
/// - `CTestTestfile.cmake`: `subdirs(BUILD)`, so ctest reads the build
///   tree's tests from there: each test's folder (its working folder) and
///   order are those of the build tree;
/// - the build tree's `DartConfiguration.tcl` (or `CTestConfiguration.ini`)
///   with its `BuildDirectory:` pointing here, as ctest would otherwise
///   take the build tree as its binary folder again; its other lines (the
///   default `TimeOut:` of tests without a TIMEOUT) as they are;
/// - a `CTestCustom.cmake` that includes the build tree's, if it has one.
///
/// With `limit`, a test and its time limit in seconds that the caller keeps
/// itself, that test's TIMEOUT there is raised above what the caller allows
/// (`limit::of_ctest`, W-144); the build tree's own stays.
///
/// It answers the arguments with `--test-dir` pointing there (None for
/// other commands); ctest's `Testing/` is then made there and goes with the
/// test's temporary folder. Nothing reads those files: the runner takes
/// each test's result from its own log and its own profiles, and a run of
/// one test needs no cost data or checkpoint.
pub fn own_test_dir(
    program: &str,
    args: &[String],
    cwd: &Path,
    dir: &Path,
    limit: Option<(&str, f64)>,
) -> io::Result<Option<Vec<String>>> {
    if !is_ctest(program) {
        return Ok(None);
    }
    let Some(at) = args.iter().position(|a| a == "--test-dir") else {
        return Ok(None);
    };
    let Some(given) = args.get(at + 1) else {
        return Ok(None);
    };
    let build = lexical(&cwd.join(given));
    let here = dir.join(OWN_TEST_DIR);
    fs::create_dir_all(&here)?;
    let here_text = here.to_string_lossy().into_owned();
    let mut tests = format!(
        "# The build tree's tests, read from there (mitcad-testrun, mitcad#5011).\nsubdirs({})\n",
        bracket(&build.to_string_lossy())
    );
    if let Some((name, seconds)) = limit {
        tests.push_str(&format!(
            "# The runner keeps its time limit (W-144).\nset_tests_properties({} PROPERTIES TIMEOUT {:.0})\n",
            bracket(name),
            limit::of_ctest(seconds).ceil()
        ));
    }
    fs::write(here.join("CTestTestfile.cmake"), tests)?;
    for name in CONFIGURATIONS {
        match fs::read_to_string(build.join(name)) {
            Ok(text) => {
                fs::write(here.join(name), configuration_here(&text, &here_text))?;
                break;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    if let Some(custom) = CUSTOMS
        .iter()
        .map(|name| build.join(name))
        .find(|path| path.is_file())
    {
        fs::write(
            here.join(CUSTOMS[0]),
            format!("include({})\n", bracket(&custom.to_string_lossy())),
        )?;
    }
    let mut changed = args.to_vec();
    changed[at + 1] = here_text;
    Ok(Some(changed))
}

/// A ctest configuration file's text with its `BuildDirectory:` line
/// naming `here`; every other line as it was.
pub fn configuration_here(text: &str, here: &str) -> String {
    let mut out = String::with_capacity(text.len() + here.len());
    for line in text.lines() {
        if line.trim_start().starts_with("BuildDirectory:") {
            out.push_str("BuildDirectory: ");
            out.push_str(here);
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

/// `text` as a CMake bracket argument (`[=[…]=]`, with as many `=` as it
/// takes that the text does not hold the closing bracket).
pub fn bracket(text: &str) -> String {
    let mut equals = String::from("=");
    while text.contains(&format!("]{equals}]")) {
        equals.push('=');
    }
    format!("[{equals}[{text}]{equals}]")
}

/// A path without its `.` parts and with each `..` taking the part before
/// it, as ctest's own test folder is.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(part);
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// The result ctest printed for a test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Passed,
    Skipped,
    Failed,
    Timeout,
    NotRun,
}

/// A test's log as text, read lossily (mitcad#6023): a test's own output
/// may be in another encoding (on Windows the console code page, such as
/// `…` or `ß` as single bytes), and a log that is not UTF-8 must still
/// show its result line and failure lines. Empty when it cannot be read.
pub fn read_log(path: &Path) -> String {
    match fs::read(path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(_) => String::new(),
    }
}

/// Whether ctest's output (`run_args`, `-V`) says that it has started the test:
/// its `    Start 12: name` line, which it writes once it has read the build
/// tree.
pub fn has_started(log: &Path) -> bool {
    let mut head = Vec::new();
    let read = fs::File::open(log).and_then(|file| file.take(1 << 16).read_to_end(&mut head));
    read.is_ok()
        && String::from_utf8_lossy(&head)
            .lines()
            .any(|line| line.trim_start().starts_with("Start "))
}

/// The result line of the test in ctest's output, e.g.
/// `1/1 Test #12: core.model ......   Passed    3.21 sec` or
/// `...***Timeout 1500.04 sec`; None when there is none.
pub fn parse_status(output: &str, name: &str) -> Option<Status> {
    let marker = format!(": {name} ");
    for line in output.lines() {
        // A line of the test's own output (`-V`), which may quote another
        // ctest's result lines.
        if test_line(line).is_some() {
            continue;
        }
        if !line.contains("Test #") || !line.contains(&marker) {
            continue;
        }
        let rest = &line[line.find(&marker)? + marker.len()..];
        let verdict = rest.trim_start_matches([' ', '.']);
        let status = if verdict.starts_with("Passed") {
            Status::Passed
        } else if verdict.contains("Skipped") {
            Status::Skipped
        } else if verdict.contains("Timeout") {
            Status::Timeout
        } else if verdict.contains("Not Run") {
            Status::NotRun
        } else {
            // ***Failed, ***Exception: ..., and anything else.
            Status::Failed
        };
        return Some(status);
    }
    None
}

/// The log says the disk was full.
pub fn says_disk_full(output: &str) -> bool {
    const SIGNS: [&str; 3] = [
        "No space left on device",
        "There is not enough space on the disk",
        "ERROR_DISK_FULL",
    ];
    SIGNS.iter().any(|sign| output.contains(sign))
}

/// A line of the test's own output under `-V` (`<index>: <line>`): the
/// line without its prefix; None for ctest's own lines.
pub fn test_line(line: &str) -> Option<&str> {
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 {
        return None;
    }
    let rest = &line[digits..];
    if rest == ":" {
        return Some("");
    }
    rest.strip_prefix(": ")
}

/// The most failure lines `failure_lines` quotes of one test.
pub const QUOTED_FAILURE_LINES: usize = 10;

/// The longest a quoted failure line is, in characters.
const QUOTE_CHARS: usize = 300;

/// The lines of a failed test's log that name its failures, in the log's
/// order (mitcad#2614): a check that failed (`check failed`, `FAIL`), a
/// translation left out (`has no translation`, `untranslated`), a value
/// that differs (`expected` with `got`), a Rust panic (`panicked at`), a
/// speed check over its limit (`over its limit of`, mitcad#2683). At
/// most `max`, each cut to 300 characters; when there are more, a last
/// line counts the rest. Under `-V` only the test's own lines count (not
/// ctest's header of the command and its environment, nor its summary).
/// Each line once (a test that repeats its failure in a summary); when
/// there are more than `max`, the lines that name the failing unit
/// (`names_unit`) are kept first (mitcad#4881: a test of many units, such
/// as app.unit or a crate's tests, keeps its failing unit whatever else it
/// printed), the rest in the log's order. After them, whatever their
/// number, the pictures of the screen at the failure that the test names
/// (`failure_picture`, mitcad#5743), each once. In the log of a failed
/// build of the crates' tests (`failed_crate_build`) the lines are the
/// compilers', the linker's and cargo's errors instead (`build_error`,
/// mitcad#6579), and past `max` the first error with its place and the
/// first crate that could not be compiled are kept before all others
/// (mitcad#6882: a linker's many unresolved symbols left no room for them).
pub fn failure_lines(output: &str, max: usize) -> Vec<String> {
    const HEADER: [&str; 4] = [
        "Test command:",
        "Working Directory:",
        "Environment variables:",
        "Test timeout computed to be:",
    ];
    const CTEST: [&str; 5] = [
        "Test #",
        "The following tests FAILED",
        "Errors while running CTest",
        "tests failed out of",
        "Start ",
    ];
    let verbose = output.lines().any(|line| test_line(line).is_some());
    let build = failed_crate_build(output);
    // The error whose place rustc prints on the next line.
    let mut placeless: Option<String> = None;
    let mut found: Vec<String> = Vec::new();
    let mut pictures: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut environment = false;
    for line in output.lines() {
        let text = if verbose {
            let Some(text) = test_line(line) else {
                continue;
            };
            // ctest's header before the output: the variables' lines
            // follow "Environment variables:", each indented.
            if HEADER.iter().any(|h| text.starts_with(h)) {
                environment = text.starts_with("Environment variables:");
                continue;
            }
            if environment && text.starts_with(' ') && text.contains('=') {
                continue;
            }
            environment = false;
            text
        } else {
            if CTEST.iter().any(|c| line.contains(c)) {
                continue;
            }
            line
        };
        // rustc prints a carriage return of the linker's output as `␍`.
        let text = text.trim_end_matches(['\r', '␍']).trim();
        if let Some(path) = failure_picture(text) {
            let line = format!("the screen at the failure: {path}");
            if !pictures.contains(&line) {
                pictures.push(line);
            }
            continue;
        }
        let mut quote = |text: &str| {
            let cut: String = text.chars().take(QUOTE_CHARS).collect();
            let cut = cut.replace('\t', " ");
            if seen.insert(cut.clone()) {
                found.push(cut);
            }
        };
        if !build {
            if names_failure(text) {
                quote(text);
            }
            continue;
        }
        if let Some(error) = placeless.take() {
            if let Some(place) = text.strip_prefix("--> ") {
                quote(&format!("{place}: {error}"));
                continue;
            }
            quote(&error);
        }
        if let Some(error) = build_error(text) {
            if starts_as_error(&error) {
                placeless = Some(error);
            } else {
                quote(&error);
            }
        }
    }
    // An error on the log's last line.
    if let Some(error) = placeless {
        found.push(error.chars().take(QUOTE_CHARS).collect());
    }
    let more = found.len().saturating_sub(max);
    let mut keep = vec![false; found.len()];
    let mut kept = 0usize;
    let mut first: Vec<usize> = Vec::new();
    if build {
        first.extend(found.iter().position(|line| !names_crate(line)));
        first.extend(found.iter().position(|line| names_crate(line)));
    }
    let units = (0..found.len()).filter(|&i| names_unit(&found[i]));
    for i in first.into_iter().chain(units).chain(0..found.len()) {
        if kept < max && !keep[i] {
            keep[i] = true;
            kept += 1;
        }
    }
    let mut quoted: Vec<String> = found
        .into_iter()
        .zip(keep)
        .filter_map(|(line, keep)| keep.then_some(line))
        .collect();
    if more > 0 {
        let lines = if more == 1 { "line" } else { "lines" };
        quoted.push(format!("({more} more such {lines} in the log)"));
    }
    quoted.extend(pictures);
    quoted
}

/// The findings of a test that did not fail (mitcad#7594): its own lines
/// that start with `finding: `, indented or not, in the log's order, at most
/// `max`, each cut as a failure line. A test that measures, whose figures
/// fail nothing, says so what a person must read: its log stays on the
/// machine that ran it, and the run's output has these lines.
pub fn finding_lines(output: &str, max: usize) -> Vec<String> {
    output
        .lines()
        .filter_map(test_line)
        .map(str::trim)
        .filter(|text| text.starts_with("finding: "))
        .take(max)
        .map(|text| {
            let cut: String = text.chars().take(QUOTE_CHARS).collect();
            cut.replace('\t', " ")
        })
        .collect()
}

/// The picture of the screen at a failure that a line of a UI test's output
/// names (mitcad#5743): the UI test libraries' `the screen at the failure:
/// <path>` (tools/ui-macos-lib.sh, tools/ui-windows-lib.ps1) or the app's
/// test driver's `TestDriver: the screen at the failure (…): <path>`, which
/// the libraries print with the end of the app's log.
fn failure_picture(text: &str) -> Option<&str> {
    let (before, rest) = text.split_once("the screen at the failure")?;
    // The library's own line, or the driver's behind the log's indent.
    let path = match rest.strip_prefix(": ") {
        Some(path) if before.is_empty() => path,
        None if before.ends_with("TestDriver: ") && rest.starts_with(" (") => {
            rest.split_once("): ")?.1
        }
        _ => return None,
    };
    path.ends_with(".png").then_some(path)
}

/// How core/cargo-tests.cmake says that cargo's build failed.
const CARGO_FAILED: &str = "cargo build --tests failed (";

/// Whether a log is of a build of the crates' tests that failed: the
/// ctests `core.cargo_build*` (core/cargo-tests.cmake says how cargo
/// ended), or another whose cargo could not compile a crate. No line of it
/// is a test's failure, and a warning in it may quote source text that
/// reads like one. Only a line that starts so: a test that quotes such a
/// line in its own output keeps its failure lines (mitcad#6882).
fn failed_crate_build(output: &str) -> bool {
    output.lines().any(|line| {
        let text = test_line(line).unwrap_or(line).trim_start();
        text.starts_with(CARGO_FAILED) || text.starts_with("error: could not compile `")
    })
}

/// A line that starts as rustc's and cargo's errors do.
fn starts_as_error(text: &str) -> bool {
    text.starts_with("error: ") || text.starts_with("error[")
}

/// A line of cargo's that names the crate it could not build.
fn names_crate(text: &str) -> bool {
    text.starts_with("error: could not compile `")
        || text.starts_with("error: failed to run custom build command for `")
}

/// What a line of a failed crate build's log says of the error, if
/// anything (mitcad#6579): an error of rustc or cargo, the linker's or a C
/// compiler's (`tool_error`, `msvc_error`), a compiler that crashed or ran
/// out of memory or of paging file, and how cargo ended. The forms count
/// where those programs write them, at the start of the line or of rustc's
/// note, not in a sentence or in the source text a warning quotes
/// (mitcad#6882).
fn build_error(text: &str) -> Option<String> {
    const STARTS: [&str; 4] = [
        "LLVM ERROR: ",
        "rustc-LLVM ERROR: ",
        "memory allocation of ",
        CARGO_FAILED,
    ];
    // The compiler's command follows, thousands of characters long, and the
    // exit code only after it.
    if text.starts_with("process didn't exit successfully: ") {
        let code = text.rfind(" (").map_or("", |at| &text[at..]);
        return Some(format!("process didn't exit successfully:{code}"));
    }
    // Only counts the errors before it.
    if text.starts_with("error: aborting due to ") {
        return None;
    }
    // rustc quotes the linker's output in a note.
    let said = text.strip_prefix("= note: ").unwrap_or(text);
    let named = starts_as_error(text)
        || STARTS.iter().any(|start| said.starts_with(start))
        || (said.starts_with("thread '") && said.contains(" panicked at "))
        || tool_error(said)
        || msvc_error(said)
        || no_memory(said);
    named.then(|| text.to_owned())
}

/// An error in the form of the Unix linkers and compilers, `<program or
/// place>: error: …`: `rust-lld: error: …`, `mold: fatal: …`, `collect2:
/// fatal error: …`, `a.c:3:5: error: …`.
fn tool_error(text: &str) -> bool {
    let Some((tool, rest)) = text.split_once(": ") else {
        return false;
    };
    !tool.contains(|c: char| c.is_whitespace() || "\"`|".contains(c))
        && !["warning", "note", "help"].contains(&tool)
        && ["error: ", "fatal: ", "fatal error: "]
            .iter()
            .any(|start| rest.starts_with(start))
}

/// An error in the form of Microsoft's linker and compiler, a place and a
/// numbered error: `LINK : fatal error LNK1120: …`, `a.obj : error
/// LNK2019: …`, `a.c(3): fatal error C1060: …`.
fn msvc_error(text: &str) -> bool {
    [": fatal error ", ": error "].iter().any(|sign| {
        text.split_once(sign).is_some_and(|(place, rest)| {
            let number = rest.strip_prefix("LNK").or_else(|| rest.strip_prefix('C'));
            !place.contains(['"', '`', '|'])
                && number.is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()))
        })
    })
}

/// The system's refusal of memory as Rust's programs end a line with it,
/// whatever the system's language: Windows' paging file too small (1455),
/// Unix's ENOMEM (12). Not in quoted source text.
fn no_memory(text: &str) -> bool {
    (text.ends_with("(os error 1455)") || text.ends_with("(os error 12)"))
        && !text.contains(['"', '|'])
}

/// A line that names a failure (`failure_lines`).
fn names_failure(text: &str) -> bool {
    const SIGNS: [&str; 6] = [
        "check failed",
        "FAIL",
        "has no translation",
        "untranslated",
        "panicked at",
        // A speed check's limit (the time scale's helpers, mitcad#2683).
        "over its limit of",
    ];
    if SIGNS.iter().any(|sign| text.contains(sign)) {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    lower.contains("expected") && lower.contains("got")
}

/// A failure line that names the failing unit (mitcad#4881): a C++ check's
/// place (`file.cpp:N: check failed`), a Rust test's (`name --- FAILED`, a
/// panic's `panicked at`), the app's test driver's step (`TestDriver:
/// FAIL`); in a failed crate build's log the crate and the linker's reason
/// (mitcad#6579).
fn names_unit(text: &str) -> bool {
    const UNITS: [&str; 6] = [
        "check failed",
        "--- FAILED",
        "panicked at",
        "TestDriver: FAIL",
        "error: could not compile `",
        " error LNK",
    ];
    UNITS.iter().any(|unit| text.contains(unit))
}

/// A simple pattern: `*` matches any run of characters, the rest itself.
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == text;
    }
    let first = parts[0];
    let last = parts[parts.len() - 1];
    if !text.starts_with(first) || text.len() < first.len() + last.len() {
        return false;
    }
    if !text[first.len()..].ends_with(last) {
        return false;
    }
    let mut rest = &text[first.len()..text.len() - last.len()];
    for part in &parts[1..parts.len() - 1] {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"{
      "kind": "ctestInfo",
      "version": { "major": 1, "minor": 0 },
      "tests": [
        {
          "name": "core.cargo_build",
          "command": ["cmake", "-P", "cargo-tests.cmake"],
          "properties": [
            { "name": "FIXTURES_SETUP", "value": ["cargo_tests_debug"] },
            { "name": "RUN_SERIAL", "value": true },
            { "name": "TIMEOUT", "value": 3600.0 }
          ]
        },
        {
          "name": "core.model",
          "command": ["cmake", "-P", "cargo-tests.cmake", "--", "run"],
          "properties": [
            { "name": "FIXTURES_REQUIRED", "value": ["cargo_tests_debug"] },
            { "name": "RESOURCE_LOCK", "value": ["cargo_build"] },
            { "name": "LABELS", "value": ["rust", "model"] },
            { "name": "PROCESSORS", "value": 4 }
          ]
        },
        { "name": "other.config", "properties": [] },
        {
          "name": "app.ui-windows",
          "command": ["pwsh"],
          "properties": [
            { "name": "DEPENDS", "value": ["core.model"] },
            { "name": "DISABLED", "value": false }
          ]
        }
      ]
    }"#;

    #[test]
    fn tests_and_properties_are_read() {
        let tests = parse_tests(JSON).unwrap();
        let names: Vec<&str> = tests.iter().map(|t| t.name.as_str()).collect();
        let expected = [
            "core.cargo_build",
            "core.model",
            "other.config",
            "app.ui-windows",
        ];
        assert_eq!(names, expected);
        let build = &tests[0];
        assert!(build.run_serial && build.available);
        assert_eq!(build.fixtures_setup, ["cargo_tests_debug"]);
        assert_eq!(build.timeout, Some(3600.0));
        let model = &tests[1];
        assert_eq!(model.fixtures_required, ["cargo_tests_debug"]);
        assert_eq!(model.resource_locks, ["cargo_build"]);
        // A lock and a fixture make no serial test.
        assert!(!model.run_serial);
        assert_eq!(model.labels, ["rust", "model"]);
        assert_eq!(model.processors, 4.0);
        assert!(!tests[2].available);
        assert_eq!(tests[3].depends, ["core.model"]);
        assert!(!tests[3].disabled);
        assert!(parse_tests("{}").is_err());
    }

    #[test]
    fn a_timed_test_is_serial_only_on_its_own_host() {
        let timed = TestDef {
            run_serial: true,
            labels: vec!["cli".to_owned(), TIMING_LABEL.to_owned()],
            ..TestDef::default()
        };
        assert!(timed.timed() && !timed.serial_across());
        let serial = TestDef {
            run_serial: true,
            ..TestDef::default()
        };
        assert!(!serial.timed() && serial.serial_across());
        // The label alone does not make a test timed.
        let labelled = TestDef {
            labels: vec![TIMING_LABEL.to_owned()],
            ..TestDef::default()
        };
        assert!(!labelled.timed() && !labelled.serial_across());
    }

    #[test]
    fn names_become_exact_expressions() {
        assert_eq!(exact_regex("core.model"), "^core\\.model$");
        assert_eq!(exact_regex("a+b(c)"), "^a\\+b\\(c\\)$");
        let args = run_args("build/dev", None, "x.y");
        assert_eq!(args[..4], ["--test-dir", "build/dev", "-R", "^x\\.y$"]);
        assert!(args.contains(&"-FA".to_owned()));
        // Every line of the test as it comes, never ctest's kept and cut
        // copy of a failed test's output (mitcad#2614).
        assert!(args.contains(&"-V".to_owned()));
        assert!(!args.contains(&"--output-on-failure".to_owned()));
        let configured = run_args("b", Some("Debug"), "t");
        assert_eq!(configured[configured.len() - 2..], ["-C", "Debug"]);
    }

    /// mitcad#5011: a test's ctest run gets a test folder of its own in the
    /// test's temporary folder, which reads the build tree's tests, so that
    /// ctest's `Testing/Temporary` files are written there and not in the
    /// build tree on the shared file system. (Unix: the paths are compared
    /// as text with `/`.)
    #[cfg(unix)]
    #[test]
    fn a_tests_ctest_run_writes_its_files_in_its_own_folder() {
        let root = std::env::temp_dir().join(format!(
            "mitcad-testrun-own-test-dir-{}",
            std::process::id()
        ));
        let work = root.join("work");
        let build = work.join("build/dev");
        let scratch = root.join("scratch");
        fs::create_dir_all(&build).unwrap();
        fs::create_dir_all(&scratch).unwrap();
        let build_text = build.to_string_lossy().into_owned();
        fs::write(
            build.join("DartConfiguration.tcl"),
            format!(
                "# Configuration\nSourceDirectory: /src\nBuildDirectory: {build_text}\n\nTimeOut: 1500\n"
            ),
        )
        .unwrap();
        fs::write(build.join("CTestCustom.cmake"), "set(X 1)\n").unwrap();

        let args = run_args("./build/dev", Some("Debug"), "x.y");
        let changed = own_test_dir("/usr/bin/ctest", &args, &work, &scratch, None)
            .unwrap()
            .expect("a ctest run of a test folder");
        let here = scratch.join(OWN_TEST_DIR);
        let here_text = here.to_string_lossy().into_owned();
        // Only the test folder changes.
        assert_eq!(changed[0], "--test-dir");
        assert_eq!(changed[1], here_text);
        assert_eq!(changed[2..], args[2..]);
        // The build tree's tests, from there.
        let testfile = fs::read_to_string(here.join("CTestTestfile.cmake")).unwrap();
        assert!(
            testfile.contains(&format!("subdirs([=[{build_text}]=])")),
            "{testfile}"
        );
        // The configuration names this folder as ctest's binary folder and
        // keeps the rest (the default time limit).
        let configuration = fs::read_to_string(here.join("DartConfiguration.tcl")).unwrap();
        assert_eq!(
            configuration,
            format!(
                "# Configuration\nSourceDirectory: /src\nBuildDirectory: {here_text}\n\nTimeOut: 1500\n"
            )
        );
        let custom = fs::read_to_string(here.join("CTestCustom.cmake")).unwrap();
        assert_eq!(
            custom,
            format!("include([=[{build_text}/CTestCustom.cmake]=])\n")
        );
        // The build tree is left as it was.
        assert!(!build.join("Testing").exists());
        assert_eq!(
            fs::read_to_string(build.join("DartConfiguration.tcl"))
                .unwrap()
                .lines()
                .nth(2),
            Some(format!("BuildDirectory: {build_text}").as_str())
        );

        // A build tree without configuration files: the test file only.
        let bare = work.join("bare");
        fs::create_dir_all(&bare).unwrap();
        let other = root.join("other");
        fs::create_dir_all(&other).unwrap();
        let changed = own_test_dir("ctest", &run_args("bare", None, "t"), &work, &other, None)
            .unwrap()
            .unwrap();
        assert_eq!(changed[1], other.join(OWN_TEST_DIR).to_string_lossy());
        let mut made: Vec<String> = fs::read_dir(other.join(OWN_TEST_DIR))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        made.sort();
        assert_eq!(made, ["CTestTestfile.cmake"]);

        // Other commands are left alone.
        assert_eq!(
            own_test_dir("sh", &args, &work, &scratch, None).unwrap(),
            None,
            "not a ctest"
        );
        let listing = ["--show-only".to_owned()];
        assert_eq!(
            own_test_dir("ctest", &listing, &work, &scratch, None).unwrap(),
            None
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn ctest_files_are_written_for_cmake() {
        assert!(is_ctest("ctest"));
        assert!(is_ctest("/opt/cmake/bin/ctest"));
        assert!(is_ctest("C:/cmake/bin/ctest.exe"));
        assert!(!is_ctest("mitcad-testrun"));
        assert!(!is_ctest("sh"));
        assert_eq!(bracket("/a/b"), "[=[/a/b]=]");
        assert_eq!(bracket("/a]=]b"), "[==[/a]=]b]==]");
        assert_eq!(
            configuration_here("A: 1\n  BuildDirectory: /old\nB: 2", "/new"),
            "A: 1\nBuildDirectory: /new\nB: 2\n"
        );
        assert_eq!(
            lexical(Path::new("/w/./build/../build/dev")),
            PathBuf::from("/w/build/dev")
        );
    }

    #[test]
    fn result_lines_are_read() {
        let cases = [
            ("Test #1: t.x ...   Passed  3.2 sec", Status::Passed),
            ("Test #2: t.x ...***Failed  1.0 sec", Status::Failed),
            ("Test #3: t.x ...***Timeout 1500.0 sec", Status::Timeout),
            ("Test #4: t.x ...***Skipped 0.1 sec", Status::Skipped),
            ("Test #5: t.x ...***Exception: SegFault", Status::Failed),
            ("Test #6: t.x ...***Not Run 0.0 sec", Status::NotRun),
        ];
        for (line, status) in cases {
            assert_eq!(parse_status(line, "t.x"), Some(status), "{line}");
            // Another test's line.
            assert_eq!(parse_status(line, "t"), None, "{line}");
        }
        assert_eq!(parse_status("No tests were found!!!", "t.x"), None);
        // Under -V a line of the test's own output that quotes another
        // ctest's result is not the result.
        let verbose = "12: 1/1 Test #3: t.x ...   Passed  0.1 sec\n\
                       1/1 Test #12: t.x ...***Failed  2.0 sec\n";
        assert_eq!(parse_status(verbose, "t.x"), Some(Status::Failed));
    }

    #[test]
    fn verbose_lines_are_told_from_ctests_own() {
        assert_eq!(
            test_line("444: model_messages.cpp: x"),
            Some("model_messages.cpp: x")
        );
        assert_eq!(test_line("444: "), Some(""));
        assert_eq!(test_line("444:"), Some(""));
        assert_eq!(test_line("1/1 Test #444: app.unit ...   Passed"), None);
        assert_eq!(test_line("    Start 444: app.unit"), None);
        assert_eq!(test_line("Test project /b"), None);
        assert_eq!(test_line("12x: no"), None);
    }

    #[test]
    fn failure_lines_are_quoted_from_a_verbose_log() {
        // A log as ctest -V writes it (mitcad#2614): its header, the test's
        // lines (a translation left out in the middle of a long output),
        // the result and the summary.
        let mut log = String::from(
            "UpdateCTestConfiguration  from :/b/DartConfiguration.tcl\n\
             Test project /b\n\
             test 444\n    Start 444: app.unit\n\n\
             444: Test command: /b/app/test_app\n\
             444: Working Directory: /b/app\n\
             444: Environment variables: \n\
             444:  MITCAD_FAIL_FAST=1\n\
             444:  QT_QPA_PLATFORM=offscreen\n\
             444: Test timeout computed to be: 1500\n",
        );
        for i in 0..1000 {
            log.push_str(&format!("444: a line of output {i}\n"));
        }
        log.push_str(
            "444: model_messages.cpp: mitcad_fi.qm has no translation of \"a sheet\"\n\
             444: model_messages.cpp: mitcad_fi.qm: 1 of 15527 model message templates untranslated\n\
             444: test_app.cpp:12: check failed: a == b\n\
             444:   expected 3, got 4\n\
             444: 3 check(s) failed\n\
             1/1 Test #444: app.unit .........................***Failed   13.36 sec\n\n\
             0% tests passed, 1 tests failed out of 1\n\n\
             The following tests FAILED:\n\t444 - app.unit (Failed)\n\
             Errors while running CTest\n",
        );
        let lines = failure_lines(&log, QUOTED_FAILURE_LINES);
        assert_eq!(
            lines,
            [
                "model_messages.cpp: mitcad_fi.qm has no translation of \"a sheet\"",
                "model_messages.cpp: mitcad_fi.qm: 1 of 15527 model message templates untranslated",
                "test_app.cpp:12: check failed: a == b",
                "expected 3, got 4",
            ]
        );
        // More than the most: the rest counted.
        let many: String = (0..14).map(|i| format!("7: FAIL: case {i}\r\n")).collect();
        let lines = failure_lines(&many, 10);
        assert_eq!(lines.len(), 11);
        assert_eq!(lines[9], "FAIL: case 9");
        assert_eq!(lines[10], "(4 more such lines in the log)");
        // A long line is cut, a tab becomes a space.
        let long = format!("7: FAIL\t{}\n", "x".repeat(1000));
        let lines = failure_lines(&long, 10);
        assert_eq!(lines[0].chars().count(), 300);
        assert!(lines[0].starts_with("FAIL x"));
        // Nothing that names a failure: no lines.
        assert!(failure_lines("7: all good\n1/1 Test #7: t ...***Failed\n", 10).is_empty());
        // A speed check over its limit (mitcad#2683): the line that names
        // the limit applied, also as a panic's message line.
        let slow = "7: the check took 9.512 s, over its limit of 8 s \
                    (8 s times the time scale 1 of MITCAD_TEST_TIME_SCALE)\n\
                    7: p0007.cpp:55: check failed: within(seconds, 8.0, \"the check\")\n";
        assert_eq!(
            failure_lines(slow, 10),
            [
                "the check took 9.512 s, over its limit of 8 s \
                 (8 s times the time scale 1 of MITCAD_TEST_TIME_SCALE)",
                "p0007.cpp:55: check failed: within(seconds, 8.0, \"the check\")",
            ]
        );
    }

    #[test]
    fn failure_lines_keep_the_failing_unit_and_each_line_once() {
        // mitcad#4881: a test of many units printed more failure lines than
        // are quoted, its failing unit's last; and repeated its failure.
        let mut log: String = (0..12)
            .map(|i| format!("7: note: FAIL-safe mode {i}\n"))
            .collect();
        log.push_str("7: stereo.cpp:120: check failed: a == b\n");
        log.push_str("7: stereo.cpp:120: check failed: a == b\n");
        log.push_str("7: model::tests::drafts --- FAILED\n");
        let lines = failure_lines(&log, 10);
        assert_eq!(lines.len(), 11);
        assert_eq!(lines[0], "note: FAIL-safe mode 0");
        assert_eq!(lines[7], "note: FAIL-safe mode 7");
        assert_eq!(lines[8], "stereo.cpp:120: check failed: a == b");
        assert_eq!(lines[9], "model::tests::drafts --- FAILED");
        assert_eq!(lines[10], "(4 more such lines in the log)");
        // Under the most: every line once, in the log's order.
        let twice = "7: x.cpp:3: check failed: y\n7: FAIL: z\n7: x.cpp:3: check failed: y\n";
        assert_eq!(
            failure_lines(twice, 10),
            ["x.cpp:3: check failed: y", "FAIL: z"]
        );
    }

    #[test]
    fn a_failed_crate_build_names_its_errors() {
        // mitcad#6579: a Windows run said of core.cargo_build only that it
        // failed. rustc's errors with their places, the crate and how cargo
        // ended are quoted; a warning's source text is not.
        let log = "9: Test command: cmake -P cargo-tests.cmake -- build mitcad-a\n\
                   9: cargo jobs: 9 (24000 MiB available, 2560 MiB a job, 16 cores)\n\
                   9:    Compiling mitcad-a v0.1.0\n\
                   9: warning: unused variable: `x`\r\n\
                   9:  --> a\\src\\lib.rs:1:9\r\n\
                   9: 1 | let x = \"FAIL: expected 1, got 2\";\r\n\
                   9: error[E0433]: cannot find `unix` in `os`\r\n\
                   9:  --> a\\src\\tests.rs:3:14\r\n\
                   9: error: cannot find macro `y` in this scope\r\n\
                   9: error: aborting due to 2 previous errors\r\n\
                   9: error: could not compile `mitcad-a` (lib test) due to 2 previous errors\r\n\
                   9: CMake Error at cargo-tests.cmake:572 (message):\n\
                   9:   cargo build --tests failed (101)\n\
                   1/1 Test #9: core.cargo_build ....***Failed   75.90 sec\n";
        assert_eq!(
            failure_lines(log, 10),
            [
                "a\\src\\tests.rs:3:14: error[E0433]: cannot find `unix` in `os`",
                "error: cannot find macro `y` in this scope",
                "error: could not compile `mitcad-a` (lib test) due to 2 previous errors",
                "cargo build --tests failed (101)",
            ]
        );
        // The linker's reason and the crate stay when there are too many.
        let mut many: String = (0..12)
            .map(|i| format!("9: error: case {i}\n9:  --> b.rs:{i}:1\n"))
            .collect();
        many.push_str(
            "9: error: linking with `link.exe` failed: exit code: 1104\n\
             9:   = note: LINK : fatal error LNK1104: cannot open file 'b.exe'\n\
             9: error: could not compile `mitcad-b` (lib test) due to 1 previous error\n",
        );
        let lines = failure_lines(&many, 10);
        assert_eq!(lines.len(), 11);
        assert_eq!(lines[0], "b.rs:0:1: error: case 0");
        assert_eq!(
            lines[8..],
            [
                "= note: LINK : fatal error LNK1104: cannot open file 'b.exe'",
                "error: could not compile `mitcad-b` (lib test) due to 1 previous error",
                "(5 more such lines in the log)",
            ]
        );
        // A compiler that crashed: its exit code, not its long command.
        let crashed = format!(
            "9: memory allocation of 1048576 bytes failed\n\
             9: error: could not compile `mitcad-c` (lib test)\n\
             9: \n\
             9: Caused by:\n\
             9:   process didn't exit successfully: `rustc {}` (exit code: 0xc0000409)\n",
            "--cfg x ".repeat(200)
        );
        assert_eq!(
            failure_lines(&crashed, 10),
            [
                "memory allocation of 1048576 bytes failed",
                "error: could not compile `mitcad-c` (lib test)",
                "process didn't exit successfully: (exit code: 0xc0000409)",
            ]
        );
        // Another test's `error:` line is not quoted, as before.
        assert!(failure_lines("7: error: no such file\n", 10).is_empty());
    }

    #[test]
    fn a_failed_link_keeps_the_first_error_and_the_crate() {
        // mitcad#6882: a link on Windows with more unresolved symbols than
        // are quoted. rustc prints the carriage returns of the linker's
        // lines as `␍`.
        let mut log = String::from(
            "9: error[E0063]: missing field `b` in initializer of `A`\r\n\
             9:   --> a\\src\\lib.rs:7:5\r\n\
             9: error: linking with `link.exe` failed: exit code: 1120\r\n\
             9:   |\r\n\
             9:   = note: b.obj : error LNK2019: unresolved external symbol s0␍\r\n",
        );
        for i in 1..14 {
            log.push_str(&format!(
                "9:           b.obj : error LNK2019: unresolved external symbol s{i}␍\r\n"
            ));
        }
        log.push_str(
            "9:           b.exe : fatal error LNK1120: 14 unresolved externals␍\r\n\
             9: \r\n\
             9: error: could not compile `mitcad-b` (lib test) due to 1 previous error\r\n\
             9:   cargo build --tests failed (101)\r\n",
        );
        let lines = failure_lines(&log, 10);
        assert_eq!(lines.len(), 11);
        assert_eq!(
            lines[..2],
            [
                "a\\src\\lib.rs:7:5: error[E0063]: missing field `b` in initializer of `A`",
                "= note: b.obj : error LNK2019: unresolved external symbol s0",
            ]
        );
        assert_eq!(
            lines[9..],
            [
                "error: could not compile `mitcad-b` (lib test) due to 1 previous error",
                "(9 more such lines in the log)",
            ]
        );
        // The other systems' linkers.
        let unix = "9: error: linking with `cc` failed: exit status: 1\n\
                    9:   |\n\
                    9:   = note: rust-lld: error: undefined symbol: s\n\
                    9:           >>> referenced by b.rs:3\n\
                    9:           collect2: error: ld returned 1 exit status\n\
                    9: error: could not compile `mitcad-b` (lib test) due to 1 previous error\n";
        assert_eq!(
            failure_lines(unix, 10),
            [
                "error: linking with `cc` failed: exit status: 1",
                "= note: rust-lld: error: undefined symbol: s",
                "collect2: error: ld returned 1 exit status",
                "error: could not compile `mitcad-b` (lib test) due to 1 previous error",
            ]
        );
    }

    #[test]
    fn a_crate_build_out_of_memory_says_so() {
        // mitcad#6882: rustc, its LLVM, a crate's C compiler and cargo
        // without memory or paging file.
        let log = "9: error[E0786]: found invalid metadata files for crate `a`\r\n\
                   9:  --> b\\src\\lib.rs:1:5\r\n\
                   9:   |\r\n\
                   9:   = note: failed to mmap file 'C:\\t\\liba.rlib': The paging file is too small \
                   for this operation to complete. (os error 1455)\r\n\
                   9: rustc-LLVM ERROR: out of memory\r\n\
                   9: warning: c@1.0.0: x.c(12): fatal error C1060: compiler is out of heap space\r\n\
                   9: error: could not compile `mitcad-b` (lib)\r\n\
                   9: Caused by:\r\n\
                   9:   could not execute process `rustc --cfg x` (never executed)\r\n\
                   9: Caused by:\r\n\
                   9:   The paging file is too small for this operation to complete. (os error 1455)\r\n";
        assert_eq!(
            failure_lines(log, 10),
            [
                "b\\src\\lib.rs:1:5: error[E0786]: found invalid metadata files for crate `a`",
                "= note: failed to mmap file 'C:\\t\\liba.rlib': The paging file is too small \
                 for this operation to complete. (os error 1455)",
                "rustc-LLVM ERROR: out of memory",
                "warning: c@1.0.0: x.c(12): fatal error C1060: compiler is out of heap space",
                "error: could not compile `mitcad-b` (lib)",
                "The paging file is too small for this operation to complete. (os error 1455)",
            ]
        );
    }

    #[test]
    fn the_word_error_in_a_text_is_no_build_error() {
        // mitcad#6882: a failed build's log with sentences and quoted source
        // text that read like errors.
        let log = "9: 0 errors, 1 warning\n\
                   9: cargo jobs: 9, no error: all well\n\
                   9: warning: unused variable: `error`\n\
                   9:  --> a/src/lib.rs:1:9\n\
                   9: 1 | let error = \"LINK : fatal error LNK1120: 1 unresolved externals\";\n\
                   9: 2 | // memory allocation of 8 bytes failed: error: LLVM ERROR: x\n\
                   9: 3 | panic(\"thread 'a' panicked at b.rs\"); // (os error 1455)\n\
                   9:   = note: the lint reports an error LNK1120 or C1060 as text\n\
                   9:   cargo build --tests failed (101)\n";
        assert_eq!(failure_lines(log, 10), ["cargo build --tests failed (101)"]);
        // A test of another kind: its words are no failure lines.
        let words = "7: 0 errors\n7: the parser gave an error: no such name\n\
                     7: error: a refused command\n7: LINK : fatal error LNK1120: 1\n";
        assert!(failure_lines(words, 10).is_empty());
        // A test that quotes a failed build in its output keeps its own
        // failure lines.
        let quoting = "7: the log says \"error: could not compile `a`\"\n\
                       7:      | cargo build --tests failed (101)\n\
                       7: FAIL: the crate is not named\n";
        assert_eq!(failure_lines(quoting, 10), ["FAIL: the crate is not named"]);
    }

    #[test]
    fn failure_lines_name_the_pictures_of_the_screen() {
        // mitcad#5743: the library's line and the driver's (in the end of
        // the app's log, on macOS indented behind a bar) for one picture
        // name it once, after the failure lines however many there are.
        let mut log: String = (0..12).map(|i| format!("7: FAIL: case {i}\n")).collect();
        log.push_str(
            "7: the screen at the failure: /b/ui-macos-x/screen.fail-31.png\n\
             7:      | TestDriver: the screen at the failure (the app's windows, 1280 x 800, \
             210 kB): /b/ui-macos-x/screen.fail-31.png\n\
             7:      TestDriver: the screen at the failure (the app's windows, 1028 x 700, \
             90 kB): C:\\b\\ui-windows-x\\screen.fail-8.png\r\n",
        );
        let lines = failure_lines(&log, 10);
        assert_eq!(lines.len(), 13);
        assert_eq!(lines[10], "(2 more such lines in the log)");
        assert_eq!(
            lines[11..],
            [
                "the screen at the failure: /b/ui-macos-x/screen.fail-31.png",
                "the screen at the failure: C:\\b\\ui-windows-x\\screen.fail-8.png",
            ]
        );
        // No picture, or a script line that quotes the text: not named.
        let none = "7: note: no picture of the screen at the failure (screencapture gave no picture)\n\
                    7: TestDriver: no picture of the screen at the failure (it could not be written)\n\
                    7: TestDriver: line 3: expect-log 'the screen at the failure: x.png'\n";
        assert!(failure_lines(none, 10).is_empty());
    }

    #[test]
    fn failure_lines_of_a_log_without_verbose_lines() {
        // ctest's --output-on-failure form (an older log): the test's lines
        // unprefixed, ctest's own left out.
        let log = "Test project /b\n    Start 9: x.y\n\
                   1/1 Test #9: x.y ...***Failed  1.0 sec\n\
                   thread 'a' panicked at src/lib.rs:3:5:\n\
                   The following tests FAILED:\n\t  9 - x.y (Failed)\n";
        assert_eq!(
            failure_lines(log, 10),
            ["thread 'a' panicked at src/lib.rs:3:5:"]
        );
    }

    fn def(name: &str) -> TestDef {
        TestDef {
            name: name.to_owned(),
            available: true,
            ..TestDef::default()
        }
    }

    fn names_of(tests: &[TestDef]) -> Vec<&str> {
        tests.iter().map(|t| t.name.as_str()).collect()
    }

    #[test]
    fn test_lists_are_read() {
        let names = read_names("core.model\r\n\n  app.unit  \nx.y\n");
        assert_eq!(names, ["core.model", "app.unit", "x.y"]);
        assert!(read_names("\n \n").is_empty());
    }

    #[test]
    fn a_list_leaves_its_tests_out() {
        let mut setup = def("cli.shaft.1");
        setup.fixtures_setup = vec!["shaft".into()];
        let mut reads = def("cli.shaft.2");
        reads.fixtures_required = vec!["shaft".into()];
        let defs = vec![setup, reads, def("cli.shaft"), def("cli.shaft.20")];
        // Exact names, unknown ones say nothing.
        let left = leave_out(defs.clone(), &read_names("cli.shaft\nno.such\n"));
        assert_eq!(
            names_of(&left),
            ["cli.shaft.1", "cli.shaft.2", "cli.shaft.20"]
        );
        // A setup that a kept test requires stays, as in ctest; with every
        // test that needs it named too, it goes.
        let left = leave_out(defs.clone(), &read_names("cli.shaft.1\n"));
        assert_eq!(names_of(&left), names_of(&defs));
        let left = leave_out(defs, &read_names("cli.shaft.1\ncli.shaft.2\n"));
        assert_eq!(names_of(&left), ["cli.shaft", "cli.shaft.20"]);
        // Far more names than one expression takes.
        let many: Vec<TestDef> = (0..5000).map(|i| def(&format!("t.{i}"))).collect();
        let names: Vec<String> = (1..5000).map(|i| format!("t.{i}")).collect();
        assert_eq!(names_of(&leave_out(many, &names)), ["t.0"]);
    }

    #[test]
    fn a_list_selects_its_tests_and_their_fixtures() {
        let mut build = def("core.cargo_build");
        build.fixtures_setup = vec!["cargo".into()];
        let mut prepare = def("data.prepare");
        prepare.fixtures_setup = vec!["data".into()];
        prepare.fixtures_required = vec!["cargo".into()];
        let mut tidy = def("data.tidy");
        tidy.fixtures_cleanup = vec!["data".into()];
        let mut model = def("core.model");
        model.fixtures_required = vec!["data".into()];
        let defs = vec![
            build,
            def("core.other"),
            prepare,
            model,
            tidy,
            def("app.unit"),
        ];
        let names = read_names("app.unit\ncore.model\nno.such\napp.unit\n");
        let named = select_named(defs.clone(), &names).unwrap();
        // The listing's order; the fixtures' setups (a setup's own too) and
        // cleanup joined, the tests the list does not name left out.
        assert_eq!(
            names_of(&named.tests),
            [
                "core.cargo_build",
                "data.prepare",
                "core.model",
                "data.tidy",
                "app.unit"
            ]
        );
        assert_eq!(named.missing, ["no.such"]);
        // A test without fixtures alone.
        let named = select_named(defs.clone(), &["core.other".to_owned()]).unwrap();
        assert_eq!(names_of(&named.tests), ["core.other"]);
        assert!(named.missing.is_empty());
    }

    #[test]
    fn extra_slow_tests_run_only_on_request() {
        // mitcad#5264: the label leaves a test out of every run unless
        // asked for; --only-extra-slow keeps their fixtures' tests.
        let mut slow = def("cli.export_large");
        slow.labels = vec!["cli".into(), EXTRA_SLOW_LABEL.into()];
        slow.fixtures_required = vec!["data".into()];
        let mut prepare = def("data.prepare");
        prepare.fixtures_setup = vec!["data".into()];
        let mut timed = def("cli.timed");
        timed.labels = vec![TIMING_LABEL.into()];
        let defs = vec![def("core.model"), prepare, slow, timed];
        assert!(defs[2].extra_slow() && !defs[3].extra_slow());

        let (kept, left_out) = split_extra_slow(defs.clone(), ExtraSlow::Leave);
        assert_eq!(names_of(&kept), ["core.model", "data.prepare", "cli.timed"]);
        assert_eq!(left_out, ["cli.export_large"]);
        let note = extra_slow_note(&left_out).unwrap();
        assert!(
            note.starts_with("left out: extra-slow cli.export_large ("),
            "{note}"
        );

        let (kept, left_out) = split_extra_slow(defs.clone(), ExtraSlow::Add);
        assert_eq!(kept.len(), 4);
        assert!(left_out.is_empty() && extra_slow_note(&left_out).is_none());

        let (kept, left_out) = split_extra_slow(defs.clone(), ExtraSlow::Only);
        assert_eq!(names_of(&kept), ["data.prepare", "cli.export_large"]);
        assert!(left_out.is_empty());
        // A selection without one: nothing to run, nothing left out.
        let (kept, _) = split_extra_slow(vec![def("a.b")], ExtraSlow::Only);
        assert!(kept.is_empty());

        // Many left out: ten named, the rest counted.
        let many: Vec<String> = (0..12).map(|i| format!("t.{i}")).collect();
        assert!(extra_slow_note(&many).unwrap().contains("t.9 and 2 more"));
    }

    #[test]
    fn the_node_only_label_marks_a_test() {
        // mitcad#5268: one label, beside others (extra-slow among them).
        let mut both = def("cli.relationships");
        both.labels = vec![
            "cli".into(),
            EXTRA_SLOW_LABEL.into(),
            NODE_ONLY_LABEL.into(),
        ];
        assert!(both.node_only() && both.extra_slow());
        let mut other = def("cli.other");
        other.labels = vec!["cli".into(), "node".into(), "only".into()];
        assert!(!other.node_only() && !def("a.b").node_only());
    }

    #[test]
    fn the_here_only_label_keeps_a_test_on_the_machine_of_the_run() {
        // mitcad#5694: as a fixture's setup or cleanup is kept.
        let mut gpu = def("core.fea_gpu");
        assert!(!gpu.here_only() && !gpu.keeps_here());
        gpu.labels = vec!["rust".into(), HERE_ONLY_LABEL.into()];
        assert!(gpu.here_only() && gpu.keeps_here());
        let mut build = def("core.cargo_build");
        build.fixtures_setup = vec!["cargo_tests".into()];
        assert!(!build.here_only() && build.keeps_here());
        // mitcad#7329: but not a setup labelled node-only.
        build.labels = vec![NODE_ONLY_LABEL.into()];
        assert!(!build.keeps_here());
        // A test that only needs a fixture may go to a node.
        let mut needs = def("core.fea");
        needs.fixtures_required = vec!["cargo_tests".into()];
        assert!(!needs.keeps_here());
    }

    #[test]
    fn an_empty_or_unmatched_list_is_refused() {
        let defs = vec![def("a.b"), def("c.d")];
        assert!(select_named(defs.clone(), &[]).is_err());
        assert!(select_named(defs.clone(), &read_names("\n\n")).is_err());
        assert!(select_named(defs, &read_names("x.y\nz\n")).is_err());
        // An empty listing (ctest selected nothing) too.
        assert!(select_named(Vec::new(), &read_names("a.b\n")).is_err());
    }

    #[test]
    fn a_long_list_selects_every_test() {
        // A scoped check's plan of 1500 tests (mitcad#2579: one joined
        // `-R` expression of about 1400 names was too big for ctest).
        let defs: Vec<TestDef> = (0..1600)
            .map(|i| def(&format!("group{}.test_{i}", i % 7)))
            .collect();
        let text: String = (0..1500)
            .map(|i| format!("group{}.test_{i}\n", i % 7))
            .collect();
        let named = select_named(defs, &read_names(&text)).unwrap();
        assert_eq!(named.tests.len(), 1500);
        assert!(named.missing.is_empty());
        assert_eq!(named.tests[1499].name, "group1.test_1499");
    }

    #[test]
    fn full_disks_are_seen() {
        assert!(says_disk_full("write: No space left on device"));
        assert!(!says_disk_full("all good"));
    }

    #[test]
    fn globs_match() {
        assert!(glob_match("app.ui-*", "app.ui-windows-timber"));
        assert!(glob_match("*corpus*", "f3d.corpus_occt"));
        assert!(glob_match("core.model", "core.model"));
        assert!(!glob_match("core.model", "core.model.api"));
        assert!(glob_match("a*b*c", "aXbYc"));
        assert!(!glob_match("a*b*c", "aXc"));
        assert!(!glob_match("ab*ba", "aba"));
    }
}
