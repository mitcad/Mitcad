// SPDX-License-Identifier: MIT
//! The machine's test profiles: the last runs of each test (wall time, CPU
//! time, peak memory, the result), its failure score and whether it is
//! timing-sensitive, kept in one JSON file between runs; and the prediction
//! the scheduler takes from them.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::concurrency;
use crate::corpus::{self, FileRun};
use crate::options;

/// The runs kept per test.
pub const KEPT_RUNS: usize = 5;
/// This many short runs in a row are a test's new length (`keep`).
pub const SHORT_RUNS: usize = 10;
/// A run is short beside one that took more than this many times its wall
/// time and more than this many times its CPU time (`far_shorter`).
const SHORT_FACTOR: f64 = 5.0;
/// Only beside a run of at least this wall time, seconds: the plan does not
/// depend on the tests below it, and their times scatter more.
const SHORT_BESIDE: f64 = 10.0;
/// The format of the profile file.
pub const FORMAT: u32 = 1;
/// The passes that clear a timing-sensitive mark no failure under load
/// explains (`passes_to_clear`): as many as the runs kept, so that the kept
/// runs alone tell it (`old_mark_goes`).
pub const SENSITIVE_CLEAR_PASSES: u32 = 5;
/// How often `passes_to_clear` doubles at most: 80 passes.
const CLEAR_DOUBLINGS: u32 = 4;

/// How a test's run ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultKind {
    Passed,
    /// ctest's skip (a skip return code or regular expression).
    Skipped,
    Failed,
    Timeout,
    /// Over its memory limit (Job Object limit, cgroup memory.max).
    KilledForMemory,
    /// Not the test's fault: the disk below its floor, ctest not starting.
    Environment,
    /// Never started: its fixture's setup failed, or the run stopped.
    #[default]
    NotRun,
}

impl ResultKind {
    pub fn ok(self) -> bool {
        matches!(self, ResultKind::Passed | ResultKind::Skipped)
    }

    /// A failure of the environment rather than of the code: these add
    /// less to the failure score.
    pub fn environmental(self) -> bool {
        matches!(
            self,
            ResultKind::Timeout | ResultKind::KilledForMemory | ResultKind::Environment
        )
    }

    /// The run started, so its times and memory tell something.
    pub fn measured(self) -> bool {
        self != ResultKind::NotRun
    }

    pub fn label(self) -> &'static str {
        match self {
            ResultKind::Passed => "passed",
            ResultKind::Skipped => "skipped",
            ResultKind::Failed => "failed",
            ResultKind::Timeout => "timeout",
            ResultKind::KilledForMemory => "killed for memory",
            ResultKind::Environment => "environment",
            ResultKind::NotRun => "not run",
        }
    }
}

/// One measured run of a test.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Run {
    /// Seconds since the Unix epoch at the start.
    pub when: u64,
    pub result: ResultKind,
    /// Wall time, seconds.
    pub wall: f64,
    /// CPU time of the process tree (user and system), seconds.
    pub cpu: f64,
    /// Peak memory of the process tree, bytes.
    pub peak: u64,
    /// Its host's mean CPU load during the run, 0 to 1 (the share of the
    /// host's threads busy).
    #[serde(default)]
    pub load: f64,
    /// The hard memory limit the run had, bytes.
    #[serde(default)]
    pub limit: Option<u64>,
    /// A UI entry's run: the most other UI entries that ran beside it
    /// (`concurrency`); None for the other tests.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beside: Option<u32>,
    /// A corpus test's run: the seconds of its own children together
    /// (`corpus::child_seconds`, mitcad#7462); None for the other tests, a
    /// run cut short and the runs from before they were kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_seconds: Option<f64>,
    /// A run again of a test that failed in the same run of the runner, on
    /// the same code: the mean load of the attempt that failed, as the
    /// admission counts it (`runner::node_loads`; `update_mark`,
    /// mitcad#7480).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rerun_of: Option<f64>,
    /// How much of `wall` the test waited for a processor on a full host
    /// (`sys::Usage::waited`, W-144), seconds; None where it did not or that
    /// is not known. The prediction leaves it out (`own_runs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waited: Option<f64>,
}

/// What the file keeps of one test.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TestProfile {
    /// The newest last.
    #[serde(default)]
    pub runs: Vec<Run>,
    /// The runs that newer ones pushed out of `runs`, the newest last: with
    /// `runs` the last `SHORT_RUNS` at most. They predict nothing. They tell
    /// `keep` when this many took the test's length (`since`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub past: Vec<Run>,
    /// The start of the first of the last `SHORT_RUNS` runs that `past` and
    /// `runs` held together: from then on the file knows the test's length,
    /// and `fresher` leaves older runs out. It stays when a real run drops
    /// short ones and fewer are left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<u64>,
    /// The runs since the last of `runs` that were far shorter than one of
    /// them (`keep`): the test was skipped or took an earlier result. They
    /// predict nothing until there are `SHORT_RUNS` of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub short: Vec<Run>,
    /// +10 for each failure, +2 for an environment failure, -1 for each
    /// pass, never below 0.
    #[serde(default)]
    pub failure_score: f64,
    /// Timing-sensitive, it failed under load and passed when it ran again:
    /// starts only when the machine is calmer (`update_mark`).
    #[serde(default)]
    pub sensitive: bool,
    /// Passes, at any load, since it was marked sensitive.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub mark_passes: u32,
    /// The failures under load whose rerun passed, over its whole history:
    /// each doubles the passes that clear its mark (`passes_to_clear`). 0
    /// with a mark: an older runner set it, by any failure under load
    /// (`old_mark_goes`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub load_failures: u32,
    /// Times the test went over its memory limit.
    #[serde(default)]
    pub memory_kills: u32,
    /// A UI entry that failed beside other UI entries and passed with
    /// fewer: the other UI entries it may have beside it
    /// (`concurrency::update_room`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_room: Option<u32>,
    /// Passes with its room full since the room last changed.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub room_passes: u32,
    /// A corpus test's files (`corpus`): each file's last time and peak in
    /// a child process, by the key the test gives it (its path, a label).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub files: BTreeMap<String, FileRun>,
}

impl TestProfile {
    /// Its last runs, the short ones too but not `past`, the newest last.
    pub fn all_runs(&self) -> impl DoubleEndedIterator<Item = &Run> {
        self.runs.iter().chain(&self.short)
    }
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// The machine the profiles were measured on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Machine {
    #[serde(default)]
    pub cores: usize,
    #[serde(default)]
    pub memory: u64,
}

/// The whole file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profiles {
    pub format: u32,
    #[serde(default)]
    pub machine: Machine,
    #[serde(default)]
    pub tests: BTreeMap<String, TestProfile>,
    // An older runner's `ui_caps` (the UI entries at once it learnt down
    // from contention failures) is no field: an old file reads without it,
    // and its next save drops it (the machine's cap is the bound,
    // mitcad#2124).
}

impl Default for Profiles {
    fn default() -> Self {
        Profiles {
            format: FORMAT,
            machine: Machine::default(),
            tests: BTreeMap::new(),
        }
    }
}

/// What the scheduler expects of a test.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prediction {
    /// Wall time, seconds.
    pub wall: f64,
    /// Mean busy cores (CPU time / wall time).
    pub cores: f64,
    /// Peak memory with the margin, bytes.
    pub memory: u64,
    /// Peak memory without the margin (the p90), bytes.
    pub memory_raw: u64,
    /// From history (false: the cautious defaults).
    pub known: bool,
}

/// The defaults for a test with no history, and the margin.
#[derive(Clone, Copy, Debug)]
pub struct Defaults {
    pub wall: f64,
    pub cores: f64,
    pub memory: u64,
    /// Multiplies the p90 of the peak memory.
    pub margin: f64,
}

/// What a test with no history is taken to be, by its name and labels.
/// Cargo test builds share their compiler lock; the native macOS runner
/// also reserves a conservative compiler floor (`macos_policy`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `app.ui-*`, or labelled `ui`: 1 GiB, 1 core.
    Ui,
    /// A name with `corpus`, or labelled `corpus`: 2 GiB, 2 cores.
    Corpus,
    /// The rest: the given defaults (512 MiB, 1 core).
    Other,
}

pub fn kind_of(name: &str, labels: &[String]) -> Kind {
    let labelled = |word: &str| labels.iter().any(|l| l.eq_ignore_ascii_case(word));
    if name.starts_with("app.ui-") || labelled("ui") {
        Kind::Ui
    } else if name.contains("corpus") || labelled("corpus") {
        Kind::Corpus
    } else {
        Kind::Other
    }
}

