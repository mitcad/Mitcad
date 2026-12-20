// SPDX-License-Identifier: MIT
//! The UI tests' slow steps (mitcad#5740): every step of a UI test that
//! took over 1 s, gathered from the tests' logs into one table for the
//! check's logs and the check history.
//!
//! A UI test that sources `tools/ui-test-lib.sh` prints them at its end, a
//! line each (`ui_slow_report`):
//!
//! ```text
//! slow step <place> (<seconds> s, <source>): <step>
//! ```
//!
//! where the source is `TestDriver` (a script's step; the place is
//! `<script>:<line>`, or `<script>:start` for the application's start),
//! `ui-test-lib` (the harness's own time outside the driver: the
//! application's start, exit or stop; the place is `<test script>:<line>`)
//! or `mitcad-cli` (a command of the command-line tool; the place is the
//! command). A log without such lines (a test that drives the application
//! without the library: a Windows or macOS wrapper that passes the
//! application's log through) is read for the driver's own lines instead,
//! `TestDriver: slow step <place> (<seconds> s): <step>`; never both, so a
//! failed test that printed the application's log does not count a step
//! twice.
//!
//! `--record-ui FILE` (`concurrency::command`) reads the last log of each UI
//! test of the check (`<FILE's folder>/<name>.log`) and writes
//! `ui-slow-steps.tsv` beside FILE; a run of the runner writes
//! `slow-steps.tsv` beside its `results.tsv` from its UI entries' logs.
//! Both have the same columns, slowest first:
//! `name<TAB>source<TAB>place<TAB>seconds<TAB>step`.

use std::cmp::Ordering;
use std::fs;
use std::path::Path;

/// The table's file beside check-all's `ui-runs.tsv`.
pub const UI_TABLE: &str = "ui-slow-steps.tsv";
/// The table's file beside a run's `results.tsv`.
pub const RUN_TABLE: &str = "slow-steps.tsv";
/// The table's header line.
pub const HEADER: &str = "name\tsource\tplace\tseconds\tstep";

/// One step over 1 s.
#[derive(Clone, Debug, PartialEq)]
pub struct SlowStep {
    pub source: String,
    pub place: String,
    pub seconds: f64,
    pub step: String,
}

/// `<seconds>` of a line, a finite number of at least 0.
fn seconds(text: &str) -> Option<f64> {
    text.parse::<f64>()
        .ok()
        .filter(|s| s.is_finite() && *s >= 0.0)
}

/// The harness's line: `slow step <place> (<seconds> s, <source>): <step>`.
fn harness_line(line: &str) -> Option<SlowStep> {
    let rest = line.strip_prefix("slow step ")?;
    let (place, rest) = rest.split_once(" (")?;
    let (inside, step) = rest.split_once("): ")?;
    let (time, source) = inside.split_once(" s, ")?;
    if place.is_empty() || place.contains(' ') || source.is_empty() {
        return None;
    }
    Some(SlowStep {
        source: source.to_owned(),
        place: place.to_owned(),
        seconds: seconds(time)?,
        step: step.to_owned(),
    })
}

/// The driver's line: `TestDriver: slow step <place> (<seconds> s): <step>`.
fn driver_line(line: &str) -> Option<SlowStep> {
    let rest = line.strip_prefix("TestDriver: slow step ")?;
    let (place, rest) = rest.split_once(" (")?;
    let (time, step) = rest.split_once(" s): ")?;
    if place.is_empty() || place.contains(' ') {
        return None;
    }
    Some(SlowStep {
        source: "TestDriver".to_owned(),
        place: place.to_owned(),
        seconds: seconds(time)?,
        step: step.to_owned(),
    })
}

/// The slow steps of a test's log, in their order: the harness's lines, or
/// the driver's when the log has none of the harness's.
pub fn parse_log(text: &str) -> Vec<SlowStep> {
    let lines = || text.lines().map(|l| l.trim_end_matches('\r'));
    let harness: Vec<SlowStep> = lines().filter_map(harness_line).collect();
    if !harness.is_empty() {
        return harness;
    }
    lines().filter_map(driver_line).collect()
}

/// A field of the table: no tab or line break inside.
fn field(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}

/// The table of the tests' slow steps, slowest first (of equal seconds in
/// the given order), with its header line.
pub fn table(rows: &[(String, SlowStep)]) -> String {
    let mut sorted: Vec<&(String, SlowStep)> = rows.iter().collect();
    sorted.sort_by(|a, b| {
        b.1.seconds
            .partial_cmp(&a.1.seconds)
            .unwrap_or(Ordering::Equal)
    });
    let mut out = String::from(HEADER);
    out.push('\n');
    for (name, step) in sorted {
        out.push_str(&format!(
            "{}\t{}\t{}\t{:.1}\t{}\n",
            field(name),
            field(&step.source),
            field(&step.place),
            step.seconds,
            field(&step.step)
        ));
    }
    out
}

/// The slow steps of the named tests' logs (`<dir>/<name>.log`, each name
/// once, in the given order; a missing log has none).
pub fn from_logs<'a>(
    dir: &Path,
    names: impl IntoIterator<Item = &'a str>,
) -> Vec<(String, SlowStep)> {
    let mut seen = std::collections::BTreeSet::new();
    let mut rows = Vec::new();
    for name in names {
        if name.is_empty() || name.contains(['/', '\\']) || !seen.insert(name.to_owned()) {
            continue;
        }
        let Ok(bytes) = fs::read(dir.join(format!("{name}.log"))) else {
            continue;
        };
        for step in parse_log(&String::from_utf8_lossy(&bytes)) {
            rows.push((name.to_owned(), step));
        }
    }
    rows
}