/// The defaults of a kind of test.
pub fn kind_defaults(kind: Kind, base: &Defaults) -> Defaults {
    match kind {
        Kind::Ui => Defaults {
            memory: 1 << 30,
            cores: 1.0,
            ..*base
        },
        Kind::Corpus => Defaults {
            memory: 2 << 30,
            cores: 2.0,
            ..*base
        },
        Kind::Other => *base,
    }
}

/// The peak memory a test declares in its ctest ENVIRONMENT, a size as the
/// runner's options take it (`MITCAD_TEST_PEAK=3600M`, mitcad#6052).
pub const DECLARED_PEAK: &str = "MITCAD_TEST_PEAK";

/// The peak memory a test's ENVIRONMENT declares (`DECLARED_PEAK`), bytes;
/// None without one or with one that is no size. A test needs it when its
/// peak is near `schedule::LIMIT_FLOOR` or above it: the first run of a
/// new name has no history to take its hard limit from. One such name, a
/// part of a test that peaks at 3.4 GiB, ran under 4 GiB, where the import
/// cut an item short.
pub fn declared_peak(environment: &[String]) -> Option<u64> {
    environment.iter().find_map(|entry| {
        let size = entry.strip_prefix(DECLARED_PEAK)?.strip_prefix('=')?;
        options::parse_size(size).ok()
    })
}

/// The prediction of a test that declares its peak (`declared_peak`):
/// while it has no history, at least that memory; once it has some, its
/// own runs count alone.
pub fn with_declared_peak(prediction: Prediction, declared: Option<u64>) -> Prediction {
    match declared {
        Some(peak) if !prediction.known => Prediction {
            memory: prediction.memory.max(peak),
            memory_raw: prediction.memory_raw.max(peak),
            ..prediction
        },
        _ => prediction,
    }
}

/// The largest peak of the started runs over the smallest; 1 without
/// runs.
pub fn peak_spread(runs: &[Run]) -> f64 {
    let peaks = runs.iter().filter(|r| r.result.measured());
    let peaks = peaks.map(|r| r.peak.max(1) as f64);
    let (low, high) = peaks.fold((f64::INFINITY, 0.0_f64), |(low, high), p| {
        (low.min(p), high.max(p))
    });
    if high > 0.0 { high / low } else { 1.0 }
}

/// The median of the values; None for none.
pub fn median(values: &[f64]) -> Option<f64> {
    let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if sorted.is_empty() {
        return None;
    }
    sorted.sort_by(|a, b| a.total_cmp(b));
    let middle = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        Some(sorted[middle])
    } else {
        Some((sorted[middle - 1] + sorted[middle]) / 2.0)
    }
}

/// A test with no history borrows the median prediction of its siblings
/// that have one (the tests sharing one of its fixtures or labels); it
/// stays unknown, so that its own first run replaces the guess. A test
/// with a history, or without known siblings, keeps its own.
pub fn borrow(own: Prediction, siblings: &[Prediction]) -> Prediction {
    let known: Vec<&Prediction> = siblings.iter().filter(|p| p.known).collect();
    if own.known || known.is_empty() {
        return own;
    }
    let of = |f: fn(&Prediction) -> f64| {
        let values: Vec<f64> = known.iter().map(|p| f(p)).collect();
        median(&values).unwrap_or(0.0)
    };
    Prediction {
        wall: of(|p| p.wall),
        cores: of(|p| p.cores),
        memory: of(|p| p.memory as f64) as u64,
        memory_raw: of(|p| p.memory_raw as f64) as u64,
        known: false,
    }
}

/// The 90th percentile of the values, interpolated linearly between the
/// nearest ranks; None for none.
pub fn p90(values: &[f64]) -> Option<f64> {
    let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if sorted.is_empty() {
        return None;
    }
    sorted.sort_by(|a, b| a.total_cmp(b));
    let position = 0.9 * (sorted.len() - 1) as f64;
    let low = position.floor() as usize;
    let high = position.ceil() as usize;
    let fraction = position - low as f64;
    Some(sorted[low] + (sorted[high] - sorted[low]) * fraction)
}

/// A run at or below this load (its host's mean CPU load, 0 to 1) always
/// counts for a test's predicted wall time and cores (`calm_runs`,
/// mitcad#4946).
pub const CALM_LOAD: f64 = 0.5;
/// A run above `CALM_LOAD` counts for them only while its load is within
/// this of the calmest kept run's.
pub const LOAD_BAND: f64 = 0.15;

/// The runs whose wall time and cores tell a test's own length
/// (mitcad#4946): those at or below `CALM_LOAD`, and those within
/// `LOAD_BAND` of the calmest run's load; all of them when none has a
/// usable load. A run on a full host is not the test's length: on a node
/// of a hybrid processor with its threads full a test runs at half speed
/// (`cli.f3d_edit_reported` 352 s at a load of 0.94, 116 to 137 s alone),
/// and one such run in the p90 made the test a long entry
/// (`schedule::LONG_WALL`), which starts first at the compile gate, when
/// the nodes fill up, ran slowly again and so kept its prediction. A test
/// whose runs all had about the same load keeps all of them.
pub fn calm_runs<'r>(runs: &[&'r Run]) -> Vec<&'r Run> {
    let calmest = runs
        .iter()
        .map(|r| r.load)
        .filter(|load| load.is_finite())
        .fold(f64::INFINITY, f64::min);
    if !calmest.is_finite() {
        return runs.to_vec();
    }
    let limit = (calmest + LOAD_BAND).max(CALM_LOAD) + 1e-9;
    let calm: Vec<&Run> = runs.iter().copied().filter(|r| r.load <= limit).collect();
    if calm.is_empty() { runs.to_vec() } else { calm }
}

/// A run this much longer than another kept run, as a share of that one's
/// wall time, may have waited (`unheld_runs`, mitcad#7547).
pub const HELD_RISE: f64 = 0.5;

/// Whether `run` waited where `other` did not: it took clearly longer
/// (`HELD_RISE`), and its CPU time rose by less than half as much.
fn held_beside(run: &Run, other: &Run) -> bool {
    let rise = run.wall / other.wall.max(0.01) - 1.0;
    rise >= HELD_RISE && run.cpu - other.cpu < 0.5 * rise * other.cpu
}

/// The runs that did not wait for something outside the test
/// (mitcad#7547); all of them unless the ones that did are fewer than half,
/// so that a test that waits longer by itself from now on is soon predicted
/// by its new time. While the file server stalls, the tests of every node
/// wait and the nodes look calm, so by its load alone (`calm_runs`) a run
/// held there counted before all others: `cli.gears_crown`, 7 s with 3.7
/// cores busy, took 24 s with one at a load of 0.15, its other kept runs
/// were at 0.63 and more, and the next check booked it one core.
pub fn unheld_runs<'r>(runs: &[&'r Run]) -> Vec<&'r Run> {
    let unheld: Vec<&Run> = runs
        .iter()
        .copied()
        .filter(|run| !runs.iter().any(|other| held_beside(run, other)))
        .collect();
    if 2 * unheld.len() > runs.len() {
        unheld
    } else {
        runs.to_vec()
    }
}

/// A run that waited for a processor for at most this share of its wall time
/// tells the test's own length (`own_runs`).
const HARDLY_WAITED: f64 = 0.05;

/// The length of a run that took `wall` seconds and `waited` some of them for a
/// processor, beside `usual`, what the test takes without a wait (W-144): the
/// wait taken out, but never below the usual length for that. The wait is the
/// time in which any one thread waited, so a test of many threads has gone on
/// during much of it.
pub fn own_wall(wall: f64, waited: f64, usual: f64) -> f64 {
    (wall - waited).max(wall.min(usual))
}

/// The runs with their own lengths as their wall times (`own_wall`): on a node
/// with more tests than processors a run takes up to twice its time, which must
/// not raise what the next one is expected to take. The usual length is the
/// longest run that hardly waited (`HARDLY_WAITED`), and with none the shortest
/// run; of the runs that passed, if any did.
pub fn own_runs(runs: &[&Run]) -> Vec<Run> {
    let waited = |r: &Run| r.waited.unwrap_or(0.0);
    let passed = runs.iter().any(|r| r.result == ResultKind::Passed);
    let telling = || {
        runs.iter()
            .filter(move |r| !passed || r.result == ResultKind::Passed)
    };
    let usual = telling()
        .filter(|r| waited(r) <= HARDLY_WAITED * r.wall)
        .map(|r| r.wall)
        .reduce(f64::max)
        .or_else(|| telling().map(|r| r.wall).reduce(f64::min))
        .unwrap_or(0.0);
    runs.iter()
        .map(|&r| Run {
            wall: own_wall(r.wall, waited(r), usual),
            ..r.clone()
        })
        .collect()
}

/// The prediction from a test's runs: the p90 of the last runs' wall time
/// and cores (without their wait for a processor, `own_runs`, and of those
/// that tell its own length, `unheld_runs` and of these
/// `calm_runs`) and of their peak memory (of all of them, times the margin),
/// or the defaults when there are none. `processors` is ctest's PROCESSORS property, a
/// floor for the cores.
pub fn predict(runs: &[Run], processors: f64, defaults: &Defaults) -> Prediction {
    let measured: Vec<&Run> = runs.iter().filter(|r| r.result.measured()).collect();
    let floor = processors.max(0.0);
    if measured.is_empty() {
        let memory = defaults.memory;
        return Prediction {
            wall: defaults.wall,
            cores: defaults.cores.max(floor),
            memory,
            memory_raw: memory,
            known: false,
        };
    }
    let own = own_runs(&measured);
    let own: Vec<&Run> = own.iter().collect();
    let calm = calm_runs(&unheld_runs(&own));
    let walls: Vec<f64> = calm.iter().map(|r| r.wall).collect();
    let cores: Vec<f64> = calm.iter().map(|r| r.cpu / r.wall.max(0.01)).collect();
    let peaks: Vec<f64> = measured.iter().map(|r| r.peak as f64).collect();
    let wall = p90(&walls).unwrap_or(defaults.wall).max(0.01);
    let busy = p90(&cores).unwrap_or(defaults.cores).max(0.05).max(floor);
    let raw = p90(&peaks).unwrap_or(defaults.memory as f64).max(0.0);
    let memory = (raw * defaults.margin).max(64.0 * MIB) as u64;
    Prediction {
        wall,
        cores: busy,
        memory,
        memory_raw: raw as u64,
        known: true,
    }
}

/// The memory a test built beside the run is predicted to take: its own
/// process waiting for the build that runs beside it (cargo's lock on the
/// target folder), then finding it done.
pub const BUILT_BESIDE_MEMORY: u64 = 256 << 20;

/// The prediction of a test whose work runs beside the run
/// (`--built-beside`, mitcad#2886: check-all's crates' test build started
/// with the build step): light in memory and cores, so that it starts at
/// once and waits for that work without holding the budget the work itself
/// takes (the free budget sees that as used memory already); its wall time
/// stays, so that it keeps its rank at the head of the chain of the tests
/// that wait for it.
pub fn built_beside(prediction: Prediction) -> Prediction {
    Prediction {
        wall: prediction.wall,
        cores: prediction.cores.min(0.1),
        memory: prediction.memory.min(BUILT_BESIDE_MEMORY),
        memory_raw: prediction.memory_raw.min(BUILT_BESIDE_MEMORY),
        known: prediction.known,
    }
}

pub const MIB: f64 = 1024.0 * 1024.0;
pub const GIB: f64 = 1024.0 * MIB;

/// The failure score after a run: +10 for a failure, +2 for an
/// environment failure, -1 for a pass, floored at 0; skipped and not run
/// leave it.
pub fn update_score(score: f64, result: ResultKind) -> f64 {
    match result {
        ResultKind::Passed => (score - 1.0).max(0.0),
        ResultKind::Failed => score + 10.0,
        ResultKind::Timeout | ResultKind::KilledForMemory | ResultKind::Environment => score + 2.0,
        ResultKind::Skipped | ResultKind::NotRun => score,
    }
}

/// A test's timing-sensitive mark as its profile keeps it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mark {
    pub sensitive: bool,
    /// Passes since it was marked (`TestProfile::mark_passes`).
    pub passes: u32,
    /// `TestProfile::load_failures`.
    pub load_failures: u32,
}

/// The passes after which a marked test is normal again: 5 for a mark no
/// known failure under load explains, 10 after the first one and twice as
/// many after each further one, at most 80. The passes count at any load,
/// as the queue places a marked test only on a calm host (mitcad#7480:
/// passes under load alone hardly ever came, so a mark stayed for good). A
/// pass on a calm host does not tell that the test bears load, so a test
/// that fails under load once more after losing its mark keeps the next one
/// for longer.
pub fn passes_to_clear(load_failures: u32) -> u32 {
    SENSITIVE_CLEAR_PASSES << load_failures.min(CLEAR_DOUBLINGS)
}

/// A test's mark after a run (mitcad#7480). Only one thing sets it: the test
/// failed under load (a mean load of at least `threshold`) and then passed
/// when it ran again in the same run of the runner, on the same code
/// (`Run::rerun_of`; the runner runs such a test again on a calm host). A
/// failure alone sets none, nor one that the rerun repeats: that fault is
/// the code's (`cli.weld_pipe_branch` failed in four checks with the same
/// wrong answer and was marked). `passes_to_clear` passes clear it; a
/// failure leaves it as it is.
pub fn update_mark(mark: Mark, run: &Run, threshold: f64) -> Mark {
    if run.result != ResultKind::Passed {
        return mark;
    }
    if run.rerun_of.is_some_and(|load| load >= threshold) {
        return Mark {
            sensitive: true,
            passes: 0,
            load_failures: mark.load_failures.saturating_add(1),
        };
    }
    let passes = mark.passes.saturating_add(1);
    if !mark.sensitive || passes >= passes_to_clear(mark.load_failures) {
        return Mark {
            sensitive: false,
            passes: 0,
            ..mark
        };
    }
    Mark { passes, ..mark }
}

/// Whether a mark that an older runner set, by any failure under load, goes
/// by the test's kept runs (mitcad#7480): they all passed (as many as clear
/// such a mark, `passes_to_clear`), or one of them failed on a calm host
/// (below `threshold`), so that the test does not fail by load. The file's
/// next save drops it (`save_runs`), also for a test that no longer runs.
pub fn old_mark_goes(profile: &TestProfile, threshold: f64) -> bool {
    let passed = profile.all_runs().all(|r| r.result == ResultKind::Passed);
    let failed_calm = |r: &Run| r.result == ResultKind::Failed && r.load < threshold;
    profile.sensitive
        && profile.load_failures == 0
        && ((passed && profile.all_runs().count() >= SENSITIVE_CLEAR_PASSES as usize)
            || profile.all_runs().any(failed_calm))
}

/// Adds a run to a test's profile: the run (`keep`: the last
/// `KEPT_RUNS`, the short ones apart), the score, the sensitivity, the memory kills and a UI
/// entry's room. A UI entry's failure beside others that its run passes
/// with fewer beside it (a contention failure) counts +2 as other
/// environment failures, not +10.
pub fn record(profile: &mut TestProfile, run: Run, sensitive_load: f64) {
    if run.result == ResultKind::NotRun {
        return;
    }
    let previous = profile.all_runs().next_back();
    let contended = previous.and_then(|p| concurrency::contention(p, &run));
    let (room, room_passes) =
        concurrency::update_room(profile.ui_room, profile.room_passes, previous, &run);
    profile.ui_room = room;
    profile.room_passes = room_passes;
    profile.failure_score = update_score(profile.failure_score, run.result);
    if contended.is_some() {
        let refunded = profile.failure_score - concurrency::CONTENTION_REFUND;
        profile.failure_score = refunded.max(0.0);
    }
    let mark = Mark {
        sensitive: profile.sensitive,
        passes: profile.mark_passes,
        load_failures: profile.load_failures,
    };
    let mark = update_mark(mark, &run, sensitive_load);
    profile.sensitive = mark.sensitive;
    profile.mark_passes = mark.passes;
    profile.load_failures = mark.load_failures;
    if run.result == ResultKind::KilledForMemory {
        profile.memory_kills += 1;
    }
    keep(profile, run);
}

/// Whether `run` is far shorter than `long`, a run that passed: in wall time
/// and in CPU time, so that neither a stall nor a full host makes the longer
/// one long. A CPU time of 0 in `long` was not measured and tells nothing.
fn far_shorter(run: &Run, long: &Run) -> bool {
    long.result == ResultKind::Passed
        && long.wall >= SHORT_BESIDE
        && run.wall * SHORT_FACTOR < long.wall
        && run.cpu * SHORT_FACTOR < long.cpu
}

/// Puts a run, newer than all kept ones, into a test's history. One far
/// shorter than a kept run did not do the test's work: it was skipped (no
/// DRAWEXE in the build: `geometry.draw_shared.a`, 1.2 s beside 69 s) or took
/// an earlier result (`cli.simulation_loudspeaker_long`, 2 s beside 91 s). It
/// is held apart in `TestProfile::short`, where it pushes no real run out. A
/// real run drops the short ones, also those that were kept before the first
/// real one. `SHORT_RUNS` short ones with no real one between them are the
/// test's length from then on: it has become faster. What the newest
/// `KEPT_RUNS` push out stays in `TestProfile::past` for a while, and
/// `TestProfile::since` moves on whenever the two hold `SHORT_RUNS`.
fn keep(profile: &mut TestProfile, run: Run) {
    if profile.runs.iter().any(|kept| far_shorter(&run, kept)) {
        profile.short.push(run);
        if profile.short.len() < SHORT_RUNS {
            return;
        }
        profile.past.clear();
        profile.runs = std::mem::take(&mut profile.short);
    } else {
        profile.short.clear();
        profile.past.retain(|kept| !far_shorter(kept, &run));
        profile.runs.retain(|kept| !far_shorter(kept, &run));
        profile.runs.push(run);
    }
    let extra = profile.runs.len().saturating_sub(KEPT_RUNS);
    profile.past.extend(profile.runs.drain(..extra));
    let extra = profile.past.len().saturating_sub(SHORT_RUNS - KEPT_RUNS);
    profile.past.drain(..extra);
    if profile.past.len() + profile.runs.len() >= SHORT_RUNS {
        profile.since = profile.past.first().map(|first| first.when);
    }
}