/// One line for the output: how many slow steps in how many tests, and
/// where the table is.
pub fn summary(rows: &[(String, SlowStep)], table: &Path) -> String {
    let tests: std::collections::BTreeSet<&str> = rows.iter().map(|(n, _)| n.as_str()).collect();
    format!(
        "UI steps over 1 s: {} in {} tests ({})",
        rows.len(),
        tests.len(),
        table.display()
    )
}

/// Writes the table of the named tests' logs into `file`; the summary line.
pub fn write_table<'a>(
    dir: &Path,
    names: impl IntoIterator<Item = &'a str>,
    file: &Path,
) -> Result<String, String> {
    let rows = from_logs(dir, names);
    fs::write(file, table(&rows)).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
    Ok(summary(&rows, file))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(source: &str, place: &str, seconds: f64, text: &str) -> SlowStep {
        SlowStep {
            source: source.to_owned(),
            place: place.to_owned(),
            seconds,
            step: text.to_owned(),
        }
    }

    #[test]
    fn reads_the_harness_lines() {
        let log = "PASS: something\n\
                   slow step joint-holder.mitcad-ui:24 (70.2 s, TestDriver): click-pick face (Tube)\n\
                   slow step ui-joint-holder-test.sh:147 (2.0 s, ui-test-lib): the application's exit\n\
                   slow step run (3.5 s, mitcad-cli): run joint-holder.json --save joint-holder.mitcad\r\n\
                   slow step bad (x s, TestDriver): not a time\n";
        assert_eq!(
            parse_log(log),
            vec![
                step(
                    "TestDriver",
                    "joint-holder.mitcad-ui:24",
                    70.2,
                    "click-pick face (Tube)"
                ),
                step(
                    "ui-test-lib",
                    "ui-joint-holder-test.sh:147",
                    2.0,
                    "the application's exit"
                ),
                step(
                    "mitcad-cli",
                    "run",
                    3.5,
                    "run joint-holder.json --save joint-holder.mitcad"
                ),
            ]
        );
    }

    #[test]
    fn a_limit_reached_stays_in_the_step() {
        let log = "slow step a.mitcad-ui:7 (30.1 s, TestDriver): wait-log \"Done (x)\" 30 (reached its limit of 30 s)\n";
        assert_eq!(
            parse_log(log),
            vec![step(
                "TestDriver",
                "a.mitcad-ui:7",
                30.1,
                "wait-log \"Done (x)\" 30 (reached its limit of 30 s)"
            )]
        );
    }

    #[test]
    fn the_driver_lines_only_without_the_harness_lines() {
        // A wrapper that passes the application's log through.
        let driver = "TestDriver: line 3: key Return\n\
                      TestDriver: slow step a.mitcad-ui:3 (1.4 s): key Return\n\
                      TestDriver: done (5 steps)\n";
        assert_eq!(
            parse_log(driver),
            vec![step("TestDriver", "a.mitcad-ui:3", 1.4, "key Return")]
        );
        // A failed test that printed the application's log, then its
        // harness lines: each step once.
        let both = format!("{driver}slow step a.mitcad-ui:3 (1.4 s, TestDriver): key Return\n");
        assert_eq!(parse_log(&both).len(), 1);
    }

    #[test]
    fn the_table_is_slowest_first() {
        let rows = vec![
            (
                "ui-a".to_owned(),
                step("TestDriver", "a.mitcad-ui:3", 1.4, "key\tReturn"),
            ),
            (
                "ui-b".to_owned(),
                step("mitcad-cli", "run", 12.0, "run b.json"),
            ),
            (
                "ui-a".to_owned(),
                step(
                    "ui-test-lib",
                    "ui-a-test.sh:9",
                    2.26,
                    "the application's start",
                ),
            ),
        ];
        assert_eq!(
            table(&rows),
            "name\tsource\tplace\tseconds\tstep\n\
             ui-b\tmitcad-cli\trun\t12.0\trun b.json\n\
             ui-a\tui-test-lib\tui-a-test.sh:9\t2.3\tthe application's start\n\
             ui-a\tTestDriver\ta.mitcad-ui:3\t1.4\tkey Return\n"
        );
        assert_eq!(table(&[]), "name\tsource\tplace\tseconds\tstep\n");
    }

    #[test]
    fn the_logs_of_the_named_tests() {
        let dir = std::env::temp_dir().join(format!("mitcad-testrun-slow-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("ui-a.log"),
            "slow step a.mitcad-ui:3 (1.4 s, TestDriver): key Return\n",
        )
        .unwrap();
        fs::write(dir.join("ui-b.log"), "PASS: b\n").unwrap();
        let file = dir.join(UI_TABLE);
        // ui-a twice (a rerun), ui-c without a log.
        let line = write_table(&dir, ["ui-a", "ui-b", "ui-a", "ui-c"], &file).unwrap();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            "name\tsource\tplace\tseconds\tstep\nui-a\tTestDriver\ta.mitcad-ui:3\t1.4\tkey Return\n"
        );
        assert!(
            line.starts_with("UI steps over 1 s: 1 in 1 tests ("),
            "{line}"
        );
    }
}