/// A test's histories of two profile files as one, the newer of each
/// (mitcad#4759, the runner's `--profiles-also`): each of its files' newest
/// run of the two (`TestProfile::files`), and its runs of both in the order
/// they started, the newest `KEPT_RUNS` with the short ones apart (`keep`; a run both
/// have once). The runs in `TestProfile::past` count too. Once a file has had
/// `SHORT_RUNS` that are the test's length, the runs from before them
/// (`TestProfile::since`) count no more, however long they were; fewer short
/// ones do not push a long one out. Its other fields stay `own`'s.
/// The corpus run on a cluster node predicts by the nodes' profiles, which learn only while the corpus runs on a node: in
/// bundle-dev-866, the first run there in twelve days, their largest
/// design peak was 1.6 GiB where this machine's profiles had 3.6 GiB, so
/// that design's children got a 4 GiB data limit (their test's floor)
/// instead of 7.3 GiB, two failed allocating at 2.7 and 3.2 GiB, and the
/// step claimed 4.4 GiB of its node.
pub fn fresher(own: &mut TestProfile, other: &TestProfile) {
    for (key, run) in &other.files {
        if own.files.get(key).is_none_or(|mine| mine.when < run.when) {
            own.files.insert(key.clone(), *run);
        }
    }
    let history = |p: &TestProfile| -> Vec<Run> {
        let past = p.past.iter();
        past.chain(p.all_runs()).cloned().collect()
    };
    let mut all = history(own);
    let before = all.len();
    for run in history(other) {
        if !all.contains(&run) {
            all.push(run);
        }
    }
    if all.len() == before {
        return;
    }
    // A file knows the test's length without the other's runs from before its
    // `since`: a long one of them would make a speed-up that this file has
    // accepted short again.
    let since = own.since.max(other.since);
    all.retain(|run| since.is_none_or(|since| run.when >= since));
    // In the order they started, as if one file had recorded them all.
    all.sort_by_key(|run| run.when);
    own.past.clear();
    own.runs.clear();
    own.short.clear();
    own.since = since;
    for run in all {
        keep(own, run);
    }
}

/// A change of a test's profile worth reporting: the wall time or the
/// peak memory halved or doubled against the prediction, by at least 10 s
/// or 256 MiB.
pub fn big_change(before: &Prediction, wall: f64, peak: u64) -> Option<String> {
    if !before.known {
        return None;
    }
    let mut changes = Vec::new();
    let wall_ratio = wall / before.wall.max(0.01);
    if (wall_ratio >= 2.0 || wall_ratio <= 0.5) && (wall - before.wall).abs() >= 10.0 {
        changes.push(format!("wall {:.0} s -> {wall:.0} s", before.wall));
    }
    let old = before.memory_raw as f64;
    let new = peak as f64;
    let peak_ratio = new / old.max(1.0);
    if (peak_ratio >= 2.0 || peak_ratio <= 0.5) && (new - old).abs() >= 256.0 * MIB {
        changes.push(format!("peak {:.0} MiB -> {:.0} MiB", old / MIB, new / MIB));
    }
    if changes.is_empty() {
        None
    } else {
        Some(changes.join(", "))
    }
}

/// The default profile file: `MITCAD_TEST_PROFILES`, else
/// `~/.mitcad/test-profiles.json` (per machine, outside every build tree
/// and mirror, so that fresh build folders and removed mirrors keep it).
pub fn default_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("MITCAD_TEST_PROFILES") {
        return Some(PathBuf::from(path));
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(
        PathBuf::from(home)
            .join(".mitcad")
            .join("test-profiles.json"),
    )
}

/// Reads the file; a missing file is empty profiles.
pub fn load(path: &Path) -> Result<Profiles, String> {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|e| format!("cannot read the profiles {}: {e}", path.display())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Profiles::default()),
        Err(e) => Err(format!("cannot read the profiles {}: {e}", path.display())),
    }
}

/// A lock file beside the profiles, so that runs of several checkouts on
/// the machine add their runs one at a time. Removed on drop.
pub struct FileLock {
    path: PathBuf,
}

impl FileLock {
    /// Waits up to 30 s for the lock; a lock older than two minutes is
    /// left from a run that stopped and is taken over.
    pub fn acquire(target: &Path) -> Option<FileLock> {
        let mut name = target.as_os_str().to_owned();
        name.push(".lock");
        let path = PathBuf::from(name);
        for _ in 0..300 {
            let created = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path);
            match created {
                Ok(_) => return Some(FileLock { path }),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    let stale = fs::metadata(&path)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| SystemTime::now().duration_since(t).ok())
                        .is_some_and(|age| age > Duration::from_secs(120));
                    if stale {
                        let _ = fs::remove_file(&path);
                        continue;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
                Err(_) => return None,
            }
        }
        None
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Adds the runs to the file under its lock (`update`), recording each
/// run. The tests named in `untimed` (`keeps_timing_mark`, mitcad#5631)
/// keep no timing-sensitive mark: their record clears it. The marks of an
/// older runner that the kept runs do not bear out go from every test of the
/// file (`old_mark_goes`, mitcad#7480).
pub fn save_runs(
    path: &Path,
    runs: &[(String, Run)],
    machine: &Machine,
    sensitive_load: f64,
    untimed: &[String],
) -> Result<(), String> {
    update(path, |profiles| {
        profiles.machine = machine.clone();
        for (name, run) in runs {
            let profile = profiles.tests.entry(name.clone()).or_default();
            record(profile, run.clone(), sensitive_load);
            if untimed.contains(name) {
                clear_timing_mark(profile);
            }
        }
        for profile in profiles.tests.values_mut() {
            if old_mark_goes(profile, sensitive_load) {
                clear_timing_mark(profile);
            }
        }
    })
}

/// Whether a test of the kind is held to a calm host by its history's
/// timing-sensitive mark (`TestProfile::sensitive`, mitcad#5631): every
/// kind but a corpus test. A corpus test fails by a design's import (a
/// child that exits with an error) or by its run's deadline, not by a
/// time limit of its own; its runs load their host by themselves (two to
/// three children of several cores each); so any failure of one in a
/// bundle with an import change marked it, and the passes under load that
/// then cleared a mark never came on the nodes, which it loads to 0.3 to
/// 0.4. Marked, it waited for a node without UI
/// entries below the sensitive load, at most `queue::SENSITIVE_NODES` of
/// them at once, and no node was held for it (`World::hold_for_long`):
/// `f3d.corpus_designs` parts 3, 5 and 8 so started only once a check's UI
/// step had no entries left to place, 290 to 630 s after the step's other
/// tests had ended (bundle-dev-1078 to -1082), and the third waited for
/// another part's node.
pub fn keeps_timing_mark(kind: Kind) -> bool {
    kind != Kind::Corpus
}

/// Drops a test's timing-sensitive mark (`keeps_timing_mark`).
pub fn clear_timing_mark(profile: &mut TestProfile) {
    profile.sensitive = false;
    profile.mark_passes = 0;
    profile.load_failures = 0;
}

/// Adds the corpus tests' file runs to the file under its lock (`update`):
/// each test's rows into its files (`corpus::merge`).
pub fn save_files(
    path: &Path,
    rows: &[(String, Vec<(String, FileRun)>)],
    now: u64,
) -> Result<(), String> {
    update(path, |profiles| {
        for (name, files) in rows {
            let profile = profiles.tests.entry(name.clone()).or_default();
            corpus::merge(&mut profile.files, files, now);
        }
    })
}

/// Changes the file under its lock: reads the file again (another run may
/// have written it since), applies `change`, writes a temporary file and
/// renames it over the old one; what `change` returns.
pub fn update<T>(path: &Path, change: impl FnOnce(&mut Profiles) -> T) -> Result<T, String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let lock = FileLock::acquire(path);
    if lock.is_none() {
        eprintln!("testrun: no lock on {}; writing anyway", path.display());
    }
    let mut profiles = load(path)?;
    let changed = change(&mut profiles);
    let text = serde_json::to_string_pretty(&profiles)
        .map_err(|e| format!("cannot write the profiles: {e}"))?;
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(format!(".{}.tmp", std::process::id()));
    let temporary = PathBuf::from(temporary);
    fs::write(&temporary, text)
        .map_err(|e| format!("cannot write {}: {e}", temporary.display()))?;
    fs::rename(&temporary, path).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    drop(lock);
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(result: ResultKind, wall: f64, cpu: f64, peak_mib: f64) -> Run {
        Run {
            when: 0,
            result,
            wall,
            cpu,
            peak: (peak_mib * MIB) as u64,
            load: 0.0,
            limit: None,
            beside: None,
            child_seconds: None,
            rerun_of: None,
            waited: None,
        }
    }

    const DEFAULTS: Defaults = Defaults {
        wall: 60.0,
        cores: 2.0,
        memory: 4 * 1024 * 1024 * 1024,
        margin: 1.25,
    };

    #[test]
    fn p90_interpolates_between_ranks() {
        assert_eq!(p90(&[]), None);
        assert_eq!(p90(&[3.0]), Some(3.0));
        // 0.9 * 4 = 3.6: between the 4th (40) and the 5th (50).
        let value = p90(&[50.0, 10.0, 30.0, 20.0, 40.0]).unwrap();
        assert!((value - 46.0).abs() < 1e-9);
    }

    #[test]
    fn unknown_tests_get_the_defaults() {
        let p = predict(&[], 0.0, &DEFAULTS);
        assert!(!p.known);
        assert_eq!(p.memory, DEFAULTS.memory);
        assert_eq!(p.cores, 2.0);
        // PROCESSORS raises the cores.
        assert_eq!(predict(&[], 4.0, &DEFAULTS).cores, 4.0);
    }

    #[test]
    fn unknown_tests_are_guessed_by_kind() {
        let labels = |l: &[&str]| -> Vec<String> { l.iter().map(|s| s.to_string()).collect() };
        assert_eq!(kind_of("app.ui-windows-sketch-cube", &[]), Kind::Ui);
        assert_eq!(kind_of("viewer", &labels(&["UI"])), Kind::Ui);
        assert_eq!(kind_of("f3d.corpus_occt", &[]), Kind::Corpus);
        assert_eq!(kind_of("rvt", &labels(&["corpus"])), Kind::Corpus);
        assert_eq!(kind_of("core.model", &labels(&["rust"])), Kind::Other);
        let base = Defaults {
            wall: 60.0,
            cores: 1.0,
            memory: 512 << 20,
            margin: 1.25,
        };
        let ui = predict(&[], 0.0, &kind_defaults(Kind::Ui, &base));
        assert_eq!((ui.memory, ui.cores), (1 << 30, 1.0));
        let corpus = predict(&[], 0.0, &kind_defaults(Kind::Corpus, &base));
        assert_eq!((corpus.memory, corpus.cores), (2 << 30, 2.0));
        let other = predict(&[], 0.0, &kind_defaults(Kind::Other, &base));
        assert_eq!(
            (other.memory, other.cores, other.wall),
            (512 << 20, 1.0, 60.0)
        );
        assert!(!ui.known && !corpus.known && !other.known);
    }

    #[test]
    fn spreads_compare_the_largest_and_smallest_peak() {
        assert_eq!(peak_spread(&[]), 1.0);
        let warm = run(ResultKind::Passed, 1.0, 1.0, 50.0);
        let cold = run(ResultKind::Passed, 1.0, 1.0, 5000.0);
        assert!((peak_spread(&[warm.clone(), cold]) - 100.0).abs() < 1e-9);
        assert_eq!(peak_spread(&[warm.clone(), warm]), 1.0);
    }

    #[test]
    fn unknown_tests_borrow_their_siblings_median() {
        let guess = predict(&[], 0.0, &DEFAULTS);
        let sibling = |wall: f64, memory_mib: f64| {
            let history = [run(ResultKind::Passed, wall, wall, memory_mib)];
            predict(&history, 0.0, &DEFAULTS)
        };
        let siblings = [
            sibling(10.0, 100.0),
            sibling(30.0, 300.0),
            sibling(20.0, 200.0),
        ];
        let borrowed = borrow(guess, &siblings);
        assert!(!borrowed.known);
        assert!((borrowed.wall - 20.0).abs() < 1e-9);
        assert!((borrowed.cores - 1.0).abs() < 1e-9);
        assert_eq!(borrowed.memory, siblings[2].memory);
        // An even count takes the mean of the middle two.
        assert_eq!(median(&[1.0, 4.0, 2.0, 3.0]), Some(2.5));
        assert_eq!(median(&[]), None);
        // Unknown siblings lend nothing; a known test keeps its own.
        assert_eq!(borrow(guess, &[guess]), guess);
        assert_eq!(borrow(guess, &[]), guess);
        let own = sibling(99.0, 50.0);
        assert_eq!(borrow(own, &siblings), own);
    }

    #[test]
    fn a_new_test_is_predicted_at_its_declared_peak() {
        let declared = |entry: &str| declared_peak(&["LANG=C".to_owned(), entry.to_owned()]);
        assert_eq!(declared("MITCAD_TEST_PEAK=3600M"), Some(3600 << 20));
        assert_eq!(declared("MITCAD_TEST_PEAK=much"), None);
        assert_eq!(declared("MITCAD_TEST_PEAKS=1G"), None);
        assert_eq!(declared_peak(&[]), None);

        // Without a history: at least the declared peak, the rest as
        // guessed; a smaller one than the guess changes nothing.
        let peak = Some(5 << 30);
        let guess = predict(&[], 0.0, &DEFAULTS);
        let new = with_declared_peak(guess, peak);
        assert_eq!((new.memory, new.memory_raw), (5 << 30, 5 << 30));
        assert_eq!((new.wall, new.cores), (guess.wall, guess.cores));
        assert!(!new.known);
        assert_eq!(with_declared_peak(guess, Some(1 << 30)), guess);
        assert_eq!(with_declared_peak(guess, None), guess);

        // Its own runs replace it.
        let runs = [run(ResultKind::Passed, 9.0, 9.0, 700.0)];
        let known = predict(&runs, 0.0, &DEFAULTS);
        assert_eq!(with_declared_peak(known, peak), known);
    }

    #[test]
    fn prediction_is_the_p90_with_the_margin() {
        let runs: Vec<Run> = (1..=5)
            .map(|i| {
                let f = f64::from(i);
                run(ResultKind::Passed, 10.0 * f, 20.0 * f, 100.0 * f)
            })
            .collect();
        let p = predict(&runs, 0.0, &DEFAULTS);
        assert!(p.known);
        assert!((p.wall - 46.0).abs() < 1e-9);
        assert!((p.cores - 2.0).abs() < 1e-9);
        assert_eq!(p.memory_raw, (460.0 * MIB) as u64);
        assert_eq!(p.memory, (460.0 * MIB * 1.25) as u64);
    }

    #[test]
    fn a_run_that_waited_for_a_processor_does_not_raise_the_time() {
        let waited = |wall: f64, cpu: f64, waited: f64| Run {
            waited: Some(waited),
            ..run(ResultKind::Passed, wall, cpu, 100.0)
        };
        let calm = run(ResultKind::Passed, 100.0, 90.0, 100.0);
        let wall = |runs: &[Run]| predict(runs, 0.0, &DEFAULTS).wall;
        // Twice its time on a full node, and of many threads, one of which
        // waited nearly always: still what it takes on a calm one.
        assert!((wall(&[calm.clone(), waited(203.0, 95.0, 103.0)]) - 100.0).abs() < 1e-9);
        assert!((wall(&[calm.clone(), waited(203.0, 95.0, 200.0)]) - 100.0).abs() < 1e-9);
        // The cores it kept busy are those of its own length too.
        let p = predict(&[waited(200.0, 90.0, 100.0)], 0.0, &DEFAULTS);
        assert!((p.cores - 0.45).abs() < 1e-9, "{p:?}");
        let p = predict(&[calm.clone(), waited(200.0, 90.0, 100.0)], 0.0, &DEFAULTS);
        assert!((p.cores - 0.9).abs() < 1e-9, "{p:?}");
        // With no calm run left the shortest one is the measure.
        let full = [waited(150.0, 90.0, 140.0), waited(210.0, 90.0, 200.0)];
        assert!((wall(&full) - 150.0).abs() < 1e-9);
        // What it took longer without waiting counts.
        let grown = [waited(300.0, 280.0, 20.0), waited(300.0, 280.0, 20.0)];
        assert!((wall(&grown) - 300.0).abs() < 1e-9);
        let grown = [calm, grown[0].clone(), grown[1].clone()];
        assert!((wall(&grown) - 280.0).abs() < 1e-9);
    }

    #[test]
    fn a_test_built_beside_is_predicted_light_with_its_wall_time() {
        // The crates' test build at 20 GiB and 8 cores for 1800 s, built
        // beside the run (mitcad#2886): light, its rank's wall time kept.
        let build = Prediction {
            wall: 1800.0,
            cores: 8.0,
            memory: 20 << 30,
            memory_raw: 16 << 30,
            known: true,
        };
        let light = built_beside(build);
        assert!((light.wall - 1800.0).abs() < 1e-9);
        assert!((light.cores - 0.1).abs() < 1e-9);
        assert_eq!(light.memory, BUILT_BESIDE_MEMORY);
        assert_eq!(light.memory_raw, BUILT_BESIDE_MEMORY);
        assert!(light.known);
        // A test already lighter than that keeps its own.
        let small = Prediction {
            wall: 2.0,
            cores: 0.05,
            memory: 64 << 20,
            memory_raw: 50 << 20,
            known: false,
        };
        assert_eq!(built_beside(small), small);
    }

    #[test]
    fn small_tests_get_a_memory_floor() {
        let p = predict(&[run(ResultKind::Passed, 1.0, 0.1, 1.0)], 0.0, &DEFAULTS);
        assert_eq!(p.memory, (64.0 * MIB) as u64);
    }

    #[test]
    fn scores_rise_on_failures_and_fall_on_passes() {
        assert_eq!(update_score(0.0, ResultKind::Failed), 10.0);
        assert_eq!(update_score(10.0, ResultKind::Passed), 9.0);
        assert_eq!(update_score(0.0, ResultKind::Passed), 0.0);
        assert_eq!(update_score(0.0, ResultKind::KilledForMemory), 2.0);
        assert_eq!(update_score(0.0, ResultKind::Timeout), 2.0);
        assert_eq!(update_score(0.0, ResultKind::Environment), 2.0);
        assert_eq!(update_score(3.0, ResultKind::Skipped), 3.0);
        // About ten passes bring a failure back to normal.
        let mut score = update_score(0.0, ResultKind::Failed);
        for _ in 0..10 {
            score = update_score(score, ResultKind::Passed);
        }
        assert_eq!(score, 0.0);
    }

    /// A profile after `runs`, each (its result, its load, the load of the
    /// failure it is the rerun of), from `before` on.
    fn after(before: TestProfile, runs: &[(ResultKind, f64, Option<f64>)]) -> TestProfile {
        let mut profile = before;
        for &(result, load, rerun_of) in runs {
            let next = Run {
                load,
                rerun_of,
                ..run(result, 20.0, 20.0, 100.0)
            };
            record(&mut profile, next, 0.7);
        }
        profile
    }

    #[test]
    fn a_failure_under_load_marks_a_test_only_when_its_rerun_passes() {
        use ResultKind::{Failed, Passed};
        let passed = after(TestProfile::default(), &[(Passed, 0.2, None)]);
        // mitcad#7480: cli.weld_pipe_branch failed under load with the same
        // wrong answer in check after check: its rerun repeats it, no mark.
        let failed = after(passed.clone(), &[(Failed, 0.99, None)]);
        assert!(!failed.sensitive);
        let repeated = after(failed.clone(), &[(Failed, 0.2, Some(0.99))]);
        assert!(!repeated.sensitive);
        // A later check's pass is another code's: it tells nothing.
        assert!(!after(repeated, &[(Passed, 0.2, None)]).sensitive);
        // Its rerun passes: the failure was the load's.
        let marked = after(failed, &[(Passed, 0.2, Some(0.99))]);
        assert!(marked.sensitive);
        assert_eq!((marked.load_failures, marked.mark_passes), (1, 0));
        // The failure on a calm host was not, whatever the rerun does.
        let calm = [(Failed, 0.69, None), (Passed, 0.2, Some(0.69))];
        assert!(!after(passed, &calm).sensitive);
    }

    #[test]
    fn passes_on_calm_nodes_clear_a_mark_and_load_failures_keep_it() {
        use ResultKind::{Failed, Passed};
        let by_load = [(Failed, 0.9, None), (Passed, 0.2, Some(0.9))];
        let calm = |n: usize| vec![(Passed, 0.2, None); n];
        let marked = after(TestProfile::default(), &by_load);
        // Where the queue places it, below 0.7: the tenth pass clears it.
        let nine = after(marked.clone(), &calm(9));
        assert!(nine.sensitive);
        assert!(!after(nine.clone(), &calm(1)).sensitive);
        // A failure that is not the load's neither clears nor keeps it.
        let broken = after(nine.clone(), &[(Failed, 0.2, None)]);
        assert!(broken.sensitive);
        assert!(!after(broken, &calm(1)).sensitive);
        // One more failure under load keeps it, for twice as many passes;
        // so does one after it lost the mark.
        for before in [nine.clone(), after(nine, &calm(1))] {
            let again = after(before, &by_load);
            let kept = after(again, &calm(19));
            assert!(kept.sensitive);
            assert!(!after(kept, &calm(1)).sensitive);
        }
        // At most 80.
        assert_eq!(passes_to_clear(40), 80);
    }

    #[test]
    fn an_older_runners_marks_go_by_the_runs_kept() {
        use ResultKind::{Failed, Passed, Timeout};
        // A file of an older runner: marks without a known failure under
        // load, its count of passes under load no field any more.
        let old = r#"{"sensitive":true,"loaded_passes":2}"#;
        let mut profiles = Profiles::default();
        let mut add = |name: &str, runs: &[(ResultKind, f64)]| {
            let mut test: TestProfile = serde_json::from_str(old).unwrap();
            for &(result, load) in runs {
                test.runs.push(Run {
                    load,
                    ..run(result, 9.0, 9.0, 100.0)
                });
            }
            profiles.tests.insert(name.to_owned(), test);
        };
        add("passes", &[(Passed, 0.2); 5]);
        let mut calm = vec![(Passed, 0.2); 4];
        calm.push((Failed, 0.4));
        add("fails on a calm host", &calm);
        // Not told yet: a failure under load, a time limit, too few runs.
        let mut loaded = vec![(Passed, 0.2); 4];
        loaded.push((Failed, 0.9));
        add("failed under load", &loaded);
        loaded[4] = (Timeout, 0.9);
        add("timed out", &loaded);
        add("new", &[(Passed, 0.2); 2]);
        // This runner's own mark waits for its ten passes.
        let own = after(
            TestProfile::default(),
            &[(Failed, 0.9, None), (Passed, 0.2, Some(0.9))],
        );
        let own = after(own, &[(Passed, 0.2, None); 5]);
        profiles.tests.insert("own".to_owned(), own);
        let dir = std::env::temp_dir().join(format!("mitcad-7480-profiles-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("profiles.json");
        fs::write(&path, serde_json::to_string(&profiles).unwrap()).unwrap();
        // Any run's save drops them, whichever tests it ran.
        let other = [("other".to_owned(), run(Passed, 1.0, 1.0, 1.0))];
        save_runs(&path, &other, &Machine::default(), 0.7, &[]).unwrap();
        let read = load(&path).unwrap();
        let marked: Vec<&str> = read
            .tests
            .iter()
            .filter(|(_, t)| t.sensitive)
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(marked, ["failed under load", "new", "own", "timed out"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_corpus_test_keeps_no_timing_mark() {
        // mitcad#5631: a corpus part's failure under load (a design's
        // import) marked it timing-sensitive.
        assert!(!keeps_timing_mark(kind_of("f3d.corpus_designs.5", &[])));
        assert!(!keeps_timing_mark(kind_of(
            "f3d.models_loft",
            &["corpus".to_owned()]
        )));
        assert!(keeps_timing_mark(kind_of("cli.dense_dxf_timing", &[])));
        assert!(keeps_timing_mark(kind_of("app.ui-sketch", &[])));
        // Its record clears an old mark, and a failure under load whose
        // rerun passes sets none.
        let dir = std::env::temp_dir().join(format!("mitcad-5631-profiles-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("profiles.json");
        let part = "f3d.corpus_designs.5".to_owned();
        let other = "cli.fillet_timing".to_owned();
        let mut profiles = Profiles::default();
        for name in [&part, &other] {
            profiles.tests.insert(
                name.clone(),
                TestProfile {
                    runs: vec![run(ResultKind::Passed, 1.0, 1.0, 1.0)],
                    ..TestProfile::default()
                },
            );
        }
        profiles.tests.get_mut(&part).unwrap().sensitive = true;
        profiles.tests.get_mut(&part).unwrap().load_failures = 3;
        fs::write(&path, serde_json::to_string(&profiles).unwrap()).unwrap();
        let passed = run(ResultKind::Passed, 2.0, 1.0, 1.0);
        save_runs(
            &path,
            &[(part.clone(), passed)],
            &Machine::default(),
            0.7,
            std::slice::from_ref(&part),
        )
        .unwrap();
        let read = load(&path).unwrap();
        assert!(!read.tests[&part].sensitive);
        assert_eq!(read.tests[&part].load_failures, 0);
        let again = Run {
            rerun_of: Some(0.9),
            ..run(ResultKind::Passed, 2.0, 1.0, 1.0)
        };
        let runs = [(part.clone(), again.clone()), (other.clone(), again)];
        save_runs(
            &path,
            &runs,
            &Machine::default(),
            0.7,
            std::slice::from_ref(&part),
        )
        .unwrap();
        let read = load(&path).unwrap();
        assert!(!read.tests[&part].sensitive);
        // Another test's does.
        assert!(read.tests[&other].sensitive);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn records_keep_the_last_runs() {
        let mut profile = TestProfile::default();
        for i in 0..8 {
            let passed = run(ResultKind::Passed, f64::from(i), 0.0, 1.0);
            record(&mut profile, passed, 0.7);
        }
        assert_eq!(profile.runs.len(), KEPT_RUNS);
        assert_eq!(profile.runs[0].wall, 3.0);
        let killed = run(ResultKind::KilledForMemory, 1.0, 0.0, 1.0);
        record(&mut profile, killed, 0.7);
        assert_eq!(profile.memory_kills, 1);
        assert_eq!(profile.failure_score, 2.0);
        // A test that never started leaves no run.
        record(&mut profile, run(ResultKind::NotRun, 0.0, 0.0, 0.0), 0.7);
        assert_eq!(profile.runs.len(), KEPT_RUNS);
    }

    #[test]
    fn big_changes_are_named() {
        let history = [run(ResultKind::Passed, 100.0, 100.0, 1000.0)];
        let before = predict(&history, 0.0, &DEFAULTS);
        assert_eq!(big_change(&before, 120.0, (1100.0 * MIB) as u64), None);
        let change = big_change(&before, 250.0, (3000.0 * MIB) as u64).unwrap();
        assert!(change.contains("wall 100 s -> 250 s"), "{change}");
        assert!(change.contains("peak 1000 MiB -> 3000 MiB"), "{change}");
        // Small tests do not count.
        let small = predict(&[run(ResultKind::Passed, 2.0, 1.0, 10.0)], 0.0, &DEFAULTS);
        assert_eq!(big_change(&small, 6.0, (30.0 * MIB) as u64), None);
    }

    #[test]
    fn the_file_round_trips() {
        let mut profiles = Profiles::default();
        let mut profile = TestProfile::default();
        record(&mut profile, run(ResultKind::Failed, 1.0, 2.0, 3.0), 0.7);
        profiles.tests.insert("core.model".into(), profile);
        let text = serde_json::to_string(&profiles).unwrap();
        assert!(text.contains("\"failed\""));
        let back: Profiles = serde_json::from_str(&text).unwrap();
        assert_eq!(back, profiles);
        // Older or partial files read with defaults.
        let partial: Profiles = serde_json::from_str(r#"{"format":1}"#).unwrap();
        assert!(partial.tests.is_empty());
        // An older runner's learnt caps read and are dropped.
        let old: Profiles =
            serde_json::from_str(r#"{"format":1,"ui_caps":{"linux":{"cap":2,"clean_runs":0}}}"#)
                .unwrap();
        assert!(!serde_json::to_string(&old).unwrap().contains("ui_caps"));
        // The UI fields are left out where unset, kept where set.
        assert!(
            !text.contains("beside") && !text.contains("ui_room"),
            "{text}"
        );
        let mut learnt = Profiles::default();
        let mut ui = TestProfile::default();
        let mut failed = run(ResultKind::Failed, 1.0, 1.0, 1.0);
        failed.beside = Some(4);
        record(&mut ui, failed, 0.7);
        learnt.tests.insert("app.ui-x".into(), ui);
        let text = serde_json::to_string(&learnt).unwrap();
        assert!(text.contains("\"beside\":4"), "{text}");
        let back: Profiles = serde_json::from_str(&text).unwrap();
        assert_eq!(back, learnt);
    }

    #[test]
    fn a_failure_beside_other_ui_entries_counts_as_the_environment() {
        let mut profile = TestProfile::default();
        let mut failed = run(ResultKind::Failed, 30.0, 10.0, 300.0);
        failed.beside = Some(11);
        record(&mut profile, failed, 0.7);
        assert_eq!(profile.failure_score, 10.0);
        // Passed alone: +2 for the failure, -1 for the pass; room 5.
        let mut alone = run(ResultKind::Passed, 25.0, 10.0, 300.0);
        alone.beside = Some(0);
        record(&mut profile, alone, 0.7);
        assert_eq!(profile.failure_score, 1.0);
        assert_eq!((profile.ui_room, profile.room_passes), (Some(5), 0));
        // A failure that fails alone too stays a failure.
        let mut real = TestProfile::default();
        let mut first = run(ResultKind::Failed, 30.0, 10.0, 300.0);
        first.beside = Some(3);
        record(&mut real, first, 0.7);
        let mut again = run(ResultKind::Failed, 30.0, 10.0, 300.0);
        again.beside = Some(0);
        record(&mut real, again, 0.7);
        assert_eq!(real.failure_score, 20.0);
        assert_eq!(real.ui_room, None);
    }

    #[test]
    fn a_corpus_tests_files_round_trip_and_older_files_read() {
        // A file written before the files were kept reads with none.
        let old = r#"{"format":1,"tests":{"f3d.corpus_designs":{"runs":[]}}}"#;
        let mut profiles: Profiles = serde_json::from_str(old).unwrap();
        assert!(profiles.tests["f3d.corpus_designs"].files.is_empty());
        assert!(!serde_json::to_string(&profiles).unwrap().contains("files"));
        let rows = vec![(
            "db73863f".to_owned(),
            FileRun {
                wall: 120.5,
                peak: 2 << 30,
                when: 100,
                ..FileRun::default()
            },
        )];
        let test = profiles.tests.get_mut("f3d.corpus_designs").unwrap();
        corpus::merge(&mut test.files, &rows, 100);
        let text = serde_json::to_string(&profiles).unwrap();
        assert!(text.contains("\"files\":{\"db73863f\""), "{text}");
        let back: Profiles = serde_json::from_str(&text).unwrap();
        assert_eq!(back, profiles);
    }

    #[test]
    fn the_newer_history_of_two_profile_files_counts() {
        // mitcad#4759: the nodes' profiles had a corpus test's runs and files
        // of twelve days before; this machine's had the newest.
        let file = |when: u64, peak_gib: f64| FileRun {
            wall: 100.0,
            peak: (peak_gib * 1024.0 * MIB) as u64,
            when,
            ..FileRun::default()
        };
        let at = |when: u64, peak_mib: f64| Run {
            when,
            ..run(ResultKind::Passed, 400.0, 800.0, peak_mib)
        };
        let mut node = TestProfile {
            runs: vec![at(10, 1600.0), at(20, 1650.0), at(30, 1500.0)],
            failure_score: 26.0,
            sensitive: true,
            ..TestProfile::default()
        };
        node.files.insert("grown".to_owned(), file(10, 1.6));
        node.files.insert("only here".to_owned(), file(10, 0.2));
        node.files
            .insert("newer on the node".to_owned(), file(90, 0.5));
        let mut here = TestProfile {
            runs: vec![
                at(20, 1650.0),
                at(60, 4300.0),
                at(70, 4250.0),
                at(80, 4200.0),
            ],
            failure_score: 900.0,
            ..TestProfile::default()
        };
        here.files.insert("grown".to_owned(), file(80, 3.6));
        here.files
            .insert("newer on the node".to_owned(), file(50, 0.4));
        here.files.insert("new".to_owned(), file(80, 1.0));
        fresher(&mut node, &here);
        // Each file's newest run of the two.
        assert_eq!(node.files["grown"], file(80, 3.6));
        assert_eq!(node.files["only here"], file(10, 0.2));
        assert_eq!(node.files["newer on the node"], file(90, 0.5));
        assert_eq!(node.files["new"], file(80, 1.0));
        // The newest runs of both in order, the one they share once.
        let whens: Vec<u64> = node.runs.iter().map(|r| r.when).collect();
        assert_eq!(whens, vec![20, 30, 60, 70, 80]);
        // Its own score and sensitivity.
        assert_eq!(node.failure_score, 26.0);
        assert!(node.sensitive);
        // Nothing of the other: as it was.
        let before = node.clone();
        fresher(&mut node, &TestProfile::default());
        assert_eq!(node, before);

        // Short runs (W-708): ten in a row in one file are the test's length
        // also beside an older long run of the other, whichever file is its
        // own; nine are not, nor ten with the long run among them.
        let ran = |runs: &[(u64, f64)]| {
            let mut test = TestProfile::default();
            for &(when, wall) in runs {
                let run = Run {
                    when,
                    ..run(ResultKind::Passed, wall, 2.0 * wall, 100.0)
                };
                record(&mut test, run, 0.7);
            }
            test
        };
        let walls = |own: &TestProfile, other: &TestProfile| -> Vec<f64> {
            let mut own = own.clone();
            fresher(&mut own, other);
            own.runs.iter().map(|r| r.wall).collect()
        };
        let quick: Vec<(u64, f64)> = (20..30).map(|when| (when, 10.0)).collect();
        let faster = ran(&[&[(5, 100.0)][..], &quick[..]].concat());
        let older = ran(&[(10, 100.0)]);
        assert_eq!(walls(&faster, &older), [10.0; KEPT_RUNS]);
        assert_eq!(walls(&older, &faster), [10.0; KEPT_RUNS]);
        assert_eq!(walls(&ran(&quick[1..]), &older), [100.0]);
        assert_eq!(walls(&faster, &ran(&[(25, 100.0)])), [100.0]);
        // A slower run after the speed-up does not start the count again.
        let slower = ran(&[&[(5, 100.0)][..], &quick[..], &[(30, 25.0), (31, 10.0)]].concat());
        assert_eq!(walls(&slower, &older), [10.0, 10.0, 10.0, 25.0, 10.0]);
        assert_eq!(walls(&older, &slower), [10.0, 10.0, 10.0, 25.0, 10.0]);
        // Nor is the speed-up lost when the next real run drops the reused
        // results among the ten, or all of them (W-766).
        let mixed = [12.0, 2.0, 12.0, 2.0, 12.0, 2.0, 12.0, 2.0, 12.0, 12.0];
        for (ten, left) in [(mixed, KEPT_RUNS), ([2.0; 10], 1)] {
            let mut runs = vec![(5, 100.0)];
            runs.extend((20..30).zip(ten));
            runs.push((40, 12.0));
            let dropped = ran(&runs);
            assert_eq!(walls(&dropped, &older), vec![12.0; left]);
            assert_eq!(walls(&older, &dropped), vec![12.0; left]);
        }
    }

    /// A passed run of `wall` s and `cpu` s of CPU time at its host's
    /// `load`, with a peak of `peak_mib`.
    fn at_load(wall: f64, cpu: f64, peak_mib: f64, load: f64) -> Run {
        Run {
            load,
            ..run(ResultKind::Passed, wall, cpu, peak_mib)
        }
    }

    #[test]
    fn runs_on_a_full_host_do_not_set_the_wall_time() {
        // mitcad#4946: cli.f3d_mirrored_assembly's runs on nodes at their
        // recorded loads. The runs within 0.15 of the calmest one (0.56)
        // count for the wall time and the cores: 153 and 172 s.
        let runs = [
            at_load(153.0, 245.0, 500.0, 0.56),
            at_load(172.0, 280.0, 500.0, 0.68),
            at_load(211.0, 330.0, 500.0, 0.80),
            at_load(245.0, 350.0, 500.0, 0.84),
            at_load(296.0, 370.0, 900.0, 0.92),
        ];
        let p = predict(&runs, 0.0, &DEFAULTS);
        assert!((p.wall - 170.1).abs() < 1e-9, "{}", p.wall);
        let busy = 245.0 / 153.0 + (280.0 / 172.0 - 245.0 / 153.0) * 0.9;
        assert!((p.cores - busy).abs() < 1e-9, "{}", p.cores);
        // The memory still of every run: the p90 of 500, 500, 500, 500 and
        // 900 MiB.
        assert_eq!(p.memory_raw, (740.0 * MIB) as u64);

        // cli.f3d_edit_reported: 223 and 229 s at 0.68 and 0.75, 301, 352
        // and 356 s on full hosts: 228.4 s, no longer a long entry.
        let runs = [
            at_load(223.0, 340.0, 500.0, 0.68),
            at_load(229.0, 350.0, 500.0, 0.75),
            at_load(301.0, 400.0, 500.0, 0.90),
            at_load(352.0, 430.0, 500.0, 0.94),
            at_load(356.0, 440.0, 500.0, 0.95),
        ];
        let p = predict(&runs, 0.0, &DEFAULTS);
        assert!((p.wall - 228.4).abs() < 1e-9, "{}", p.wall);

        // Runs all at about the same load, high or low, all count.
        let runs = [
            at_load(300.0, 300.0, 500.0, 0.90),
            at_load(320.0, 320.0, 500.0, 0.92),
        ];
        assert!((predict(&runs, 0.0, &DEFAULTS).wall - 318.0).abs() < 1e-9);
        let runs = [
            at_load(100.0, 100.0, 500.0, 0.10),
            at_load(140.0, 140.0, 500.0, 0.45),
        ];
        assert!((predict(&runs, 0.0, &DEFAULTS).wall - 136.0).abs() < 1e-9);
        // Runs of an older profile without a load (0) count as calm.
        let runs = [
            at_load(100.0, 100.0, 500.0, 0.0),
            at_load(400.0, 400.0, 500.0, 0.95),
        ];
        assert!((predict(&runs, 0.0, &DEFAULTS).wall - 100.0).abs() < 1e-9);
    }

    #[test]
    fn a_run_held_on_an_idle_host_does_not_set_the_cores() {
        // mitcad#7547: cli.gears_crown's kept runs. The one at 0.15 waited
        // for the file server, the one at 0.99 for a core; of the others
        // the calmest counts. By the loads alone it was 24.1 s and 0.95 cores.
        let mut runs = vec![
            at_load(16.34, 34.57, 307.0, 0.91),
            at_load(38.35, 34.76, 312.0, 0.99),
            at_load(16.75, 35.61, 297.0, 0.92),
            at_load(12.96, 34.50, 285.0, 0.63),
            at_load(24.14, 22.99, 278.0, 0.15),
        ];
        let p = predict(&runs, 0.0, &DEFAULTS);
        assert!((p.wall - 12.96).abs() < 1e-9, "{}", p.wall);
        assert!((p.cores - 34.50 / 12.96).abs() < 1e-9, "{}", p.cores);

        // Once most of the runs take that long, it is the test's length.
        runs.remove(0);
        runs.push(at_load(24.0, 23.0, 278.0, 0.20));
        let p = predict(&runs, 0.0, &DEFAULTS);
        assert!(p.wall > 24.0 && p.cores < 1.0, "{} {}", p.wall, p.cores);
    }

    #[test]
    fn a_reused_result_does_not_replace_a_real_run() {
        let long = || at_load(91.4, 904.5, 575.0, 0.48);
        let reused = || at_load(1.9, 2.3, 191.0, 0.14);
        let wall = |p: &TestProfile| predict(&p.runs, 0.0, &DEFAULTS).wall;
        let add = |p: &mut TestProfile, run: Run, times: usize| {
            for _ in 0..times {
                record(p, run.clone(), 0.7);
            }
        };

        // Reused among real ones: cli.simulation_loudspeaker_long. A skipped
        // run (geometry.draw_shared.a without DRAWEXE) counts as one.
        let mut test = TestProfile::default();
        add(&mut test, long(), 1);
        add(&mut test, reused(), SHORT_RUNS - 2);
        let skipped = Run {
            result: ResultKind::Skipped,
            ..at_load(1.2, 0.1, 27.0, 0.32)
        };
        add(&mut test, skipped, 1);
        assert_eq!((test.runs.len(), test.short.len()), (1, SHORT_RUNS - 1));
        assert_eq!(wall(&test), 91.4);
        // A real run between them starts their count again.
        add(&mut test, long(), 1);
        add(&mut test, reused(), SHORT_RUNS - 1);
        assert_eq!(test.runs, vec![long(), long()]);

        // A real speed-up: the tenth short run in a row is the test's length.
        add(&mut test, reused(), 1);
        assert_eq!(test.runs, vec![reused(); KEPT_RUNS]);
        assert!(test.short.is_empty());
        assert_eq!(wall(&test), 1.9);

        // The first run a reused one: the first real run replaces it.
        let mut test = TestProfile::default();
        add(&mut test, reused(), 1);
        assert_eq!(wall(&test), 1.9);
        add(&mut test, long(), 1);
        add(&mut test, reused(), 1);
        assert_eq!(test.runs, vec![long()]);

        // Quicker by less, or in wall time alone (the CPU time says that it
        // did its work): a run as any other.
        for quicker in [
            at_load(20.0, 170.0, 575.0, 0.2),
            at_load(15.0, 900.0, 575.0, 0.2),
        ] {
            add(&mut test, quicker.clone(), 1);
            assert_eq!(test.runs.last(), Some(&quicker));
            assert!(test.short.is_empty());
        }
    }
}
