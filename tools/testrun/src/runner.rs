// SPDX-License-Identifier: MIT
//! The run: lists the tests through ctest, predicts each from the
//! profiles, starts them one ctest each in the order and at the times the
//! mode decides, measures and classifies each as it ends, reports failures
//! at once, adds the runs to the profiles and writes the end report.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::backtrace::{Place, Reader};
use crate::changed;
use crate::cluster::{self, Cluster, Host, Movable};
use crate::concurrency;
use crate::corpus::{self, Demand, FileRun, Room};
use crate::crash;
use crate::crates::{self, Script, Watch};
use crate::ctest::{self, TestDef};
use crate::fingerprint;
use crate::gate::{self, Gate};
use crate::limit::{self, TimeLimit};
use crate::options::{self, Budget, Mode, Options};
use crate::profile::{self, Defaults, Machine, Prediction, Profiles, ResultKind};
use crate::queue::{self, Asked, Link};
use crate::remote::{self, Remote};
use crate::report::{self, Outcome, Summary};
use crate::schedule::{self, Candidate, LimitFacts, Limits, Now, Running, Seen};
use crate::scratch;
use crate::slow_steps;
use crate::sys;
use crate::time_scale::TimeScale;

/// How often running tests are polled.
const POLL: Duration = Duration::from_millis(100);
/// How often the scheduler looks again without a test ending.
const TICK: Duration = Duration::from_millis(500);
/// How often the profiles are written during the run.
const SAVE_EVERY: Duration = Duration::from_secs(60);
/// ctest's default timeout, for tests without TIMEOUT.
const DEFAULT_TIMEOUT: f64 = 1500.0;
/// How long after its timeout ctest gets before the runner stops it.
pub const GRACE: f64 = 120.0;
/// How long, in seconds, a test that waits for an empty host may wait with
/// nothing else of the run running before the run starts it here itself
/// (`last_left`, mitcad#5652).
const LAST_WAIT: f64 = 60.0;
/// The tests a run runs again on a calm host at most (`calm_rerun_due`,
/// mitcad#7480): a broken build's many failures are not about load.
const CALM_RERUNS: usize = 8;
/// How long, in seconds, those reruns may still wait and run once nothing
/// else of the run runs or could start (`calm_reruns_over`).
const CALM_RERUN_WAIT: f64 = 120.0;
/// The tests that run again after their time limit first, and at once at most
/// (`LateReruns`, W-144): when none of these ends in its time the limit was
/// not the full node's doing, and the others are not run again.
const TIMEOUT_RERUNS: usize = 4;
/// How long, in seconds, such a test may still wait for a host with nothing
/// else on it once nothing else of the run runs or could start; then it runs
/// here (`Runner::leave_calm_reruns`).
const TIMEOUT_RERUN_WAIT: f64 = 300.0;
/// How long after an answer of the cluster's test queue that did not come
/// the run asks it again (mitcad#7521, `Runner::queue_answers`): this long
/// at first, twice as long after each further try, at most the second one.
/// A try may take the queue's whole time to answer, in which the run
/// starts nothing and sees no test end.
const QUEUE_AGAIN: Duration = Duration::from_secs(5);
const QUEUE_AGAIN_MOST: Duration = Duration::from_secs(60);

/// The tests each test waits for, and the fixture setups whose failure
/// keeps it from running: DEPENDS (those in the run), the setup tests of
/// the fixtures it requires, and for a cleanup test the setups and every
/// test requiring its fixtures.
pub fn link(defs: &[TestDef]) -> (Vec<Vec<usize>>, Vec<Vec<usize>>) {
    let index: HashMap<&str, usize> = defs
        .iter()
        .enumerate()
        .map(|(i, d)| (d.name.as_str(), i))
        .collect();
    let mut setup: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut required: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, d) in defs.iter().enumerate() {
        for f in &d.fixtures_setup {
            setup.entry(f.as_str()).or_default().push(i);
        }
        for f in &d.fixtures_required {
            required.entry(f.as_str()).or_default().push(i);
        }
    }
    let mut before = vec![Vec::new(); defs.len()];
    let mut setups = vec![Vec::new(); defs.len()];
    for (i, d) in defs.iter().enumerate() {
        let mut waits: Vec<usize> = Vec::new();
        for name in &d.depends {
            waits.extend(index.get(name.as_str()));
        }
        for f in &d.fixtures_required {
            let of = setup.get(f.as_str()).map_or(&[][..], Vec::as_slice);
            waits.extend(of);
            setups[i].extend(of.iter().filter(|&&s| s != i));
        }
        for f in &d.fixtures_cleanup {
            for list in [setup.get(f.as_str()), required.get(f.as_str())] {
                waits.extend(list.map_or(&[][..], Vec::as_slice));
            }
        }
        waits.retain(|&w| w != i);
        waits.sort_unstable();
        waits.dedup();
        setups[i].sort_unstable();
        setups[i].dedup();
        before[i] = waits;
    }
    (before, setups)
}

/// Each test's siblings: the other tests that require one of its fixtures
/// or carry one of its labels (a test with no history borrows their
/// median prediction, `profile::borrow`).
pub fn siblings(defs: &[TestDef]) -> Vec<Vec<usize>> {
    let mut groups: HashMap<(bool, &str), Vec<usize>> = HashMap::new();
    for (i, d) in defs.iter().enumerate() {
        for f in &d.fixtures_required {
            groups.entry((true, f.as_str())).or_default().push(i);
        }
        for l in &d.labels {
            groups.entry((false, l.as_str())).or_default().push(i);
        }
    }
    let mut out = vec![Vec::new(); defs.len()];
    for members in groups.values() {
        for &i in members {
            out[i].extend(members.iter().filter(|&&j| j != i));
        }
    }
    for group in &mut out {
        group.sort_unstable();
        group.dedup();
    }
    out
}

/// A file name for a test's log.
fn file_name(name: &str) -> String {
    let keep = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
    name.chars()
        .map(|c| if keep(c) { c } else { '_' })
        .collect()
}

/// Whether a cut ssh (`remote::End::Cut`: exit 255, nothing said) keeps
/// its node in the run (mitcad#3451): when the node's agent still answers
/// and the test's ssh was not cut before (a second cut is a lost node, so
/// that a cut that keeps coming never reruns a test for ever).
fn cut_keeps_node(agent_answers: bool, cuts_before: u32) -> bool {
    agent_answers && cuts_before == 0
}

fn unix_now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

/// A running test's process: here, or on a cluster node (mitcad#2843).
enum Proc {
    Here(Box<sys::Process>),
    Node(Box<Remote>),
}

/// How a test's process ended: with its exit and what it used, or with
/// its node lost (no result came back).
enum Ended {
    Exit(sys::Exit, sys::Usage),
    Lost(String),
    /// Its ssh was cut here (`remote::End::Cut`, mitcad#3451).
    Cut(String),
}

impl Proc {
    /// The end once the process has ended; never blocks.
    fn poll(&mut self) -> Option<Ended> {
        match self {
            Proc::Here(process) => {
                let exit = process.poll()?;
                Some(Ended::Exit(exit, process.usage()))
            }
            Proc::Node(remote) => remote.poll().cloned().map(|end| match end {
                remote::End::Done { exit, usage } => Ended::Exit(exit, usage),
                remote::End::Lost(reason) => Ended::Lost(reason),
                remote::End::Cut(reason) => Ended::Cut(reason),
            }),
        }
    }

    /// The working set at the last poll (not known of a test on a node).
    fn current(&self) -> Option<u64> {
        match self {
            Proc::Here(process) => process.current(),
            Proc::Node(_) => None,
        }
    }

    fn kill(&mut self) {
        match self {
            Proc::Here(process) => process.kill(),
            Proc::Node(remote) => remote.kill(),
        }
    }
}

/// A running test.
struct Active {
    process: Proc,
    /// Where it runs: 0 here, `n + 1` on the cluster's node `n`.
    host: usize,
    start: Instant,
    /// Seconds from the run's start.
    started_at: f64,
    limit: Option<u64>,
    log: PathBuf,
    load_sum: f64,
    /// The same of what the admission counts as its host's load
    /// (`node_loads`): it tells whether the test ran under load.
    share_sum: f64,
    samples: u32,
    /// Its time limit, seconds (0: none).
    timeout: f64,
    /// The limit kept here (W-144); None for a test on a node, which keeps
    /// it, and where ctest does (`ctest::own_test_dir` made no folder).
    time_limit: Option<TimeLimit>,
    /// When the runner gives it up, whoever keeps its limit.
    deadline: Option<Instant>,
    stopped: bool,
    /// `stopped` for its time limit.
    late: bool,
    /// A UI entry: the most other UI entries that ran beside it.
    beside: u32,
    /// A test here: its own temporary folder (mitcad#4615), removed with
    /// the running test's state once the test has ended.
    #[allow(dead_code)]
    scratch: Option<scratch::Scratch>,
    /// The tag of its processes and when it started, for a crash's
    /// backtrace (mitcad#5742, `crate::crash`).
    core_tag: String,
    begun: SystemTime,
}

impl Active {
    /// Whether it has run past its time limit, or past the time by which who
    /// keeps that would have stopped it.
    fn over_time(&mut self) -> bool {
        let wall = self.start.elapsed().as_secs_f64();
        let over = match (&mut self.time_limit, &self.process) {
            (Some(limit), Proc::Here(process)) => limit.over(wall, process.waited(), &self.log),
            _ => false,
        };
        over || self.deadline.is_some_and(|d| Instant::now() >= d)
    }
}

enum State {
    Waiting,
    Running(Box<Active>),
    Done,
}

/// A test of the run.
struct Test {
    def: TestDef,
    /// From the profiles (raised after a memory limit).
    prediction: Prediction,
    /// The prediction the run started with, for the changes.
    predicted: Prediction,
    rank: f64,
    score: f64,
    lane: bool,
    sensitive: bool,
    /// A UI entry (`profile::Kind::Ui`), and its room (`concurrency`).
    ui: bool,
    ui_room: Option<usize>,
    /// Rerun alone after failing beside other UI entries (how many).
    again: Option<u32>,
    /// What its profile learns from a failure under load (mitcad#7480): it
    /// has passed before, and its timing-sensitive mark is what makes it
    /// one (`calm_rerun_due`).
    learns_load: bool,
    /// The mean load of its failed attempt, for its rerun's record
    /// (`profile::Run::rerun_of`).
    failed_at: Option<f64>,
    /// It has failed and been reported, and runs again on a calm host only
    /// to tell whether the load was the cause (`run_again_calm`).
    calm_rerun: bool,
    /// Its first attempt went over its time limit: it runs once more with
    /// nothing beside it, and that result counts
    /// (`run_again_after_timeout`, W-133, W-144).
    timed_out: Option<Box<TimedOut>>,
    /// What its hard memory limit is decided from.
    limit_facts: LimitFacts,
    before: Vec<usize>,
    setups: Vec<usize>,
    state: State,
    /// Rerun alone after its memory limit (the limit it had).
    rerun: Option<u64>,
    first: Option<ResultKind>,
    outcome: Option<Outcome>,
    /// A corpus test (`profile::Kind::Corpus`): its files' times come from
    /// the profiles and go back to them (`corpus`).
    corpus: bool,
    /// Its files' last runs, from the profiles.
    files: BTreeMap<String, FileRun>,
    /// The cores one of its children keeps busy, from its runs and files
    /// (`corpus::child_cores`, mitcad#4839); 1 for a test that is not a
    /// corpus test.
    child_cores: f64,
    /// Variables for its ctest: a planned corpus test's children at once
    /// and their memory limit (`plan_corpus`).
    env: Vec<(String, String)>,
    /// The cluster node it ran on when that node was lost (mitcad#2843): it
    /// runs again, alone on an idle node, or here (mitcad#2870).
    lost: Option<String>,
    /// How many of its nodes were lost: after two it runs here.
    losses: u32,
    /// How many times its ssh was cut while its node still answered
    /// (`cut_keeps_node`, mitcad#3451).
    cuts: u32,
    /// Its work runs beside the run (`--built-beside`, mitcad#2886):
    /// predicted light, its runs not recorded in its profile.
    built_beside: bool,
    /// A crate's test (mitcad#2906, `crates`): its cargo test build (the
    /// fixture's setup) and its package; it may start once that build has
    /// linked the package's test binaries.
    crate_run: Option<(usize, String)>,
    /// A crate's test that may start before the caller's build step has
    /// passed (`--build-gate`, mitcad#2964, `gate::early`): its crate does
    /// not link the C++ bridge and none of its variables names the build
    /// folder. It still waits for its crate's test binaries.
    early: bool,
}

/// A test's first attempt that went over its time limit (W-133): the attempt's
/// mean load, and its outcome, which is the test's when it does not run again.
struct TimedOut {
    load: f64,
    outcome: Outcome,
    /// It waits for what the first such reruns tell (`LateReruns`).
    held: bool,
}

/// The run's reruns after a time limit (W-144): `TIMEOUT_RERUNS` first, and the
/// others only once one of those has ended in its time.
#[derive(Clone, Copy, Debug, Default)]
struct LateReruns {
    /// The first ones: how many there are, and of how many the result is
    /// known.
    first: usize,
    known: usize,
    /// One of them ended by itself, passed or failed.
    ended: bool,
}

/// What a test that went over its time limit does next (`LateReruns::next`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Again {
    Now,
    Held,
    Never,
}

impl LateReruns {
    fn next(&mut self) -> Again {
        if self.first < TIMEOUT_RERUNS {
            self.first += 1;
            Again::Now
        } else if self.over() {
            Again::Never
        } else {
            Again::Held
        }
    }

    /// One of the reruns has its result, None when it did not run.
    fn result(&mut self, kind: Option<ResultKind>) {
        self.known += 1;
        self.ended |= matches!(
            kind,
            Some(ResultKind::Passed | ResultKind::Skipped | ResultKind::Failed)
        );
    }

    /// The first ones have all been run and none ended in its time.
    fn over(&self) -> bool {
        !self.ended && self.known >= TIMEOUT_RERUNS
    }
}

impl Test {
    fn waiting(&self) -> bool {
        matches!(self.state, State::Waiting)
    }

    fn running(&self) -> bool {
        matches!(self.state, State::Running(_))
    }

    fn done(&self) -> bool {
        matches!(self.state, State::Done)
    }

    fn candidate(&self) -> Candidate<'_> {
        let mut prediction = self.prediction;
        if let State::Running(active) = &self.state {
            // A sampled live tree larger than its prediction already uses
            // that room. Do not admit another test on the old estimate.
            prediction.memory = prediction.memory.max(active.process.current().unwrap_or(0));
        }
        Candidate {
            prediction,
            rank: self.rank,
            score: self.score,
            lane: self.lane,
            sensitive: self.sensitive,
            ui: self.ui,
            ui_room: self.ui_room,
            alone: self.alone(),
            serial: self.def.serial_across(),
            locks: &self.def.resource_locks,
        }
    }

    /// Runs alone on its host: RUN_SERIAL as ctest reports it (across all
    /// the hosts, `Candidate::serial`, but a timed test's only on its own
    /// host, `TestDef::timed`, mitcad#2953), or a rerun after its memory limit
    /// or after failing beside other UI entries or after its time limit
    /// (W-144), or after its node was lost while it runs on another node
    /// (mitcad#2870).
    fn alone(&self) -> bool {
        let on_node = self.host().is_some_and(|host| host > 0);
        self.def.run_serial
            || self.rerun.is_some()
            || self.again.is_some()
            || self.timed_out.is_some()
            || (self.lost.is_some() && on_node)
    }

    /// Whether it is a rerun (`cluster::Movable::rerun`, mitcad#2870).
    fn is_rerun(&self) -> bool {
        self.rerun.is_some()
            || self.again.is_some()
            || self.timed_out.is_some()
            || self.lost.is_some()
    }

    /// What decides whether it may run on a cluster node (`cluster::may_leave`).
    fn movable(&self) -> Movable {
        let lost_twice = self.losses >= 2;
        Movable {
            // Back from a node left out: an idle node, else here
            // (mitcad#3517).
            node_lost: self.lost.is_some(),
            ..cluster::movable(
                &self.prediction,
                self.def.serial_across(),
                self.def.keeps_here(),
                lost_twice,
                self.is_rerun(),
            )
        }
    }

    /// The host it runs on (0 here), None while it does not run.
    fn host(&self) -> Option<usize> {
        match &self.state {
            State::Running(active) => Some(active.host),
            _ => None,
        }
    }

    /// Its outcome with what every kind of end shares; `at`: the start
    /// and end, seconds from the run's start.
    fn base_outcome(&self, kind: ResultKind, at: f64) -> Outcome {
        Outcome {
            name: self.def.name.clone(),
            kind,
            first: self.first,
            start: at,
            end: at,
            predicted_wall: self.predicted.wall,
            predicted_memory: self.predicted.memory,
            predicted_cores: self.predicted.cores,
            // Out of the lane while it ran again after its time limit.
            lane: self.lane || self.timed_out.as_ref().is_some_and(|t| t.outcome.lane),
            before: self.before.clone(),
            over_time: self.timed_out.is_some(),
            alone: self.alone(),
            locks: self.def.resource_locks.clone(),
            ..Outcome::default()
        }
    }
}

/// Plans the corpus tests' children from their files' history
/// (`corpus::allocate`, mitcad#832): each corpus test with recorded files
/// gets its children at once and their memory limit as variables, and the
/// prediction and the memory limit of a test running that many. The corpus
/// tests without such a history keep their caller's settings and
/// predictions, which are kept out of the room the planned ones share.
/// `floor`: the caller's limit per child; `ceiling`: the most a limit is.
/// `per_test`: the room one test's children must fit in, the smallest
/// node's when the tests wait for nodes (`--node-only`, mitcad#4802,
/// `corpus::fit_children`). Each child counts the cores its test's
/// children kept busy (`corpus::child_cores`, mitcad#4839), in the
/// children's share of the cores and in the test's predicted cores, which
/// it books on its host (`schedule::books_cpu`).
fn plan_corpus(
    tests: &mut [Test],
    room: Room,
    per_test: Option<Room>,
    margin: f64,
    factor: f64,
    floor: u64,
    ceiling: u64,
) {
    // Each with its files now (mitcad#4852): a dealt part's by the keys it
    // names (`corpus::dealt`, over the dealt parts' newest runs), else by
    // its newest runs (`corpus::current`), not every file its older deals
    // gave it.
    let pool = corpus::newest(
        tests
            .iter()
            .filter(|t| t.corpus && corpus::declared_keys(&t.def.environment).is_some())
            .map(|t| &t.files),
    );
    let mut planned: Vec<(usize, Demand, Vec<u64>)> = Vec::new();
    let mut reserved_cores = 0.0_f64;
    let mut reserved_memory = 0_u64;
    for (i, t) in tests.iter().enumerate() {
        if !t.corpus {
            continue;
        }
        let declared = corpus::declared_count(&t.def.environment);
        let files = corpus::declared_keys(&t.def.environment)
            .and_then(|keys| corpus::dealt(&keys, &pool))
            .unwrap_or_else(|| corpus::current(&t.files, declared));
        match corpus::demand_of(&files, declared) {
            Some(demand) => planned.push((
                i,
                demand.with_child_cores(t.child_cores),
                corpus::peaks(&files),
            )),
            None => {
                reserved_cores += t.prediction.cores;
                reserved_memory = reserved_memory.saturating_add(t.prediction.memory);
            }
        }
    }
    if planned.is_empty() {
        return;
    }
    let demands: Vec<Demand> = planned.iter().map(|(_, demand, _)| *demand).collect();
    let child_memory: Vec<u64> = demands.iter().map(|d| d.child_memory(margin)).collect();
    let shared = Room {
        cores: room.cores.saturating_sub(reserved_cores.ceil() as usize),
        memory: room.memory.saturating_sub(reserved_memory),
    };
    let children = corpus::allocate(&demands, &child_memory, shared);
    for ((i, demand, peaks), count) in planned.iter().zip(&children) {
        // Its children at once take its largest files' peaks, each once
        // (mitcad#4852, `corpus::children_memory`); each child's limit
        // stays its largest file's, which any of them may import.
        let count = per_test.map_or(*count, |one| {
            corpus::fit_children(*count, peaks, margin, demand.child_cores, one)
        });
        let limit = demand.child_limit(factor, floor, ceiling);
        let raw = corpus::PARENT_MEMORY
            + peaks
                .iter()
                .take(count.max(1))
                .fold(0_u64, |sum, &peak| sum.saturating_add(peak));
        let prediction = Prediction {
            wall: demand.wall(count),
            cores: count as f64 * demand.child_cores,
            memory: corpus::children_memory(peaks, count, margin),
            memory_raw: raw,
            known: true,
        };
        let t = &mut tests[*i];
        t.prediction = prediction;
        t.predicted = prediction;
        // Its history ran other numbers of children: its limit follows the
        // children it has now.
        t.limit_facts.peak_p90 = raw;
        t.limit_facts.kind_memory = raw;
        t.limit_facts.spread = 1.0;
        t.env = vec![
            (corpus::JOBS.to_owned(), count.to_string()),
            (
                corpus::MEMORY.to_owned(),
                format!("{}M", limit.div_ceil(1 << 20)),
            ),
        ];
    }
}

/// The free budget (`--memory-budget free`, mitcad#872): its cap and
/// reserve, and what it was over the run, for the report.
#[derive(Clone, Copy, Debug)]
struct Free {
    /// The most it is: `options::FREE_CAP` of the memory (the lowest
    /// cgroup limit above the runner where lower).
    cap: u64,
    /// The memory left to the rest of the machine.
    reserve: u64,
    /// At the start, the lowest and the highest at a decision.
    first: u64,
    lowest: u64,
    highest: u64,
}

impl Free {
    fn note(&mut self, budget: u64) {
        self.lowest = self.lowest.min(budget);
        self.highest = self.highest.max(budget);
    }

    /// The line of the report and of the run's first lines.
    fn line(&self, mean: Option<u64>) -> String {
        let mut line = format!(
            "Memory budget from the free memory: the memory available less a reserve of {}, read again before each test starts, at most {}; {} at the start",
            report::size(self.reserve),
            report::size(self.cap),
            report::size(self.first)
        );
        if let Some(mean) = mean {
            line.push_str(&format!(
                ", {} - {} over the run (mean {})",
                report::size(self.lowest),
                report::size(self.highest),
                report::size(mean)
            ));
        }
        line
    }
}

/// The machine over the run, weighted by the time between samples.
#[derive(Default)]
struct Samples {
    last: Option<Instant>,
    time: f64,
    load: f64,
    memory_time: f64,
    memory_used: f64,
    /// The free budget times the time (`Free`).
    budget_time: f64,
    budget_sum: f64,
}

pub struct Runner<'o> {
    o: &'o Options,
    build: String,
    tests: Vec<Test>,
    limits: Limits,
    jobs: usize,
    /// The bound of the UI entries at once (`concurrency::bound`); None:
    /// the scheduler holds UI entries to no cap or room and reruns none.
    ui_bound: Option<usize>,
    /// The machine's cap (`concurrency::machine_cap`; None without a
    /// bound): the scheduler's `Limits::ui_max` and the report's.
    ui_cap: Option<usize>,
    ceiling: u64,
    /// The budget's basis came from MITCAD_TEST_MEMORY (not re-read).
    fixed_basis: bool,
    /// The free budget, read again at each decision (`--memory-budget
    /// free`); None: `limits.budget` stays as given.
    free: Option<Free>,
    cgroup: bool,
    machine: Machine,
    out: PathBuf,
    logs: PathBuf,
    status: PathBuf,
    profiles: Option<PathBuf>,
    started: Instant,
    sampler: sys::CpuSampler,
    load: f64,
    seq: u64,
    finished: usize,
    records: Vec<(String, profile::Run)>,
    saved: usize,
    /// The corpus tests' file runs (`corpus`), and how many are saved.
    file_records: Vec<(String, Vec<(String, FileRun)>)>,
    saved_files: usize,
    changes: Vec<(String, String)>,
    samples: Samples,
    stop: Option<String>,
    skipped: Vec<String>,
    /// A release gate's run: the geometry tests left out by their
    /// fingerprints, and those whose passes are kept (`fingerprint`).
    release: Option<fingerprint::Plan>,
    /// The tests whose first claim on memory held others back
    /// (`schedule::claimant`, mitcad#2177), and since when (seconds from
    /// the run's start).
    claims: BTreeMap<usize, f64>,
    /// The time scale of a slower machine: this run's and the one the
    /// build's timeouts carry (`time_scale`, mitcad#2683).
    time_scale: TimeScale,
    /// The cluster nodes that take tests beside this machine (mitcad#2843);
    /// None while its switch is off (the run is as without nodes).
    cluster: Option<Cluster>,
    /// The old placement, this machine first (`cluster::local_first`,
    /// mitcad#2870).
    local_first: bool,
    /// The working folder the nodes run their tests in.
    cwd: PathBuf,
    /// The cluster's test queue (mitcad#2906) when it answered at the
    /// start, and the run's line on its placement through it.
    queue: Option<Link>,
    queue_note: Option<String>,
    /// While it does not answer (mitcad#7521): when to ask it again, and
    /// how long to wait after that try.
    queue_again: Option<(Instant, Duration)>,
    /// The crates' tests by crate (mitcad#2906): each cargo test build's
    /// watch of its messages (by the build test), the tables of the
    /// packages it has linked, and the run's line on it.
    watches: BTreeMap<usize, Watch>,
    tables: BTreeMap<usize, BTreeMap<String, PathBuf>>,
    /// The packages each build's messages name complete whose binaries
    /// this machine does not see yet (mitcad#3021): their tests wait.
    held: BTreeMap<usize, BTreeSet<String>>,
    /// The cargo test builds that did not pass and whose messages were read
    /// once more after that (`last_look`).
    looked: BTreeSet<usize>,
    crates_note: Option<String>,
    /// The caller's build step beside the run (`--build-gate`,
    /// mitcad#2964): its state at the last look (`Gate::Open` without the
    /// option), and whether its failure has stopped the run.
    gate: Gate,
    gate_failed: bool,
    /// The caller's crates' test build beside the run still builds
    /// (`--built-beside-phase`, mitcad#3025, `gate::beside_read`): the
    /// tests named `--built-beside` wait until it has ended, so that the
    /// same build never runs twice at once.
    beside_held: bool,
    /// Since when (seconds from the run's start) nothing of the run runs
    /// while a test that waits for an empty host is ready (`last_left`,
    /// mitcad#5652); None while that is not so.
    last_since: Option<f64>,
    /// The tests this run has run again on a calm host (`CALM_RERUNS`), and
    /// since when (seconds from the run's start) only those are left
    /// (`calm_reruns_over`, mitcad#7480).
    calm_reruns: usize,
    /// The tests it runs again after their time limit, and whether those left
    /// start here now, as no host with nothing on it came for them
    /// (`TIMEOUT_RERUN_WAIT`).
    late_reruns: LateReruns,
    late_here: bool,
    calm_since: Option<f64>,
}

/// The folder a cargo test build of the run writes its messages into
/// (`crates::MESSAGES`).
fn messages_dir(out: &Path, name: &str) -> PathBuf {
    out.join("cargo").join(file_name(name))
}

/// The crates' tests by crate (mitcad#2906, `crates`): each crate test's
/// build test and package, where its build is in the run and the
/// workspace's metadata names the package's test targets; a watch of each
/// such build's messages (its own folder in the run's output, and the
/// folders of the builds beside the run, `--cargo-messages`); and the
/// run's line on it.
fn crate_watches(
    o: &Options,
    tests: &mut [Test],
    out: &Path,
) -> (BTreeMap<usize, Watch>, Option<String>) {
    let scripts: Vec<Option<Script>> = tests
        .iter()
        .map(|t| crates::script(&t.def.command))
        .collect();
    let mut watches: BTreeMap<usize, Watch> = BTreeMap::new();
    let mut metadata: Option<Result<crates::Workspace, String>> = None;
    let mut early = 0;
    let mut packages = BTreeSet::new();
    // The build folder's spellings, for the variables that name it
    // (`gate::early`, mitcad#2964).
    let mut builds = vec![o.build.to_string_lossy().into_owned()];
    if let Ok(real) = fs::canonicalize(&o.build) {
        builds.push(real.to_string_lossy().into_owned());
    }
    let mut before_build = 0;
    for (i, script) in scripts.iter().enumerate() {
        let Some(Script::Run { list, package }) = script else {
            continue;
        };
        let build =
            tests[i].setups.iter().copied().find(
                |&b| matches!(&scripts[b], Some(Script::Build { list: of, .. }) if of == list),
            );
        let Some(b) = build else {
            continue;
        };
        let Some(Script::Build {
            profile,
            cargo,
            manifest,
            ..
        }) = &scripts[b]
        else {
            continue;
        };
        if let std::collections::btree_map::Entry::Vacant(slot) = watches.entry(b) {
            let expected = metadata
                .get_or_insert_with(|| crates::metadata(cargo.as_deref(), manifest.as_deref()));
            let Ok(expected) = expected else {
                continue;
            };
            let mut watch = Watch::new(profile, expected.targets.clone());
            let file = format!("{profile}.json");
            // The run's own build's file, emptied now: what an earlier run
            // left there is not this run's build (mitcad#3021).
            watch.follow_fresh(messages_dir(out, &tests[b].def.name).join(&file));
            for dir in &o.cargo_messages {
                watch.follow(dir.join(&file));
            }
            slot.insert(watch);
        }
        if watches[&b].knows(package) {
            tests[i].crate_run = Some((b, package.clone()));
            early += 1;
            packages.insert(package.clone());
            if let Some(Ok(workspace)) = &metadata {
                let environment = &tests[i].def.environment;
                tests[i].early = gate::early(package, &workspace.bridged, environment, &builds);
                before_build += usize::from(tests[i].early);
            }
        }
    }
    let note = match &metadata {
        None => None,
        Some(Err(e)) => Some(format!(
            "Crates' tests: each waits for the whole cargo test build ({e})"
        )),
        Some(Ok(_)) => {
            let mut line = format!(
                "Crates' tests by crate: {early} tests of {} crates start as soon as their crate's test binaries are linked (mitcad#2906)",
                packages.len()
            );
            // The caller's build step beside the run (mitcad#2964).
            if o.build_gate.is_some() {
                line.push_str(&format!(
                    "; {before_build} of them may start before the build step beside the run has passed, the other tests wait for it (mitcad#2964)"
                ));
            }
            Some(line)
        }
    };
    (watches, note)
}

/// ctest's listing of the build tree's tests (`--show-only=json-v1`) with
/// the selection's arguments.
fn ctest_listing(o: &Options, select: &[String]) -> Result<String, String> {
    let mut command = Command::new(&o.ctest);
    command
        .arg("--test-dir")
        .arg(&o.build)
        .arg("--show-only=json-v1")
        .args(select);
    if let Some(config) = &o.config {
        command.arg("-C").arg(config);
    }
    let output = command
        .output()
        .map_err(|e| format!("cannot run {}: {e}", o.ctest))?;
    if !output.status.success() {
        let errors = String::from_utf8_lossy(&output.stderr);
        return Err(format!("{} --show-only failed: {}", o.ctest, errors.trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The tests of the build tree as ctest selects them; with `--tests-from`
/// only those the list names and their fixtures' tests (mitcad#2579: the
/// names go through a file, never as one `-R` expression, which ctest
/// refuses past its size); the `extra-slow` tests only on request.
fn list_tests(o: &Options) -> Result<Vec<TestDef>, String> {
    let mut defs = ctest::parse_tests(&ctest_listing(o, &o.select)?)?;
    // Here, not by ctest's own --exclude-from-file (CMake 3.29): a cluster
    // node's ctest may be older.
    if let Some(path) = &o.exclude_from {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("cannot read the names to leave out {}: {e}", path.display()))?;
        defs = ctest::leave_out(defs, &ctest::read_names(&text));
    }
    let defs = select_named_from(o, defs)?;
    // The extra-slow tests (mitcad#5264): left out unless asked for, also
    // when a list names them, and said so in one line; never counted as
    // tests that did not run.
    let named = o.tests_from.is_some() && !defs.is_empty();
    let (defs, left_out) = ctest::split_extra_slow(defs, o.extra_slow);
    if let Some(note) = ctest::extra_slow_note(&left_out) {
        println!("testrun: {note}");
    }
    let label = ctest::EXTRA_SLOW_LABEL;
    if named && defs.is_empty() {
        // A list to run that runs none: an error, never a run that passes.
        return Err(if left_out.is_empty() {
            format!("no test of the test list is labelled {label} (--only-extra-slow)")
        } else {
            format!(
                "every test of the test list is labelled {label} and left out (--extra-slow runs them)"
            )
        });
    }
    if o.extra_slow == ctest::ExtraSlow::Only && defs.is_empty() {
        println!("testrun: no test of the selection is labelled {label}");
    }
    Ok(defs)
}

/// With `--tests-from`, the tests of the listing that the list names and
/// their fixtures' tests; without it the listing as it is.
fn select_named_from(o: &Options, defs: Vec<TestDef>) -> Result<Vec<TestDef>, String> {
    let Some(path) = &o.tests_from else {
        return Ok(defs);
    };
    let text = fs::read_to_string(path)
        .map_err(|e| format!("cannot read the test list {}: {e}", path.display()))?;
    let names = ctest::read_names(&text);
    let named =
        ctest::select_named(defs, &names).map_err(|e| format!("{e} ({})", path.display()))?;
    if !named.missing.is_empty() {
        let shown: Vec<&str> = named.missing.iter().take(10).map(String::as_str).collect();
        let more = named.missing.len() - shown.len();
        let rest = if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        };
        eprintln!(
            "testrun: {} of the list's tests are not in the build tree's selection: {}{rest}",
            named.missing.len(),
            shown.join(", ")
        );
    }
    println!(
        "testrun: {} tests from the list {} (with their fixtures' tests)",
        named.tests.len(),
        path.display()
    );
    Ok(named.tests)
}

/// A release gate's run (`--release-passed`, mitcad#1822): which of the
/// selected geometry tests passed with their fingerprints in an earlier
/// release gate of this platform. The fingerprints come from the whole
/// build's listing (not the selection), so that a selection does not
/// change them; without them every geometry test runs.
fn release_plan(o: &Options, base: &Path, selected: &[TestDef]) -> fingerprint::Plan {
    let platform = concurrency::PLATFORM;
    let store = fingerprint::Store::new(base, platform);
    let release = o.release_tag.clone().unwrap_or_default();
    let names: Vec<&str> = selected
        .iter()
        .filter(|def| fingerprint::candidate(def))
        .map(|def| def.name.as_str())
        .collect();
    let loaded = ctest_listing(o, &[])
        .and_then(|listing| fingerprint::Fingerprints::load(&o.build, &listing));
    let (fingerprints, note): (Vec<(String, Option<String>)>, Option<String>) = match loaded {
        Ok(mut found) => {
            let note = found.note();
            let each = names
                .iter()
                .map(|&name| (name.to_owned(), found.fingerprint(name)))
                .collect();
            (each, note)
        }
        Err(e) => {
            let each = names.iter().map(|&name| (name.to_owned(), None)).collect();
            let group = fingerprint::GROUP;
            (
                each,
                Some(format!("no fingerprints ({e}): every {group} test runs")),
            )
        }
    };
    fingerprint::decide(
        &store,
        platform,
        &release,
        &fingerprints,
        o.all_geometry,
        note,
    )
}

impl<'o> Runner<'o> {
    /// Lists and predicts the tests.
    pub fn prepare(o: &'o Options) -> Result<Runner<'o>, String> {
        let time_scale = TimeScale::read(&o.build)?;
        let defs = list_tests(o)?;
        let mut skipped = Vec::new();
        let mut selected = Vec::new();
        for def in defs {
            if def.disabled || !def.available {
                skipped.push(def.name);
            } else {
                selected.push(def);
            }
        }
        // A list of tests to run whose tests are all disabled or have no
        // command here runs none: an error, never a run that passes.
        if o.tests_from.is_some() && selected.is_empty() {
            return Err(format!(
                "none of the {} tests of the test list can run here (disabled or without a command)",
                skipped.len()
            ));
        }
        // A release gate's run leaves out the geometry tests that passed
        // with their fingerprints in an earlier release gate (mitcad#1822).
        let release = o
            .release_passed
            .as_deref()
            .map(|base| release_plan(o, base, &selected));
        if let Some(plan) = &release {
            selected.retain(|def| !plan.skips(&def.name));
        }
        let cores = thread::available_parallelism().map_or(1, |n| n.get());
        let variable = options::memory_variable();
        let fixed_basis = variable.is_some();
        let physical = sys::physical_memory();
        let memory = options::budget_basis(variable, physical, sys::commit_limit());
        let machine = Machine { cores, memory };
        let profiles_path = o.profiles.clone().or_else(profile::default_path);
        let mut profiles = match &profiles_path {
            Some(path) => profile::load(path).unwrap_or_else(|e| {
                eprintln!("testrun: {e}; starting without profiles");
                Profiles::default()
            }),
            None => Profiles::default(),
        };
        // The selected tests' newer histories of a second profile file
        // (`--profiles-also`, mitcad#4759): the corpus run on a node predicts
        // its tests and sets its children's limits by this machine's
        // newest runs too. Only read: the run records into `--profiles`.
        if let Some(path) = &o.profiles_also {
            match profile::load(path) {
                Ok(also) => {
                    let mut fresher = 0;
                    for def in &selected {
                        let Some(theirs) = also.tests.get(&def.name) else {
                            continue;
                        };
                        let own = profiles.tests.entry(def.name.clone()).or_default();
                        let before = own.clone();
                        profile::fresher(own, theirs);
                        if *own != before {
                            fresher += 1;
                        }
                    }
                    if fresher > 0 {
                        println!(
                            "testrun: {fresher} tests with newer runs or files in {} (mitcad#4759)",
                            path.display()
                        );
                    }
                }
                Err(e) => eprintln!("testrun: {e}; the tests by --profiles alone"),
            }
        }
        let defaults = Defaults {
            wall: o.default_wall,
            cores: o.default_cores,
            memory: o.default_memory,
            margin: o.margin,
        };
        let scheduling = o.mode == Mode::Schedule;
        // The bound of the UI entries at once; without one no cap or room
        // is applied (a machine opts in, `concurrency`).
        let ui_jobs = std::env::var("MITCAD_UI_JOBS").ok();
        let ui_bound = concurrency::bound(o.ui_max, ui_jobs.as_deref());
        let (before, setups) = link(&selected);
        // Each test's own prediction (a guess by its kind without history),
        // then the guesses replaced by the median of known siblings, at
        // least the peak the test declares.
        let own: Vec<Prediction> = selected
            .iter()
            .map(|def| {
                let runs = profiles
                    .tests
                    .get(&def.name)
                    .map_or(&[][..], |p| &p.runs[..]);
                let kind = profile::kind_of(&def.name, &def.labels);
                let guess = profile::kind_defaults(kind, &defaults);
                profile::predict(runs, def.processors, &guess)
            })
            .collect();
        let predictions: Vec<Prediction> = siblings(&selected)
            .iter()
            .enumerate()
            .map(|(i, group)| {
                let theirs: Vec<Prediction> = group.iter().map(|&j| own[j]).collect();
                let declared = profile::declared_peak(&selected[i].environment);
                profile::with_declared_peak(profile::borrow(own[i], &theirs), declared)
            })
            .collect();
        let known = own.iter().filter(|p| p.known).count();
        let total = own.len();
        let mut tests = Vec::new();
        let rows = selected
            .into_iter()
            .zip(before)
            .zip(setups)
            .zip(predictions);
        for ((((def, before), setups), prediction), own) in rows.zip(own) {
            let prediction = crate::macos_policy::prediction(&def, prediction);
            // The caller runs its work beside the run (check-all's crates'
            // test build started with the build step, mitcad#2886).
            let built_beside = o.built_beside.contains(&def.name);
            let prediction = if built_beside {
                profile::built_beside(prediction)
            } else {
                prediction
            };
            let history = profiles.tests.get(&def.name).cloned().unwrap_or_default();
            let harness = crate::macos_policy::labelled(&def, crate::macos_policy::HARNESS_LABEL);
            let headless = crate::macos_policy::labelled(&def, crate::macos_policy::HEADLESS_LABEL);
            let seeded = !harness
                && !headless
                && o.sensitive.iter().any(|p| ctest::glob_match(p, &def.name));
            let score = history.failure_score;
            let passed_before = history.all_runs().any(|r| r.result == ResultKind::Passed);
            let kind = profile::kind_of(&def.name, &def.labels);
            let guess = profile::kind_defaults(kind, &defaults).memory;
            let declared = profile::declared_peak(&def.environment);
            let limit_facts = LimitFacts {
                peak_p90: if own.known { own.memory_raw } else { 0 },
                spread: profile::peak_spread(&history.runs),
                kind_memory: guess.max(declared.unwrap_or(0)),
                serial: def.run_serial,
                rerun: false,
            };
            tests.push(Test {
                prediction,
                predicted: prediction,
                rank: prediction.wall,
                score,
                lane: schedule::in_lane(scheduling, score, o.lane_score),
                // A corpus test's history marks no timing sensitivity
                // (`profile::keeps_timing_mark`, mitcad#5631).
                sensitive: (!harness
                    && !headless
                    && profile::keeps_timing_mark(kind)
                    && history.sensitive)
                    || seeded
                    || def.timed(),
                ui: kind == profile::Kind::Ui && !headless,
                ui_room: concurrency::scheduled_room(history.ui_room, ui_bound),
                again: None,
                learns_load: !harness
                    && !headless
                    && profile::keeps_timing_mark(kind)
                    && !seeded
                    && !def.timed()
                    && !built_beside
                    && passed_before,
                failed_at: None,
                calm_rerun: false,
                timed_out: None,
                limit_facts,
                before,
                setups,
                state: State::Waiting,
                rerun: None,
                first: None,
                outcome: None,
                corpus: kind == profile::Kind::Corpus,
                files: history.files.clone(),
                // Each run by its own children's seconds (mitcad#7462), else
                // over its files now (mitcad#4852): a dealt part's runs' CPU
                // time over every file it ever ran read as one core.
                child_cores: if kind == profile::Kind::Corpus {
                    let declared = corpus::declared_count(&def.environment);
                    corpus::child_cores(&history.runs, &corpus::current(&history.files, declared))
                } else {
                    1.0
                },
                env: Vec::new(),
                lost: None,
                losses: 0,
                cuts: 0,
                built_beside,
                crate_run: None,
                early: false,
                def,
            });
        }
        // The tests related to the changed files join the lane (changed.rs).
        if let Some(list) = &o.changed {
            let defs: Vec<&TestDef> = tests.iter().map(|t| &t.def).collect();
            let related = changed::related_tests(list, &o.build, &defs)?;
            println!("{}", related.summary());
            for &i in &related.tests {
                tests[i].score += changed::CHANGE_SCORE;
                tests[i].lane = scheduling;
            }
        }
        let mut budget = o.memory_budget.bytes(memory);
        // The free budget starts at what the machine has free now; the
        // corpus tests' children are planned within it.
        let free = (o.memory_budget == Budget::Free).then(|| {
            let reserve = o
                .memory_reserve
                .unwrap_or_else(|| options::default_reserve(memory));
            let first = schedule::free_budget(budget, 0, 0, sys::available_memory(), reserve);
            Free {
                cap: budget,
                reserve,
                first,
                lowest: first,
                highest: first,
            }
        });
        if let Some(free) = &free {
            budget = free.first;
        }
        let ceiling = (memory as f64 * 0.95) as u64;
        let out = o.out.clone().unwrap_or_else(|| o.build.join("testrun"));
        let logs = out.join("logs");
        // The cluster nodes, in a scheduled run while the cluster's switch
        // is on (mitcad#2843); a dry run asks none. Before the corpus plan:
        // a run whose tests wait for nodes (`--node-only`) plans them within
        // the smallest node's room (mitcad#4802).
        let cluster = cluster::folder(o.cluster.as_deref())
            .filter(|_| scheduling && !o.dry_run && !o.no_cluster)
            .and_then(|dir| Cluster::start(&dir, &o.ctest, &out, o.node_reserve, &o.no_nodes));
        // The corpus tests' children at once from their files' history.
        if o.corpus_children {
            let floor = std::env::var(corpus::MEMORY)
                .ok()
                .and_then(|text| options::parse_size(&text).ok())
                .filter(|&bytes| bytes > 0)
                .unwrap_or(corpus::DEFAULT_CHILD_LIMIT);
            let room = Room {
                cores,
                memory: budget,
            };
            let per_test = o.node_only.and(cluster.as_ref()).and_then(|c| {
                let readings: Vec<cluster::Reading> = c
                    .nodes
                    .iter()
                    .filter(|n| n.up())
                    .filter_map(|n| n.reading().map(|(_, r)| r))
                    .collect();
                cluster::smallest_room(&readings, c.reserve)
            });
            plan_corpus(
                &mut tests,
                room,
                per_test,
                o.margin,
                o.limit_factor,
                floor,
                ceiling,
            );
        }
        // Longest first counts the chains waiting behind a test.
        let walls: Vec<f64> = tests.iter().map(|t| t.prediction.wall).collect();
        let mut successors = vec![Vec::new(); tests.len()];
        for (i, t) in tests.iter().enumerate() {
            for &b in &t.before {
                successors[b].push(i);
            }
        }
        for (t, rank) in tests.iter_mut().zip(schedule::ranks(&walls, &successors)) {
            t.rank = rank;
        }
        let ui_cap = concurrency::machine_cap(ui_bound);
        let limits = Limits {
            budget,
            cores: cores as f64,
            cpu_gate: o.cpu_gate,
            sensitive_load: o.sensitive_load,
            sensitive_max: o.sensitive_max,
            ui_max: concurrency::scheduled_cap(ui_cap),
            lane_share: o.lane_share,
            max_parallel: o
                .jobs
                .unwrap_or(options::default_jobs(cores, true, known, total)),
            pair_window: 0.6,
            pair_weight: 0.5,
            memory_floor: o.memory_floor,
            full_cores: crate::processor::whole_cores_here(cores),
            // mitcad#4906: here the long entries only keep a whole core
            // (`schedule::LONG_WALL`); the nodes' from the cluster folder.
            whole_core_from: 0.0,
            tests_set: None,
            gate_set: None,
        };
        let cwd = std::env::current_dir().unwrap_or_default();
        // The crates' tests by crate (mitcad#2906): a dry run asks no cargo.
        let (watches, crates_note) = if o.dry_run {
            (BTreeMap::new(), None)
        } else {
            crate_watches(o, &mut tests, &out)
        };
        // The cluster's test queue (mitcad#2906): a scheduled run that asks
        // for it, as the client named by its output folder within its check
        // (the caller's, else the build tree).
        let (queue, queue_note) = if scheduling && o.queue && !o.no_queue && !o.dry_run {
            let client = out
                .file_name()
                .map_or_else(|| "run".to_owned(), |n| n.to_string_lossy().into_owned());
            let check = fs::canonicalize(&o.build)
                .unwrap_or_else(|_| o.build.clone())
                .to_string_lossy()
                .into_owned();
            match Link::open(o, &client, &check) {
                // A queue that does not keep node-only entries (its program
                // older than mitcad#4759) would read this run's as plain
                // ones and start them here: the run places its own tests by
                // the nodes' readings then, as without a queue (mitcad#4802).
                // The same for a run with tests labelled node-only
                // (mitcad#5268).
                Ok(link)
                    if (o.node_only.is_some() || tests.iter().any(|t| t.def.node_only()))
                        && !link.keeps(queue::NODE_ONLY) =>
                {
                    let why = if o.node_only.is_some() {
                        "--node-only"
                    } else {
                        "its tests labelled node-only"
                    };
                    (
                        None,
                        Some(format!(
                            "Placement: the cluster's test queue keeps no node-only entries (its program is older than mitcad#4759); this run places its own tests ({why})"
                        )),
                    )
                }
                Ok(link) => {
                    let mut line = link.line();
                    // The run's tests wait for nodes (mitcad#4802), the
                    // long ones over the whole run (mitcad#4897).
                    if let Some(seconds) = o.node_only {
                        let long = cluster::NODE_WALL;
                        line.push_str(&format!(
                            "; its tests only on nodes for its first {seconds} s (--node-only), those predicted {long:.0} s or more over the whole run, each within the smallest node's room"
                        ));
                    }
                    (Some(link), Some(line))
                }
                Err(e) => (
                    None,
                    Some(format!(
                        "Placement: the cluster's test queue does not answer ({e}); this run places its own tests"
                    )),
                ),
            }
        } else {
            (None, None)
        };
        Ok(Runner {
            o,
            build: o.build.to_string_lossy().into_owned(),
            tests,
            limits,
            jobs: o
                .jobs
                .unwrap_or(options::default_jobs(cores, false, known, total)),
            ui_bound,
            ui_cap,
            ceiling,
            fixed_basis,
            free,
            cgroup: o.cgroups && sys::cgroups_available(),
            machine,
            status: out.join("status.txt"),
            out,
            logs,
            profiles: profiles_path,
            started: Instant::now(),
            sampler: sys::CpuSampler::start(),
            load: 0.0,
            seq: 0,
            finished: 0,
            records: Vec::new(),
            saved: 0,
            file_records: Vec::new(),
            saved_files: 0,
            changes: Vec::new(),
            samples: Samples::default(),
            stop: None,
            skipped,
            release,
            claims: BTreeMap::new(),
            time_scale,
            cluster,
            local_first: cluster::local_first(o.local_first),
            cwd,
            queue,
            queue_note,
            queue_again: None,
            watches,
            tables: BTreeMap::new(),
            held: BTreeMap::new(),
            looked: BTreeSet::new(),
            crates_note,
            // Held until the first look at the state file (`watch_gate`,
            // the run's first tick, before any test starts).
            gate: if o.build_gate.is_some() {
                Gate::Held
            } else {
                Gate::Open
            },
            gate_failed: false,
            // Held until the first look at its state file (`watch_beside`,
            // the run's first tick, before any test starts).
            beside_held: o.built_beside_phase.is_some(),
            last_since: None,
            calm_reruns: 0,
            late_reruns: LateReruns::default(),
            late_here: false,
            calm_since: None,
        })
    }

    fn mode_name(&self) -> &'static str {
        match self.o.mode {
            Mode::Measure => "measure",
            Mode::Schedule => "schedule",
        }
    }

    /// `--memory-need` (mitcad#4759): what the selected tests need on one
    /// host to end as early as with all of them at once
    /// (`step_node::need`, by their predictions), with the runner's own
    /// process (`step_node::RUNNER_MEMORY`): a line of what it is from, then
    /// the bytes alone on the last line, which the check script reads as the
    /// corpus step's claim on a node.
    pub fn memory_need(&self) -> String {
        let tests: Vec<(u64, f64)> = self
            .tests
            .iter()
            .map(|t| (t.prediction.memory, t.prediction.wall))
            .collect();
        let need = crate::step_node::need(&tests);
        let largest = tests.iter().map(|t| t.0).max().unwrap_or(0);
        let all = tests.iter().fold(0_u64, |sum, t| sum.saturating_add(t.0));
        let longest = tests.iter().map(|t| t.1).fold(0.0_f64, f64::max);
        let total = need.saturating_add(crate::step_node::RUNNER_MEMORY);
        format!(
            "Memory need: {} for {} tests to end within their longest one's {:.0} s (the largest {}, all at once {}), {} with the runner's own\n{total}\n",
            report::size(need),
            tests.len(),
            longest,
            report::size(largest),
            report::size(all),
            report::size(total)
        )
    }

    /// The tests in the order they would start on an empty machine, with
    /// their predictions.
    pub fn dry_run(&self) -> String {
        let mut order: Vec<&Test> = self.tests.iter().collect();
        if self.o.mode == Mode::Schedule {
            order.sort_by(|a, b| {
                let by_lane = b.lane.cmp(&a.lane);
                let by_score = b.score.total_cmp(&a.score);
                by_lane.then(by_score).then(b.rank.total_cmp(&a.rank))
            });
        }
        let mut out = format!(
            "{} tests ({} mode, {} cores, budget {}, {} at once in measure mode, {})\n",
            self.tests.len(),
            self.mode_name(),
            self.machine.cores,
            report::size(self.limits.budget),
            self.jobs,
            self.ui_line()
        );
        if let Some(free) = &self.free {
            out.push_str(&free.line(None));
            out.push('\n');
        }
        if let Some(line) = self.time_scale.line() {
            out.push_str(&line);
            out.push('\n');
        }
        if let Some(line) = self.cluster_dry_line() {
            out.push_str(&line);
            out.push('\n');
        }
        out.push_str("  rank_s  wall_s  cores    memory  score  name  [flags]\n");
        for t in order {
            let p = &t.prediction;
            let mut flags: Vec<String> = Vec::new();
            let marks = [
                (t.lane, "lane"),
                (t.sensitive, "timing-sensitive"),
                (!p.known, "no history"),
                (t.def.run_serial, "RUN_SERIAL"),
            ];
            for (on, flag) in marks {
                if on {
                    flags.push(flag.to_owned());
                }
            }
            if let Some(room) = t.ui_room {
                flags.push(format!("UI room {room}"));
            }
            for (name, value) in &t.env {
                flags.push(format!("{name}={value}"));
            }
            for lock in &t.def.resource_locks {
                flags.push(format!("RESOURCE_LOCK {lock}"));
            }
            let flags = if flags.is_empty() {
                String::new()
            } else {
                format!("  [{}]", flags.join(", "))
            };
            out.push_str(&format!(
                "  {:>6.0}  {:>6.0}  {:>5.1}  {:>8}  {:>5.0}  {}{flags}\n",
                t.rank,
                p.wall,
                p.cores,
                report::size(p.memory),
                t.score,
                t.def.name
            ));
        }
        if !self.skipped.is_empty() {
            let names = self.skipped.join(", ");
            out.push_str(&format!("Disabled or not available: {names}\n"));
        }
        if let Some(plan) = &self.release {
            out.push_str(&plan.text());
        }
        out
    }

    /// A dry run's line on the cluster's switch (no node is asked).
    fn cluster_dry_line(&self) -> Option<String> {
        if self.o.mode != Mode::Schedule || self.o.no_cluster {
            return None;
        }
        let dir = cluster::folder(self.o.cluster.as_deref())?;
        let (nodes, kept) = cluster::switched_on_with_kept_out(&dir)?;
        let kept = if kept.is_empty() {
            String::new()
        } else {
            format!(
                ", {} more kept out by the cluster's watch ({})",
                kept.len(),
                cluster::KEPT_OUT
            )
        };
        Some(format!(
            "Cluster switched on: {} nodes listed{kept} (a run asks them; tests that fit a node and set up no fixture may run there)",
            nodes.len()
        ))
    }

    /// What runs on a host (0 here, `n + 1` the cluster's node `n`): its
    /// tests by prediction, and the tests on the other hosts for the rules
    /// that hold across them (`Running::add_elsewhere`). Without a cluster
    /// every test runs here.
    fn running_on(&self, host: usize) -> Running {
        let mut running = Running::default();
        for t in &self.tests {
            match t.host() {
                Some(h) if h == host => running.add(&t.candidate()),
                Some(_) => running.add_elsewhere(&t.candidate()),
                None => {}
            }
        }
        running
    }

    /// The name of a host, for the logs and the report.
    fn host_name(&self, host: usize) -> Option<String> {
        let n = host.checked_sub(1)?;
        let cluster = self.cluster.as_ref()?;
        cluster.nodes.get(n).map(|node| node.listed.host.clone())
    }

    /// The cluster's nodes at a decision (`cluster::place`): each node that
    /// is up, not kept out by the cluster's watch (`Node::takes_new`) and
    /// has a reading of its agent, with its tests, its machine
    /// now and its limits; and what a test there may predict at most.
    fn node_hosts(&self) -> (Vec<Option<Host>>, Vec<u64>) {
        let Some(cluster) = &self.cluster else {
            return (Vec::new(), Vec::new());
        };
        let lane_waiting = self.lane_waiting();
        cluster
            .nodes
            .iter()
            .enumerate()
            .map(|(n, node)| {
                let Some((at, reading)) = node.reading().filter(|_| node.takes_new()) else {
                    return (None, 0);
                };
                let host = n + 1;
                let running = self.running_on(host);
                // The tests started there since shortly before the reading
                // are not in its available memory yet.
                let edge = at.checked_sub(cluster::AGENT_LAG);
                let unseen: u64 = self
                    .tests
                    .iter()
                    .filter_map(|t| match &t.state {
                        State::Running(active)
                            if active.host == host
                                && edge.is_none_or(|edge| active.start >= edge) =>
                        {
                            Some(t.candidate().prediction.memory)
                        }
                        _ => None,
                    })
                    .sum();
                let budget =
                    cluster::node_budget(&reading, cluster.reserve, running.memory, unseen);
                let now = Now {
                    load: reading.cpu_share(),
                    available: Some(reading.available),
                    lane_waiting,
                };
                let limits = cluster::node_limits(&self.limits, budget, &reading);
                let cap = cluster::node_cap(reading.total, cluster.reserve);
                (
                    Some(Host {
                        running,
                        now,
                        limits,
                    }),
                    cap,
                )
            })
            .unzip()
    }

    /// Whether the nodes are asked first at each decision (mitcad#2870):
    /// in a scheduled run with nodes that take tests, unless
    /// `--local-first` or `MITCAD_CLUSTER_LOCAL_FIRST` keeps the old order.
    fn nodes_first(&self) -> bool {
        self.o.mode == Mode::Schedule && !self.local_first && self.nodes_up()
    }

    /// Whether a node of the run takes tests (it is not left out).
    fn nodes_up(&self) -> bool {
        self.cluster
            .as_ref()
            .is_some_and(|c| c.nodes.iter().any(cluster::Node::up))
    }

    /// What a test may predict at most on each node that takes tests now
    /// (up, not kept out by the cluster's watch, with a reading of its
    /// agent), for `cluster::stays_here`.
    fn node_caps(&self) -> Vec<u64> {
        let Some(cluster) = &self.cluster else {
            return Vec::new();
        };
        cluster
            .nodes
            .iter()
            .filter(|node| node.takes_new())
            .filter_map(|node| node.reading())
            .map(|(_, reading)| cluster::node_cap(reading.total, cluster.reserve))
            .collect()
    }

    /// What decides whether the test may run on a node now (`Test::movable`):
    /// a test of `cluster::node_wall` or more waits for a node while this
    /// machine is above its CPU gate (mitcad#3963) or one of the nodes
    /// (`hosts`, `caps`: `node_hosts`) will take it (`cluster::for_a_node`,
    /// mitcad#4067, mitcad#4906).
    fn movable_now(&self, i: usize, hosts: &[Option<Host>], caps: &[u64]) -> Movable {
        let t = &self.tests[i];
        let movable = t.movable();
        let known = t.prediction.known;
        let long = t.prediction.wall >= cluster::node_wall(t.ui, known);
        let node_will_take = long && cluster::will_take_any(&t.candidate(), &movable, hosts, caps);
        // A test labelled node-only (mitcad#5268) waits for a node whatever
        // its wall and this machine's load: it starts here only when no
        // node could take it (`cluster::here_first`, `stays_here`).
        let labelled = waits_for_a_node(false, t.def.node_only(), t.ui, &movable);
        Movable {
            for_a_node: labelled
                || cluster::for_a_node(
                    t.prediction.wall,
                    t.ui,
                    known,
                    self.load,
                    self.limits.cpu_gate,
                    node_will_take,
                ),
            ..movable
        }
    }

    /// Starts a ready test on a cluster node where one takes it
    /// (`cluster::place`); whether one started.
    fn start_on_node(&mut self, ready: &[usize]) -> bool {
        if self.cluster.is_none() || ready.is_empty() {
            return false;
        }
        let (hosts, caps) = self.node_hosts();
        let candidates: Vec<Candidate> = ready.iter().map(|&i| self.tests[i].candidate()).collect();
        let movable: Vec<Movable> = ready
            .iter()
            .map(|&i| self.movable_now(i, &hosts, &caps))
            .collect();
        let Some((k, n)) = cluster::place(&candidates, &movable, &hosts, &caps) else {
            return false;
        };
        self.start(ready[k], n + 1);
        true
    }

    /// Leaves a node out for the rest of the run: no test starts there
    /// again, and its running tests are given up (each comes back lost and
    /// runs again here, `lost`).
    fn leave_out(&mut self, n: usize, reason: &str) {
        let at = self.started.elapsed().as_secs_f64();
        let Some(node) = self.cluster.as_mut().and_then(|c| c.nodes.get_mut(n)) else {
            return;
        };
        if node.down.is_some() {
            return;
        }
        node.down = Some((at, reason.to_owned()));
        let name = node.listed.host.clone();
        println!("testrun: node {name} left out: {reason}; its tests run here");
        self.append_status(&format!("node\t{name} left out\t\t\t{reason}"));
        for t in &mut self.tests {
            if let State::Running(active) = &mut t.state
                && active.host == n + 1
                && let Proc::Node(remote) = &mut active.process
            {
                remote.abandon();
            }
        }
    }

    /// A test whose node was lost (no result came back): the node is left
    /// out, the test runs again, alone on an idle node or here (after its
    /// second lost node here, mitcad#2870); its attempt counts for nothing.
    /// It starts here as soon as no idle node takes it (`Movable::node_lost`,
    /// mitcad#3517), never waiting only for a node to become idle.
    fn lost(&mut self, i: usize, host: usize, reason: &str) {
        let name = self.host_name(host).unwrap_or_default();
        self.leave_out(host - 1, reason);
        if self.tests[i].calm_rerun {
            self.end_calm_rerun(i, &format!("not told: its node {name} was lost"));
            return;
        }
        if let Some(node) = self
            .cluster
            .as_mut()
            .and_then(|c| c.nodes.get_mut(host - 1))
        {
            node.again_here += 1;
        }
        let t = &mut self.tests[i];
        t.state = State::Waiting;
        t.lost = Some(name.clone());
        t.losses += 1;
        let test = t.def.name.clone();
        println!(
            "  {test}: its node {name} was lost ({reason}); running it again, alone on an idle node or here"
        );
    }

    /// A test whose ssh was cut (exit 255 with nothing said,
    /// `remote::End::Cut`, mitcad#3451): ssh was signalled on this machine
    /// (a stop of the run's caller reaching ssh before the runner), the
    /// node did not fail. While the node's agent answers, the node stays in
    /// the run and the test runs again, its attempt counting for nothing;
    /// otherwise, or when the same test's ssh is cut a second time, it is a
    /// lost node (`lost`).
    fn cut(&mut self, i: usize, host: usize, reason: &str) {
        let now = Instant::now();
        let answers = self
            .cluster
            .as_ref()
            .and_then(|c| c.nodes.get(host.wrapping_sub(1)))
            .is_some_and(|node| node.up() && !node.silent(now));
        if !cut_keeps_node(answers, self.tests[i].cuts) {
            self.lost(i, host, reason);
            return;
        }
        let name = self.host_name(host).unwrap_or_default();
        let t = &mut self.tests[i];
        t.state = State::Waiting;
        t.cuts += 1;
        let test = t.def.name.clone();
        println!(
            "  {test}: its ssh to {name} was cut ({reason}) while the node answers; the node stays, running it again"
        );
    }

    fn disk_free(&self) -> Option<u64> {
        sys::disk_free(&self.o.build)
    }

    fn disk_low(&self) -> bool {
        self.disk_free()
            .is_some_and(|free| free < self.o.disk_floor)
    }

    fn append_status(&self, line: &str) {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.status);
        if let Ok(mut file) = file {
            let _ = writeln!(file, "{line}");
        }
    }

    /// Runs the tests; the process's exit status.
    pub fn run(&mut self) -> i32 {
        if let Err(e) = fs::create_dir_all(&self.logs) {
            eprintln!("testrun: cannot create {}: {e}", self.logs.display());
            return 2;
        }
        let _ = fs::write(&self.status, "");
        let total = self.tests.len();
        println!(
            "testrun: {total} tests, {} mode, {} cores, budget {}; measured with {}",
            self.mode_name(),
            self.machine.cores,
            report::size(self.limits.budget),
            sys::method(self.cgroup)
        );
        if let Some(free) = &self.free {
            println!("{}", free.line(None));
        }
        if let Some(line) = self.time_scale.line() {
            println!("{line}");
        }
        if let Some(cluster) = &self.cluster {
            println!("{}", cluster.line());
            println!("{}", cluster::placement_line(self.local_first));
            // The tests labelled node-only (mitcad#5268).
            let labelled: Vec<&str> = self
                .tests
                .iter()
                .filter(|t| t.def.node_only())
                .map(|t| t.def.name.as_str())
                .collect();
            if !labelled.is_empty() {
                println!(
                    "Node-only ({}): {}: each waits for a node; one no node could take runs here",
                    ctest::NODE_ONLY_LABEL,
                    labelled.join(", ")
                );
            }
        }
        for note in [&self.queue_note, &self.crates_note].into_iter().flatten() {
            println!("{note}");
        }
        // The caller's build step beside the run (mitcad#2964); its state is
        // read at the first tick.
        if let Some(path) = &self.o.build_gate {
            println!(
                "Build step beside the run ({}): until it has passed only the crates' tests whose binaries are linked start",
                path.display()
            );
        }
        // The crates' test build beside the run (mitcad#3025); its state is
        // read at the first tick.
        if let Some(path) = &self.o.built_beside_phase {
            println!(
                "Crates' test build beside the run ({}): the tests built beside start once it has ended",
                path.display()
            );
        }
        if let Some(plan) = &self.release {
            println!("Release fingerprints: {}", plan.summary());
        }
        let lane: Vec<String> = self
            .tests
            .iter()
            .filter(|t| t.lane)
            .map(|t| format!("{} ({:.0})", t.def.name, t.score))
            .collect();
        if !lane.is_empty() {
            println!("Priority lane: {}", lane.join(", "));
        }
        let planned: Vec<String> = self
            .tests
            .iter()
            .filter(|t| !t.env.is_empty())
            .map(|t| {
                let value = |name: &str| {
                    t.env
                        .iter()
                        .find(|(k, _)| k == name)
                        .map(|(_, v)| v.as_str())
                };
                let jobs = value(corpus::JOBS).unwrap_or("?");
                let limit = value(corpus::MEMORY).unwrap_or("?");
                // mitcad#4839: children of several cores say so.
                let cores = if t.child_cores > 1.0 {
                    format!(", {:.1} cores", t.child_cores)
                } else {
                    String::new()
                };
                format!("{} {jobs} ({limit}{cores} each)", t.def.name)
            })
            .collect();
        if !planned.is_empty() {
            println!(
                "Corpus children from the files' history: {}",
                planned.join(", ")
            );
        }
        if self.o.mode == Mode::Schedule && self.tests.iter().any(|t| t.ui) {
            println!("{}", self.ui_line());
        }
        self.append_status(&format!("started\t{total} tests\t{}", self.mode_name()));
        self.started = Instant::now();
        let mut last_tick: Option<Instant> = None;
        let mut last_save = Instant::now();
        loop {
            let ended = self.poll();
            let due = last_tick.is_none_or(|t| t.elapsed() >= TICK);
            if due {
                self.tick();
                last_tick = Some(Instant::now());
            }
            if ended || due {
                self.start_ready();
                self.leave_calm_reruns();
            }
            if self.tests.iter().all(Test::done) {
                break;
            }
            if last_save.elapsed() >= SAVE_EVERY {
                self.save();
                last_save = Instant::now();
            }
            thread::sleep(POLL);
        }
        if let Some(link) = &self.queue {
            link.done();
        }
        self.save();
        self.record_release();
        let ui = self.ui_run_line();
        self.finish_report(ui.as_deref())
    }

    /// A release gate's run: keeps the fingerprints of the geometry tests
    /// that passed (`fingerprint::Store`), the release and RC with each.
    fn record_release(&mut self) {
        let (Some(plan), Some(base)) = (self.release.as_mut(), self.o.release_passed.as_deref())
        else {
            return;
        };
        let store = fingerprint::Store::new(base, &plan.platform);
        let passed = |name: &str| {
            self.tests.iter().any(|t| {
                t.def.name == name
                    && t.outcome
                        .as_ref()
                        .is_some_and(|o| o.kind == ResultKind::Passed)
            })
        };
        let mut kept = 0;
        let mut errors = Vec::new();
        for (name, fingerprint) in &plan.run {
            if !passed(name) {
                continue;
            }
            match store.record(name, fingerprint, &plan.release) {
                Ok(()) => kept += 1,
                Err(e) => errors.push(format!("{name}: {e}")),
            }
        }
        let mut line = format!(
            "{kept} passes as {} in {}",
            plan.release,
            store.dir().display()
        );
        if !errors.is_empty() {
            line.push_str("; not kept: ");
            line.push_str(&errors.join(", "));
        }
        plan.recorded = Some(line);
    }

    /// Polls the running tests; whether any ended.
    fn poll(&mut self) -> bool {
        let mut ended = false;
        for i in 0..self.tests.len() {
            let State::Running(active) = &mut self.tests[i].state else {
                continue;
            };
            let Some(end) = active.process.poll() else {
                if !active.stopped && active.over_time() {
                    active.process.kill();
                    active.stopped = true;
                    active.late = true;
                }
                continue;
            };
            let state = std::mem::replace(&mut self.tests[i].state, State::Done);
            if let State::Running(active) = state {
                match end {
                    Ended::Exit(exit, usage) => self.finish(i, *active, exit, usage),
                    // A test on a node that was lost runs again here.
                    Ended::Lost(reason) => self.lost(i, active.host, &reason),
                    // An ssh cut here: the node stays while it answers.
                    Ended::Cut(reason) => self.cut(i, active.host, &reason),
                }
                ended = true;
            }
        }
        ended
    }

    /// Samples the machine: the load since the last sample, weighted by
    /// that time over the whole run (the tests' own use is integrated
    /// from their outcomes, `report::use_of`).
    fn tick(&mut self) {
        let now = Instant::now();
        let s = &mut self.samples;
        let dt = s.last.map_or(0.0, |t| now.duration_since(t).as_secs_f64());
        s.last = Some(now);
        if let Some(load) = self.sampler.sample() {
            self.load = load;
            s.time += dt;
            s.load += load * dt;
        }
        let physical = sys::physical_memory();
        let available = sys::available_memory();
        // macOS headroom depends on memory pressure; its complement is
        // not a measurement of system memory in use. Keep that unknown.
        #[cfg(not(target_os = "macos"))]
        if let Some(available) = available {
            // Of the physical memory assigned now (the budget's basis may
            // be larger).
            let total = physical.unwrap_or(self.machine.memory).max(1) as f64;
            let used = (1.0 - available as f64 / total).clamp(0.0, 1.0);
            s.memory_time += dt;
            s.memory_used += used * dt;
        }
        if self.free.is_some() {
            let budget = self.free_budget_now(available);
            let s = &mut self.samples;
            s.budget_time += dt;
            s.budget_sum += budget as f64 * dt;
        }
        let nodes = self.loads_of_nodes();
        let load = self.load;
        for t in &mut self.tests {
            if let State::Running(active) = &mut t.state {
                let (host_load, share) = host_loads(active.host, load, &nodes);
                active.load_sum += host_load;
                active.share_sum += share;
                active.samples += 1;
            }
        }
        self.refresh_budget(physical);
        self.watch_nodes();
        self.watch_crates();
        self.watch_gate();
        self.watch_beside();
    }

    /// The loads of the cluster's nodes now (`node_loads`), from their
    /// agents.
    fn loads_of_nodes(&self) -> Vec<(f64, f64)> {
        self.cluster.as_ref().map_or_else(Vec::new, |cluster| {
            cluster
                .nodes
                .iter()
                .map(|n| n.reading().map_or((0.0, 0.0), |(_, r)| node_loads(&r)))
                .collect()
        })
    }

    /// Reads the state of the caller's crates' test build beside the run
    /// (`--built-beside-phase`, mitcad#3025, `beside_held`) while it holds
    /// the tests named `--built-beside`: once it no longer builds they may
    /// start, and find the build done (or build again after it failed).
    fn watch_beside(&mut self) {
        let Some(path) = &self.o.built_beside_phase else {
            return;
        };
        if !self.beside_held || gate::beside_read(path) {
            return;
        }
        self.beside_held = false;
        // A group that failed or was killed (2.12.2026, check pipeline plan
        // G3): its builds are not run again in this run; their rows say why,
        // and the crates' tests that need them are not run either.
        if gate::beside_failed_read(path) {
            let held: Vec<usize> = (0..self.tests.len())
                .filter(|&i| self.tests[i].built_beside && self.tests[i].waiting())
                .collect();
            let at = report::clock(self.started.elapsed().as_secs_f64());
            println!(
                "testrun: the crates' test build beside the run failed or was killed at {at}; \
                 its builds are not run again in this run"
            );
            for i in held {
                self.not_run(
                    i,
                    "the crates' test build beside the run failed or was killed (check-logs/cargo-tests.log); \
                     not built again in this run"
                        .into(),
                );
            }
            return;
        }
        let names: Vec<&str> = self
            .tests
            .iter()
            .filter(|t| t.built_beside)
            .map(|t| t.def.name.as_str())
            .collect();
        if !names.is_empty() {
            let at = report::clock(self.started.elapsed().as_secs_f64());
            println!(
                "testrun: the crates' test build beside the run has ended at {at}; {} may start",
                names.join(", ")
            );
        }
    }

    /// Reads the caller's build step's state (`--build-gate`, mitcad#2964,
    /// `gate`) while it holds the tests: once it has passed every test may
    /// start; when it has failed the running tests are stopped and the
    /// waiting ones are not run, as a run of the build's tests would not
    /// start after a failed build.
    fn watch_gate(&mut self) {
        let Some(path) = &self.o.build_gate else {
            return;
        };
        if self.gate != Gate::Held {
            return;
        }
        self.gate = gate::read(path);
        let at = report::clock(self.started.elapsed().as_secs_f64());
        match self.gate {
            Gate::Held => {}
            Gate::Open => {
                println!(
                    "testrun: the build step beside the run has passed at {at}; every test may start"
                );
                self.append_status("build\tpassed");
            }
            Gate::Failed => {
                let reason = "the build step beside the run failed".to_owned();
                println!(
                    "testrun: {reason} at {at}; its early tests are stopped, no more tests start"
                );
                self.append_status(&format!("stopped\t{reason}"));
                self.gate_failed = true;
                self.stop = Some(reason);
                for t in &mut self.tests {
                    if let State::Running(active) = &mut t.state
                        && !active.stopped
                    {
                        active.process.kill();
                        active.stopped = true;
                    }
                }
                for i in 0..self.tests.len() {
                    if self.tests[i].waiting() {
                        self.not_run(i, "not started: the build step failed".into());
                    }
                }
            }
        }
    }

    /// Reads the cargo test builds' messages (mitcad#2906, `crates`): a
    /// crate whose test binaries are all linked gets its table, and its
    /// tests may start before the build has ended. A build that has passed
    /// is no longer read: its list is complete then. One that did not pass
    /// is read once more (`last_look`).
    fn watch_crates(&mut self) {
        let builds: Vec<usize> = self.watches.keys().copied().collect();
        for b in builds {
            if !self.tests[b].done() {
                self.read_crates(b);
            }
        }
    }

    /// Writes the table of each crate the messages of the cargo test build
    /// `b` name linked since the last look.
    fn read_crates(&mut self, b: usize) {
        let Some(watch) = self.watches.get_mut(&b) else {
            return;
        };
        let mut linked = watch.poll();
        let profile = watch.profile;
        // Those held at an earlier look, looked at again.
        let earlier = self.held.remove(&b).unwrap_or_default();
        linked.extend(earlier.iter().cloned());
        for package in linked {
            let table = self.watches[&b].table(&package);
            // A binary the messages name that this machine does not
            // see (mitcad#3021): the package's tests wait for it, not
            // start and fail on a missing file.
            if let Some(binary) = crates::unlinked(&table, &package) {
                if !earlier.contains(&package) {
                    println!(
                        "  {package}: its test binaries are linked by the messages, but {} is not there yet; its tests wait for it",
                        binary.display()
                    );
                }
                self.held.entry(b).or_default().insert(package);
                continue;
            }
            let dir = self.out.join("cargo").join(profile);
            let path = dir.join(format!("{}.tsv", file_name(&package)));
            if fs::create_dir_all(&dir).is_err() || fs::write(&path, table).is_err() {
                continue;
            }
            let waiting = self
                .tests
                .iter()
                .filter(|t| t.waiting())
                .filter(|t| {
                    t.crate_run
                        .as_ref()
                        .is_some_and(|(of, p)| *of == b && *p == package)
                })
                .count();
            if waiting > 0 && !self.did_not_pass(b) {
                println!(
                    "  {package}: its test binaries are linked; its {waiting} tests may start before {} ends",
                    self.tests[b].def.name
                );
            }
            self.tables.entry(b).or_default().insert(package, path);
        }
    }

    /// Whether a test has ended without passing: a cargo test build that
    /// failed or was killed, or one not run because the caller's build
    /// beside the run failed.
    fn did_not_pass(&self, i: usize) -> bool {
        self.tests[i].outcome.as_ref().is_some_and(|o| !o.kind.ok())
    }

    /// Reads the messages of each cargo test build that did not pass once
    /// more. Cargo goes on after a crate that does not compile
    /// (`--keep-going`), and what it linked after the last look, or before
    /// this run began, is linked all the same: the tests of those crates
    /// run, the other crates' are not run (`skip_blocked`).
    fn last_look(&mut self) {
        let builds: Vec<usize> = self.watches.keys().copied().collect();
        for b in builds {
            if !self.did_not_pass(b) || !self.looked.insert(b) {
                continue;
            }
            self.read_crates(b);
            let waiting = (0..self.tests.len())
                .filter(|&i| self.tests[i].waiting() && self.linked(i, b))
                .count();
            if waiting > 0 {
                println!(
                    "testrun: {} did not pass; {waiting} waiting tests run all the same: the build has linked their crates' test binaries",
                    self.tests[b].def.name
                );
            }
        }
    }

    /// Leaves out the nodes that have stopped answering (their agent
    /// silent for `cluster::SILENT`): their running tests run again here.
    /// The nodes the cluster's watch keeps out (`cluster::KEPT_OUT`, read
    /// again every 30 s, mitcad_private#374) take no new test; their running
    /// tests end there.
    fn watch_nodes(&mut self) {
        let now = Instant::now();
        let kept = self
            .cluster
            .as_mut()
            .map(|c| c.refresh_kept_out(now))
            .unwrap_or_default();
        for line in kept {
            println!("testrun: {line}");
        }
        let Some(cluster) = &self.cluster else {
            return;
        };
        let silent: Vec<usize> = (0..cluster.nodes.len())
            .filter(|&n| cluster.nodes[n].up() && cluster.nodes[n].silent(now))
            .collect();
        for n in silent {
            let reason = format!(
                "its agent has not answered for {} s",
                cluster::SILENT.as_secs()
            );
            self.leave_out(n, &reason);
        }
    }

    /// A VM with dynamic memory gets more as it needs it: the basis of a
    /// share budget is read again and only ever grows. An absolute
    /// `--memory-budget` or MITCAD_TEST_MEMORY stays as given.
    fn refresh_budget(&mut self, physical: Option<u64>) {
        let Some(share) = self.o.memory_budget.share() else {
            return;
        };
        if self.fixed_basis {
            return;
        }
        let basis = options::budget_basis(None, physical, sys::commit_limit());
        if basis > self.machine.memory {
            self.machine.memory = basis;
            let budget = Budget::Share(share).bytes(basis);
            match &mut self.free {
                Some(free) => free.cap = budget,
                None => self.limits.budget = budget,
            }
            self.ceiling = (basis as f64 * 0.95) as u64;
        }
    }

    /// The free budget now (`schedule::free_budget`): the running tests'
    /// predictions, their growth still to come (their predictions less
    /// their working sets now) and the available memory read now.
    fn free_budget_now(&self, available: Option<u64>) -> u64 {
        let Some(free) = &self.free else {
            return self.limits.budget;
        };
        let mut memory = 0_u64;
        let mut pending = 0_u64;
        for t in &self.tests {
            // The tests on cluster nodes take none of this machine's memory.
            if let State::Running(active) = &t.state
                && active.host == 0
            {
                memory = memory.saturating_add(t.candidate().prediction.memory);
                let grows = schedule::pending(t.prediction.memory, active.process.current());
                pending = pending.saturating_add(grows);
            }
        }
        schedule::free_budget(free.cap, memory, pending, available, free.reserve)
    }

    /// Whether a waiting test's dependencies are done (a crate's test's
    /// cargo test build: or its crate's test binaries linked, `linked`);
    /// while the caller's build step runs beside the run, only an early
    /// test may be (`--build-gate`, mitcad#2964); while the caller's crates'
    /// test build beside the run still builds, a test built beside is not
    /// (`--built-beside-phase`, mitcad#3025). Nor is one that waits for what
    /// the first reruns after a time limit tell (`LateReruns`).
    fn ready(&self, i: usize) -> bool {
        let t = &self.tests[i];
        t.waiting()
            && !(self.beside_held && t.built_beside)
            && !t.timed_out.as_ref().is_some_and(|first| first.held)
            && gate::may_start(self.gate, t.early)
            && t.before
                .iter()
                .all(|&b| self.tests[b].done() || self.linked(i, b))
    }

    /// Whether `b` is the crate test's cargo test build and has linked its
    /// crate's test binaries (mitcad#2906): the test may start before the
    /// build has ended, and also when it did not pass (`last_look`).
    fn linked(&self, i: usize, b: usize) -> bool {
        self.tests[i]
            .crate_run
            .as_ref()
            .is_some_and(|(build, package)| {
                *build == b
                    && self
                        .tables
                        .get(&b)
                        .is_some_and(|tables| tables.contains_key(package))
            })
    }

    /// Marks the waiting tests whose fixture setup failed as not run, unless
    /// every setup that failed is the test's cargo test build and has linked
    /// its crate's test binaries (`linked`). Cargo's messages name only what
    /// this build made or found fresh, so such a test runs the binaries a
    /// passed build would have given it.
    fn skip_blocked(&mut self) {
        self.last_look();
        loop {
            let mut changed = false;
            for i in 0..self.tests.len() {
                if !self.ready(i) {
                    continue;
                }
                let failed = self.tests[i]
                    .setups
                    .iter()
                    .find(|&&s| self.did_not_pass(s) && !self.linked(i, s));
                let Some(&setup) = failed else {
                    continue;
                };
                let note = format!("its fixture's setup {} failed", self.tests[setup].def.name);
                self.not_run(i, note);
                changed = true;
            }
            if !changed {
                break;
            }
        }
    }

    /// Records a test that never starts; one that only waited to run again on
    /// a calm host keeps its first attempt's outcome (mitcad#7480).
    fn not_run(&mut self, i: usize, note: String) {
        if self.tests[i].calm_rerun {
            self.end_calm_rerun(i, &format!("not told: {note}"));
            return;
        }
        if self.tests[i].timed_out.is_some() {
            self.end_timeout_rerun(i, &note);
            return;
        }
        let at = self.started.elapsed().as_secs_f64();
        let t = &mut self.tests[i];
        t.state = State::Done;
        t.outcome = Some(Outcome {
            note,
            ..t.base_outcome(ResultKind::NotRun, at)
        });
        self.finished += 1;
        self.report_finished(i);
    }

    fn lane_waiting(&self) -> bool {
        self.tests.iter().any(|t| t.lane && t.waiting())
    }

    /// Starts what the mode allows now.
    fn start_ready(&mut self) {
        self.settle_late_reruns();
        self.skip_blocked();
        if self.disk_low() {
            let running = self.tests.iter().any(Test::running);
            if !running && self.stop.is_none() {
                let free = self.disk_free().map(report::size).unwrap_or_default();
                let floor = report::size(self.o.disk_floor);
                let reason = format!("free disk {free} below the floor {floor} (environment)");
                eprintln!("testrun: {reason}; no more tests start");
                self.append_status(&format!("stopped\t{reason}"));
                self.stop = Some(reason);
                for i in 0..self.tests.len() {
                    if self.tests[i].waiting() {
                        self.not_run(i, "not started: free disk below the floor".into());
                    }
                }
            }
            return;
        }
        // Through the cluster's test queue (mitcad#2906): it decides what
        // starts where over every check that runs; when it does not answer,
        // this run places its own tests by the rules below.
        let queued = self.o.mode == Mode::Schedule
            && self.queue.is_some()
            && self.queue_answers()
            && self.start_through_queue();
        if !queued {
            self.start_by_own_rules();
        }
        self.start_last_left();
        // Nothing runs and nothing can start: the rest wait in a cycle
        // (not while they wait for the caller's build step, mitcad#2964, or
        // for its crates' test build beside the run, mitcad#3025).
        let idle = !self.tests.iter().any(Test::running);
        if idle
            && self.gate != Gate::Held
            && !self.beside_held
            && !(0..self.tests.len()).any(|i| self.ready(i))
        {
            for i in 0..self.tests.len() {
                if self.tests[i].waiting() {
                    self.not_run(i, "waits in a cycle of dependencies".into());
                }
            }
        }
    }

    /// Whether the test is labelled node-only and one of the nodes could
    /// hold it once what runs there has ended (mitcad#7521): it waits for
    /// that node also as the last test left (`start_last_left`).
    fn waits_for_its_node(&self, i: usize) -> bool {
        let t = &self.tests[i];
        let movable = t.movable();
        if !waits_for_a_node(false, t.def.node_only(), t.ui, &movable) {
            return false;
        }
        let (hosts, caps) = self.node_hosts();
        hosts.iter().zip(caps).any(|(host, cap)| {
            host.as_ref().is_some_and(|host| {
                cluster::may_leave(&movable, cap) && host.limits.budget >= t.prediction.memory
            })
        })
    }

    /// The last tests left (mitcad#5652): a ready test that waits for an
    /// empty host (it runs alone, or it is a rerun) starts here once it has
    /// waited `LAST_WAIT` with nothing else of the run running on any host,
    /// whatever the placement says (`last_left`, `last_left_due`). It runs
    /// alone within its run by then. Through the queue, such a test started
    /// only on a node or a machine of the runs with no other check's entry
    /// on it, and with other checks keeping every host busy that moment
    /// never came: a check whose last test went over its memory limit
    /// waited hours with nothing running.
    fn start_last_left(&mut self) {
        if self.stop.is_some() {
            self.last_since = None;
            return;
        }
        let left: Vec<Left> = (0..self.tests.len())
            .map(|i| {
                let t = &self.tests[i];
                Left {
                    running: t.running(),
                    ready: self.ready(i),
                    // A rerun on a calm host waits for one (mitcad#7480,
                    // W-133).
                    alone: !t.calm_rerun && t.timed_out.is_none() && (t.alone() || t.is_rerun()),
                    for_a_node: self.ready(i) && self.waits_for_its_node(i),
                    rank: t.rank,
                }
            })
            .collect();
        let now = self.started.elapsed().as_secs_f64();
        let Some(i) = last_left_due(&mut self.last_since, last_left(&left), now) else {
            return;
        };
        let line = last_left_line(&self.tests[i].def.name);
        println!("  {line}");
        self.append_status(&format!("alone\t{line}"));
        self.start(i, 0);
    }

    /// Sets a test that failed under load (`load`, its attempt's mean) to run
    /// once more on a calm host (mitcad#7480), after its failure has been
    /// reported: only its profile learns from it (`profile::update_mark`),
    /// its outcome in this run stays the failure. It is placed as a
    /// timing-sensitive test, below `--sensitive-load`, behind every other
    /// test.
    fn run_again_calm(&mut self, i: usize, load: f64) {
        self.calm_reruns += 1;
        let t = &mut self.tests[i];
        t.failed_at = Some(load);
        t.calm_rerun = true;
        t.sensitive = true;
        t.lane = false;
        t.score = 0.0;
        t.rank = 0.0;
        t.state = State::Waiting;
        println!(
            "  {}: failed at a load of {load:.2}; running it again on a calm host, which tells whether the load was the cause",
            t.def.name
        );
    }

    /// Sets a test that went over its time limit (`load`, its attempt's mean) to
    /// run once more with nothing beside it (W-133, W-144). Unlike
    /// `run_again_calm` that result is the test's: this attempt's `outcome`
    /// is kept only for when no rerun comes, and the tests that wait for
    /// this one go on waiting. It is placed as the reruns after a memory limit
    /// are (`Test::is_rerun`), and holds no room for the priority lane
    /// meanwhile. `held`: only once one of the first such reruns has ended in
    /// its time (`settle_late_reruns`).
    fn run_again_after_timeout(&mut self, i: usize, load: f64, outcome: Outcome, held: bool) {
        let t = &mut self.tests[i];
        t.timed_out = Some(Box::new(TimedOut {
            load,
            outcome,
            held,
        }));
        t.lane = false;
        t.state = State::Waiting;
        let line = format!("{}: over its time limit at a load of {load:.2}", t.def.name);
        let when = if held {
            format!(" once one of the first {TIMEOUT_RERUNS} such tests has ended in its time")
        } else {
            String::new()
        };
        println!("  {line}; running it again alone{when}, and that result counts");
        self.append_status(&format!("time\t{line}"));
    }

    /// The tests held for what the first reruns after a time limit tell
    /// (`LateReruns`): with one that ended in its time they run again too, at
    /// most `TIMEOUT_RERUNS` at once, so that they do not take every node from
    /// the rest of the run; when all went over it again their timeout stands.
    fn settle_late_reruns(&mut self) {
        let held = |t: &Test| t.timed_out.as_ref().is_some_and(|first| first.held);
        if self.late_reruns.over() {
            for i in 0..self.tests.len() {
                if held(&self.tests[i]) {
                    let why =
                        format!("none of the first {TIMEOUT_RERUNS} ended in its time either");
                    self.end_timeout_rerun(i, &why);
                }
            }
        } else if self.late_reruns.ended {
            let left = |t: &&Test| t.timed_out.is_some() && !held(t) && !t.done();
            let room = TIMEOUT_RERUNS.saturating_sub(self.tests.iter().filter(left).count());
            let next = self.tests.iter_mut().filter(|t| held(t)).take(room);
            for first in next.filter_map(|t| t.timed_out.as_mut()) {
                first.held = false;
            }
        }
    }

    /// Ends a test whose rerun after its time limit cannot come (`why`): its
    /// first attempt's outcome is its result.
    fn end_timeout_rerun(&mut self, i: usize, why: &str) {
        let t = &mut self.tests[i];
        let Some(first) = t.timed_out.take() else {
            return;
        };
        if !first.held {
            self.late_reruns.result(None);
        }
        let mut outcome = first.outcome;
        add_note(
            &mut outcome.note,
            &format!(
                "over its time limit at a load of {:.2}, not run again alone: {why}",
                first.load
            ),
        );
        t.state = State::Done;
        t.outcome = Some(outcome);
        self.finished += 1;
        self.report_finished(i);
    }

    /// Whether a rerun on a calm host may not start on this machine now
    /// (mitcad#7480, W-133): its load is at or above `--sensitive-load`. The
    /// admission alone lets any test start here while none of the run's runs
    /// here (`schedule::admit`), whatever else loads the machine.
    fn not_calm_here(&self, i: usize) -> bool {
        let t = &self.tests[i];
        (t.calm_rerun || t.timed_out.is_some()) && self.load >= self.o.sensitive_load
    }

    /// Ends a rerun on a calm host with what it told, in the log, the status
    /// file and the note of the failure, which stays the test's outcome.
    fn end_calm_rerun(&mut self, i: usize, told: &str) {
        let t = &mut self.tests[i];
        t.state = State::Done;
        t.calm_rerun = false;
        let told = format!("run again on a calm host: {told}");
        let line = format!("{}: {told}", t.def.name);
        if let Some(outcome) = &mut t.outcome {
            if !outcome.note.is_empty() {
                outcome.note.push_str("; ");
            }
            outcome.note.push_str(&told);
        }
        println!("  {line}");
        self.append_status(&format!("again\t{line}"));
    }

    /// Gives up the reruns on a calm host still left once nothing else of the
    /// run has run or could start for `CALM_RERUN_WAIT` (`calm_reruns_over`):
    /// they hold no run up for longer. A running one is stopped and ends at
    /// the next poll. While a test waits to run again after its time limit
    /// the wait is `TIMEOUT_RERUN_WAIT`; once that one runs it is a test of
    /// the run as any other, as its result counts (W-133). After that wait
    /// those start here, one after the other, as none is reported before it
    /// has run again (W-144).
    fn leave_calm_reruns(&mut self) {
        let late = |t: &Test| t.timed_out.is_some() && t.waiting();
        let left: Vec<usize> = (0..self.tests.len())
            .filter(|&i| self.tests[i].calm_rerun || late(&self.tests[i]))
            .collect();
        let others = self.gate == Gate::Held
            || self.beside_held
            || (0..self.tests.len()).any(|i| {
                let t = &self.tests[i];
                !t.calm_rerun && !late(t) && (t.running() || self.ready(i))
            });
        let wait = if left.iter().any(|&i| late(&self.tests[i])) {
            TIMEOUT_RERUN_WAIT
        } else {
            CALM_RERUN_WAIT
        };
        let now = self.started.elapsed().as_secs_f64();
        let only_they = !left.is_empty() && !others;
        let over = calm_reruns_over(&mut self.calm_since, only_they, now, wait);
        if !over && !(only_they && self.late_here) {
            return;
        }
        for &i in &left {
            if let State::Running(active) = &mut self.tests[i].state {
                if !active.stopped {
                    active.process.kill();
                    active.stopped = true;
                }
            } else if self.tests[i].calm_rerun {
                self.end_calm_rerun(i, "not told: no host was calm in time");
            }
        }
        let next = left
            .into_iter()
            .find(|&i| late(&self.tests[i]) && self.ready(i));
        let Some(i) = next else {
            return;
        };
        self.late_here = true;
        if self.tests.iter().any(Test::running) {
            return;
        }
        let line = format!(
            "{}: no host to run it again alone came in time; running it again here",
            self.tests[i].def.name
        );
        println!("  {line}");
        self.append_status(&format!("alone\t{line}"));
        self.start(i, 0);
    }

    /// Whether the cluster's test queue is asked at this decision
    /// (mitcad#7521): yes, unless its last answer did not come; then it is
    /// tried again when that is due (`QUEUE_AGAIN`), and this run goes back
    /// to it once it answers. Before, a run left the queue for good after
    /// one answer that took over 5 s: in bundle-dev-1336 the check's tests
    /// and its UI tests, which still went through the queue, then shared the
    /// nodes for 12 minutes without counting each other, and a timed test
    /// ran beside seven UI tests.
    fn queue_answers(&mut self) -> bool {
        let Some((due, wait)) = self.queue_again else {
            return true;
        };
        if Instant::now() < due {
            return false;
        }
        if !self.queue.as_ref().is_some_and(Link::back) {
            let wait = (wait * 2).min(QUEUE_AGAIN_MOST);
            self.queue_again = Some((Instant::now() + wait, wait));
            return false;
        }
        self.queue_again = None;
        let at = report::clock(self.started.elapsed().as_secs_f64());
        println!("testrun: the cluster's test queue answers again; it places this run's tests");
        if let Some(note) = &mut self.queue_note {
            note.push_str(&format!(" to {at}"));
        }
        true
    }

    /// Asks the cluster's test queue which ready tests start now and where
    /// (mitcad#2906, `queue`) and starts them; false when it does not
    /// answer: this run then places its own tests until it answers again
    /// (`queue_answers`). While the queue is busy (mitcad#7560) nothing
    /// starts and the run goes on watching its running tests until the queue
    /// is asked again.
    fn start_through_queue(&mut self) -> bool {
        match &self.queue {
            None => return false,
            Some(link) if link.waits() => return true,
            Some(_) => {}
        }
        let ready: Vec<usize> = (0..self.tests.len()).filter(|&i| self.ready(i)).collect();
        let running: Vec<usize> = (0..self.tests.len())
            .filter(|&i| self.tests[i].running())
            .collect();
        let entries = |list: &[usize]| -> Vec<queue::Entry> {
            list.iter().map(|&i| self.queue_entry(i)).collect()
        };
        let hosts: Vec<String> = self.cluster.as_ref().map_or_else(Vec::new, |c| {
            c.nodes
                .iter()
                .filter(|n| n.takes_new())
                .map(|n| n.listed.host.clone())
                .collect()
        });
        let (rules, ready_entries, running_entries) =
            (self.queue_rules(), entries(&ready), entries(&running));
        let Some(link) = &mut self.queue else {
            return false;
        };
        let (grants, beside) = match link.ask_now(hosts, rules, ready_entries, running_entries) {
            Asked::Placed(grants, beside) => (grants, beside),
            Asked::Later(e, pause) => {
                println!(
                    "testrun: the cluster's test queue is busy ({e}); it is asked again in {} s",
                    pause.as_secs()
                );
                return true;
            }
            Asked::Gone(e) => {
                let at = report::clock(self.started.elapsed().as_secs_f64());
                println!(
                    "testrun: the cluster's test queue stopped answering ({e}); this run places its own tests until it answers again"
                );
                if let Some(note) = &mut self.queue_note {
                    note.push_str(&format!(
                        "; it did not answer ({e}): by this run's own rules from {at}"
                    ));
                }
                self.queue_again = Some((Instant::now() + QUEUE_AGAIN, QUEUE_AGAIN));
                return false;
            }
        };
        for grant in grants {
            let Some(&i) = ready
                .iter()
                .find(|&&i| self.tests[i].def.name == grant.name && self.tests[i].waiting())
            else {
                continue;
            };
            let host = if grant.host == queue::LOCAL {
                Some(0)
            } else {
                self.cluster.as_ref().and_then(|c| {
                    c.nodes
                        .iter()
                        .position(|n| {
                            n.takes_new()
                                && (n.listed.host == grant.host || n.listed.ip == grant.host)
                        })
                        .map(|n| n + 1)
                })
            };
            if let Some(host) = host {
                self.start(i, host);
            }
        }
        // The UI entries beside each on its host over every check
        // (mitcad#2953): its room's update counts the other checks' too.
        for t in self.tests.iter_mut().filter(|t| t.ui) {
            if let (State::Running(active), Some(&others)) = (&mut t.state, beside.get(&t.def.name))
            {
                let others = u32::try_from(others).unwrap_or(u32::MAX);
                active.beside = active.beside.max(others);
            }
        }
        true
    }

    /// A test as the queue sees it: its prediction and what keeps it from
    /// a node or from other tests, and where it runs (`queue::Entry`). A UI
    /// rerun runs only on this machine (mitcad#2886); a UI entry with a room
    /// below the cap may go to a node within its room (mitcad#2953).
    fn queue_entry(&self, i: usize) -> queue::Entry {
        let t = &self.tests[i];
        let c = t.candidate();
        let m = t.movable();
        let host = t
            .host()
            .map(|h| self.host_name(h).unwrap_or_else(|| queue::LOCAL.to_owned()));
        let current = match &t.state {
            State::Running(active) => active.process.current(),
            _ => None,
        };
        // The run's tests wait for nodes (`--node-only`, mitcad#4802)
        // within its first seconds, but a rerun, a test lost twice and a
        // fixture's, which keep their placement rules. One that no node
        // could take starts here at once (mitcad#4852). A test labelled
        // node-only waits so over the whole run (mitcad#5268), and so does
        // a test of the run predicted at least `cluster::NODE_WALL`
        // (mitcad#4897).
        let node_only = waits_for_a_node(
            node_only_now(self.o.node_only, self.started.elapsed())
                || node_only_long(self.o.node_only, c.prediction.wall),
            t.def.node_only(),
            t.ui,
            &m,
        );
        // A rerun on a calm host goes only to a node while this machine is
        // not calm (mitcad#7480).
        let only_a_node = t.waiting() && self.not_calm_here(i);
        queue::Entry {
            name: t.def.name.clone(),
            memory: c.prediction.memory,
            cores: c.prediction.cores,
            wall: c.prediction.wall,
            known: c.prediction.known,
            rank: c.rank,
            score: c.score,
            lane: c.lane,
            sensitive: c.sensitive,
            ui: c.ui,
            ui_room: c.ui_room,
            alone: c.alone,
            serial: c.serial,
            locks: t.def.resource_locks.clone(),
            fixture: m.fixture,
            lost: m.lost,
            rerun: m.rerun,
            node_lost: m.node_lost,
            here: t.ui && t.again.is_some(),
            node_only: node_only || only_a_node,
            here_if_no_node: node_only && !only_a_node,
            host,
            current,
            ago: None,
            placed_wall: None,
        }
    }

    /// This run's rules for the queue (`queue::Rules`): its limits, its
    /// budget (the free budget's cap and reserve) and the machine now.
    fn queue_rules(&self) -> queue::Rules {
        queue::Rules {
            budget: self.free.map_or(self.limits.budget, |free| free.cap),
            free_reserve: self.free.map(|free| free.reserve),
            available: sys::available_memory(),
            load: self.load,
            cores: self.limits.cores,
            cpu_gate: self.limits.cpu_gate,
            sensitive_load: self.limits.sensitive_load,
            sensitive_max: self.limits.sensitive_max,
            ui_max: self.limits.ui_max,
            lane_share: self.limits.lane_share,
            max_parallel: self.limits.max_parallel,
            memory_floor: self.limits.memory_floor,
            node_reserve: self
                .cluster
                .as_ref()
                .map_or(self.o.node_reserve, |c| c.reserve),
            local_first: self.local_first,
            full_cores: self.limits.full_cores,
            // The service measures it itself (mitcad#7341).
            measured: None,
        }
    }

    /// Starts what this run's own rules allow now: on the nodes first (with
    /// cluster nodes), else here.
    fn start_by_own_rules(&mut self) {
        loop {
            let mut harnesses = 0;
            let mut desktop_running = false;
            for test in self.tests.iter().filter(|test| test.running()) {
                harnesses += usize::from(crate::macos_policy::labelled(
                    &test.def,
                    crate::macos_policy::HARNESS_LABEL,
                ));
                desktop_running |= crate::macos_policy::uses_desktop(&test.def);
            }
            let ready: Vec<usize> = (0..self.tests.len())
                .filter(|&i| {
                    self.ready(i)
                        && crate::macos_policy::admits_aqua(
                            &self.tests[i].def,
                            harnesses,
                            desktop_running,
                        )
                })
                .collect();
            if ready.is_empty() {
                break;
            }
            // Nodes first (mitcad#2870): a node that admits a ready test
            // takes it before this machine is asked.
            let nodes_first = self.nodes_first();
            if nodes_first && self.start_on_node(&ready) {
                continue;
            }
            let running = self.running_on(0);
            let chosen = match self.o.mode {
                Mode::Measure => ready.iter().copied().find(|&i| {
                    let c = self.tests[i].candidate();
                    schedule::admit_fixed(&c, &running, self.jobs).is_ok()
                }),
                Mode::Schedule => {
                    let available = sys::available_memory();
                    if self.free.is_some() {
                        let budget = self.free_budget_now(available);
                        self.limits.budget = budget;
                        if let Some(free) = &mut self.free {
                            free.note(budget);
                        }
                    }
                    let now = Now {
                        load: self.load,
                        available,
                        lane_waiting: self.lane_waiting(),
                    };
                    let refusals: Vec<_> = ready
                        .iter()
                        .map(|&i| {
                            if self.not_calm_here(i) {
                                return Err(schedule::Refusal::Sensitive);
                            }
                            let c = self.tests[i].candidate();
                            schedule::admit(&c, &running, &now, &self.limits)
                        })
                        .collect();
                    // The first claim on memory (mitcad#2177): the tests
                    // ranked below the claimant leave it its room.
                    let all: Vec<Candidate> =
                        ready.iter().map(|&i| self.tests[i].candidate()).collect();
                    let cap = self.free.map_or(self.limits.budget, |free| free.cap);
                    let claim = schedule::claimant(&all, &refusals, cap);
                    let mut held = false;
                    let admissible: Vec<usize> = ready
                        .iter()
                        .enumerate()
                        .filter(|&(k, _)| refusals[k].is_ok())
                        .filter(|&(k, _)| match claim {
                            Some(h) if h != k => {
                                let room =
                                    schedule::leaves_room(&all[k], &all[h], &running, &self.limits);
                                held |= !room;
                                room
                            }
                            _ => true,
                        })
                        .map(|(_, &i)| i)
                        .collect();
                    // Reported only for a claimant that waits (one that may
                    // start now goes in this decision).
                    if let Some(h) = claim.filter(|&h| held && refusals[h].is_err()) {
                        let at = self.started.elapsed().as_secs_f64();
                        self.claims.entry(ready[h]).or_insert(at);
                    }
                    // With the nodes first, what only this machine can run
                    // goes before what no node takes now (mitcad#2870).
                    let admissible = if nodes_first {
                        let (hosts, caps) = self.node_hosts();
                        let movable: Vec<Movable> = admissible
                            .iter()
                            .map(|&i| self.movable_now(i, &hosts, &caps))
                            .collect();
                        cluster::here_first(&movable, &self.node_caps())
                            .into_iter()
                            .map(|k| admissible[k])
                            .collect()
                    } else if self.nodes_up() {
                        // With this machine first (`--local-first`) a test
                        // labelled node-only still waits for a node, unless
                        // none could take it (mitcad#5268).
                        let caps = self.node_caps();
                        admissible
                            .into_iter()
                            .filter(|&i| {
                                let t = &self.tests[i];
                                let m = t.movable();
                                !waits_for_a_node(false, t.def.node_only(), t.ui, &m)
                                    || cluster::stays_here(&m, &caps)
                            })
                            .collect()
                    } else {
                        admissible
                    };
                    let candidates: Vec<Candidate> = admissible
                        .iter()
                        .map(|&i| self.tests[i].candidate())
                        .collect();
                    let picked = schedule::pick(&candidates, &running, &now, &self.limits);
                    picked.map(|k| admissible[k])
                }
            };
            let Some(i) = chosen else {
                // Nothing more starts here: with this machine first
                // (`--local-first`) a cluster node may take one of the
                // ready tests now (mitcad#2843).
                if !nodes_first && self.o.mode == Mode::Schedule && self.start_on_node(&ready) {
                    continue;
                }
                break;
            };
            self.start(i, 0);
        }
    }

    /// Starts a test on a host: 0 here, `n + 1` on the cluster's node `n`
    /// (through ssh, `remote`).
    fn start(&mut self, i: usize, host: usize) {
        self.seq += 1;
        // A test labelled node-only that starts here in a run with nodes
        // says why in one line (mitcad#5268); not a UI entry's rerun, which
        // runs only here (mitcad#2886).
        let t = &self.tests[i];
        if host == 0
            && t.def.node_only()
            && !(t.ui && t.again.is_some())
            && self.cluster.as_ref().is_some_and(|c| !c.nodes.is_empty())
        {
            let largest = self.node_caps().into_iter().max().unwrap_or(0);
            let line = node_only_here_line(&t.def.name, &t.movable(), self.nodes_up(), largest);
            println!("{line}");
        }
        // A cargo test build's messages are read from its start on
        // (mitcad#2906): its file is emptied first.
        let messages = messages_dir(&self.out, &self.tests[i].def.name);
        if let Some(watch) = self.watches.get_mut(&i) {
            let file = messages.join(format!("{}.json", watch.profile));
            if fs::create_dir_all(&messages).is_ok() && fs::write(&file, "").is_ok() {
                watch.restart(&file);
            }
        }
        // A node's tests are limited within its memory.
        let node = host.checked_sub(1).and_then(|n| {
            let node = self.cluster.as_ref()?.nodes.get(n)?;
            let total = node.reading().map_or(0, |(_, r)| r.total);
            Some((node.listed.ip.clone(), (total as f64 * 0.95) as u64))
        });
        let ceiling = node.as_ref().map_or(self.ceiling, |(_, ceiling)| *ceiling);
        let t = &self.tests[i];
        let limit = match self.o.mode {
            Mode::Schedule => {
                let facts = LimitFacts {
                    rerun: t.rerun.is_some(),
                    ..t.limit_facts
                };
                schedule::memory_limit(&facts, self.o.limit_factor, ceiling)
            }
            Mode::Measure => None,
        };
        // A rerun's log beside the first attempt's.
        let suffix = if t.calm_rerun || t.timed_out.is_some() {
            ".calm"
        } else if t.rerun.is_some() {
            ".rerun"
        } else {
            ""
        };
        let log = self
            .logs
            .join(format!("{}{suffix}.log", file_name(&t.def.name)));
        let config = self.o.config.as_deref();
        let mut spec = sys::Spec {
            program: self.o.ctest.clone(),
            args: ctest::run_args(&self.build, config, &t.def.name),
            log: log.clone(),
            limit,
            seq: self.seq,
            cgroup: self.cgroup || node.is_some(),
            env: self.test_env(i, host),
            cwd: None,
        };
        // Its processes' tag: a crash's core dump is found by it, here or
        // on the node (mitcad#5742).
        let core_tag = crash::new_tag(self.seq);
        spec.env.push((crash::TAG.to_owned(), core_tag.clone()));
        // No folder for its dumps from the runner's own environment (an
        // outer runner's); its own temporary folder's below, the node's
        // there (mitcad#5782).
        spec.env.push((crash::DIR.to_owned(), String::new()));
        let begun = SystemTime::now();
        // A TIMEOUT carries the build's time scale already (cmake/TestTimeScale.cmake).
        let timeout = t
            .def
            .timeout
            .unwrap_or(DEFAULT_TIMEOUT * f64::from(self.time_scale.configured));
        // A test here gets a temporary folder of its own (Linux), removed
        // when the test has ended (mitcad#4615, `scratch`); a test on a node
        // gets one from the node's side.
        let mut time_limit = None;
        let scratch = match &node {
            None => scratch::for_a_test_here(self.seq),
            Some(_) => None,
        };
        if let Some(scratch) = &scratch {
            // With the folder where its crashes' dumps may go (mitcad#5782).
            spec.env.extend(crash::scratch_vars(scratch));
            // ctest's `Testing/` in that folder too, not in the build tree
            // (mitcad#5011: a corpus step's runner on a node runs its tests
            // here, on the shared file system); the node's side does the
            // same for a test on a node. When it cannot be made, the test
            // runs as before, as it does without a folder of its own.
            // The test's time limit is then kept here, not by its ctest
            // (W-144, `limit`).
            let limit = (timeout > 0.0).then_some((t.def.name.as_str(), timeout));
            let folder = scratch.path();
            if let Ok(Some(args)) =
                ctest::own_test_dir(&spec.program, &spec.args, &self.cwd, folder, limit)
            {
                spec.args = args;
                time_limit = limit.map(|(_, seconds)| TimeLimit::new(seconds));
            }
        }
        let spawned = match &node {
            None => sys::spawn(&spec).map(|p| Proc::Here(Box::new(p))),
            Some((address, _)) => {
                let mut job = remote::Job::of(&spec, self.cwd.clone());
                job.timeout = (timeout > 0.0).then_some(timeout);
                job.test = Some(t.def.name.clone());
                // What the node waits to see before it starts the test
                // (mitcad#2906): a crate's test's binaries, linked here a
                // moment ago, and the program; each at least as new as
                // seen here (mitcad#3021).
                let program = Path::new(&spec.program);
                if program.is_absolute() && program.exists() {
                    job.need(program.to_owned());
                }
                for file in crates::reads(&t.def.command, &spec.env) {
                    job.need(file);
                }
                let mut reply = log.clone().into_os_string();
                reply.push(".node");
                Remote::spawn(address, &job, Path::new(&reply))
                    .map(|remote| Proc::Node(Box::new(remote)))
            }
        };
        match spawned {
            Ok(process) => {
                if let Some(node) = host
                    .checked_sub(1)
                    .and_then(|n| self.cluster.as_mut()?.nodes.get_mut(n))
                {
                    node.started += 1;
                }
                let start = Instant::now();
                let given_up = if host > 0 || time_limit.is_some() {
                    limit::given_up(timeout)
                } else {
                    timeout + GRACE
                };
                let deadline = (timeout > 0.0).then(|| start + Duration::from_secs_f64(given_up));
                let active = Active {
                    process,
                    host,
                    start,
                    started_at: self.started.elapsed().as_secs_f64(),
                    limit,
                    log,
                    load_sum: 0.0,
                    share_sum: 0.0,
                    samples: 0,
                    timeout,
                    time_limit,
                    deadline,
                    stopped: false,
                    late: false,
                    beside: 0,
                    scratch,
                    core_tag,
                    begun,
                };
                self.tests[i].state = State::Running(Box::new(active));
                if self.tests[i].ui {
                    self.count_ui_beside();
                }
            }
            Err(e) if host > 0 => {
                // ssh did not start: the node is left out, the test waits
                // to run again (mitcad#2870).
                let reason = format!("cannot start ssh: {e}");
                self.leave_out(host - 1, &reason);
                let name = self.host_name(host).unwrap_or_default();
                self.tests[i].lost = Some(name);
                self.tests[i].losses += 1;
            }
            Err(e) => {
                // ctest did not start: the environment's fault.
                let at = self.started.elapsed().as_secs_f64();
                let note = format!("cannot start {}: {e}", self.o.ctest);
                if self.tests[i].calm_rerun {
                    self.end_calm_rerun(i, &format!("not told: {note}"));
                    return;
                }
                if self.tests[i].timed_out.is_some() {
                    self.end_timeout_rerun(i, &note);
                    return;
                }
                let t = &mut self.tests[i];
                t.state = State::Done;
                t.outcome = Some(Outcome {
                    note,
                    ..t.base_outcome(ResultKind::Environment, at)
                });
                self.finished += 1;
                self.report_finished(i);
            }
        }
    }

    /// The tables of a corpus test's files (`corpus`): the one it reads,
    /// its files' last times from the profiles, and the one it appends its
    /// children's runs to (only when the run records).
    fn corpus_tables(&self, i: usize) -> (PathBuf, PathBuf) {
        let dir = self.out.join("corpus");
        let name = file_name(&self.tests[i].def.name);
        (
            dir.join(format!("{name}.files.tsv")),
            dir.join(format!("{name}.runs.tsv")),
        )
    }

    fn records_files(&self) -> bool {
        self.o.record && self.profiles.is_some()
    }

    /// The variables of a test's ctest: a planned corpus test's children
    /// and their limit, and for every corpus test the tables of its files
    /// (written here, the record emptied).
    fn test_env(&self, i: usize, host: usize) -> Vec<(String, String)> {
        let t = &self.tests[i];
        let mut env = t.env.clone();
        if crate::macos_policy::labelled(&t.def, crate::macos_policy::CARGO_LABEL) {
            let caller = std::env::var("CARGO_BUILD_JOBS").ok();
            let reserve = self.free.as_ref().map_or_else(
                || options::default_reserve(self.machine.memory),
                |free| free.reserve,
            );
            let room = sys::available_memory().unwrap_or(0).saturating_sub(reserve);
            env.push((
                "CARGO_BUILD_JOBS".into(),
                crate::macos_policy::cargo_jobs(caller.as_deref(), room).to_string(),
            ));
        }
        // The crates' tests by crate (mitcad#2906): a cargo test build of
        // the run writes its messages into a folder of its own, read while
        // it runs; a crate's test that starts before its build has ended, or
        // after it did not pass, reads its crate's table of test binaries,
        // never the build's list: only a passed build writes that.
        if self.watches.contains_key(&i) {
            let dir = messages_dir(&self.out, &t.def.name);
            env.push((
                crates::MESSAGES.to_owned(),
                dir.to_string_lossy().into_owned(),
            ));
        }
        if let Some((b, package)) = &t.crate_run
            && (!self.tests[*b].done() || self.did_not_pass(*b))
            && let Some(table) = self.tables.get(b).and_then(|tables| tables.get(package))
        {
            env.push((
                crates::BINARIES.to_owned(),
                table.to_string_lossy().into_owned(),
            ));
        }
        if !t.corpus {
            return env;
        }
        // The free budget's reserve holds the children too, each checked
        // against the available memory before it starts (unless the caller
        // set one).
        let caller_reserve = std::env::var_os(corpus::RESERVE).is_some();
        let node_reserve = self
            .cluster
            .as_ref()
            .map(|c| c.reserve)
            .filter(|_| host > 0);
        if let Some(reserve) = node_reserve {
            // On a node its children keep the node's reserve.
            env.push((corpus::RESERVE.to_owned(), reserve.to_string()));
        } else if let Some(free) = self.free.as_ref().filter(|_| !caller_reserve) {
            env.push((corpus::RESERVE.to_owned(), free.reserve.to_string()));
        }
        let (files, runs) = self.corpus_tables(i);
        if let Some(dir) = files.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let path = |p: &PathBuf| p.to_string_lossy().into_owned();
        if !t.files.is_empty() && fs::write(&files, corpus::table(&t.files)).is_ok() {
            env.push((corpus::FILES.to_owned(), path(&files)));
        }
        if self.records_files() && fs::write(&runs, "").is_ok() {
            env.push((corpus::RECORD.to_owned(), path(&runs)));
        }
        env
    }

    /// The runs a corpus test's children recorded, kept for the profiles;
    /// when it passed without any although it has files, it imports in one
    /// process now and its files go (`corpus::one_process`). The seconds its
    /// children took together, for its own run (`corpus::child_seconds`):
    /// of a run that ended by itself only, as one stopped halfway used CPU
    /// time its rows do not have.
    fn take_file_runs(
        &mut self,
        i: usize,
        kind: ResultKind,
        wall: f64,
        waited: f64,
    ) -> Option<f64> {
        if !self.tests[i].corpus || !self.records_files() {
            return None;
        }
        let passed = kind == ResultKind::Passed;
        let (_, runs) = self.corpus_tables(i);
        let text = fs::read_to_string(&runs).unwrap_or_default();
        let mut rows = corpus::parse_record(&text, unix_now());
        let t = &self.tests[i];
        let jobs = t
            .env
            .iter()
            .find(|(name, _)| name == corpus::JOBS)
            .map(|(_, value)| value.clone())
            .or_else(|| std::env::var(corpus::JOBS).ok())
            .and_then(|value| value.trim().parse::<usize>().ok());
        let declared = corpus::declared_count(&t.def.environment);
        let seconds = (passed || kind == ResultKind::Failed)
            .then(|| corpus::child_seconds(&rows, declared, jobs, wall))
            .flatten();
        if !rows.is_empty() || corpus::one_process(passed, rows.len(), t.files.len(), jobs) {
            let name = t.def.name.clone();
            // A file's time without its share of the test's wait for a
            // processor (W-144).
            let share = (waited / wall.max(0.01)).clamp(0.0, 1.0);
            for (key, row) in &mut rows {
                if let Some(last) = t.files.get(key) {
                    row.wall = profile::own_wall(row.wall, row.wall * share, last.wall);
                }
            }
            self.file_records.push((name, rows));
        }
        seconds
    }

    /// Measures, classifies and records a test that ended.
    fn finish(&mut self, i: usize, active: Active, exit: sys::Exit, usage: sys::Usage) {
        let wall = active.start.elapsed().as_secs_f64();
        let end = self.started.elapsed().as_secs_f64();
        // Lossily: a log in another encoding still has its result line
        // (mitcad#6023).
        let output = ctest::read_log(&active.log);
        let name = self.tests[i].def.name.clone();
        // Stopped here, or for its time limit on its node (W-144).
        let stopped = active.stopped || usage.late;
        let waited = usage.waited.min(wall);
        let seen = Seen {
            status: ctest::parse_status(&output, &name),
            exit_ok: exit.success,
            over_memory: usage.over_memory,
            stopped,
            disk_full: self.disk_low() || ctest::says_disk_full(&output),
        };
        let kind = schedule::classify(&seen);
        let child_seconds = self.take_file_runs(i, kind, wall, waited);
        // Its host's mean load as the profile keeps it, and as the admission
        // counts it, by which it ran under load or not (mitcad#7480).
        let sums = (active.load_sum, active.share_sum);
        let now = host_loads(active.host, self.load, &self.loads_of_nodes());
        let (load, share) = mean_loads(sums, active.samples, now);
        let beside = active.beside;
        let ui = self.tests[i].ui;
        let run = profile::Run {
            when: unix_now().saturating_sub(wall as u64),
            result: kind,
            wall,
            cpu: usage.cpu,
            peak: schedule::recorded_peak(kind, usage.peak, active.limit),
            load,
            limit: active.limit,
            beside: ui.then_some(beside),
            child_seconds,
            rerun_of: self.tests[i].failed_at,
            waited: (waited > 0.0).then_some(waited),
        };
        if self.tests[i].calm_rerun {
            let calm = share < self.o.sensitive_load;
            let told = calm_rerun_told(kind, active.stopped && !active.late, calm);
            if told.is_ok() {
                self.records.push((name, run));
            }
            let (Ok(line) | Err(line)) = told;
            self.end_calm_rerun(i, line);
            return;
        }
        // A test built beside the run measured the wait for that work, not
        // its own: its profile keeps the runs that did the work
        // (mitcad#2886). One stopped because the build step beside the run
        // failed (mitcad#2964) measured nothing of its own either.
        let stopped_by_build = self.gate_failed && active.stopped && !active.late;
        if !self.tests[i].built_beside && !stopped_by_build {
            self.records.push((name.clone(), run));
        }
        let scheduling = self.o.mode == Mode::Schedule;
        let host = self.host_name(active.host);
        let t = &mut self.tests[i];
        let own = profile::own_wall(wall, waited, t.predicted.wall);
        let change = profile::big_change(&t.predicted, own, usage.peak);
        if let Some(change) = change.filter(|_| kind.ok()) {
            self.changes.push((name.clone(), change));
        }
        if kind == ResultKind::KilledForMemory && scheduling && t.rerun.is_none() {
            let limit = active.limit.unwrap_or(t.prediction.memory);
            t.rerun = Some(limit);
            t.first = Some(kind);
            let peak = schedule::recorded_peak(kind, usage.peak, active.limit);
            t.prediction.memory = t.prediction.memory.max(peak);
            t.state = State::Waiting;
            let line = format!("{name}: over its memory limit {}", report::size(limit));
            println!("  {line}; rerunning alone without a limit");
            self.append_status(&format!("memory\t{line}"));
            return;
        }
        // A UI entry that failed beside others runs again alone, after the
        // others: a pass then is a contention failure (`concurrency`), which
        // the profiles learn from.
        let failed = matches!(kind, ResultKind::Failed | ResultKind::Timeout);
        let first_try = t.again.is_none() && t.rerun.is_none() && t.timed_out.is_none();
        let opted_in = self.ui_bound.is_some();
        if scheduling && opted_in && ui && failed && beside > 0 && first_try {
            t.again = Some(beside);
            t.first = Some(kind);
            t.failed_at = (kind == ResultKind::Failed).then_some(share);
            t.state = State::Waiting;
            let line = format!("{name}: {} beside {beside} other UI entries", kind.label());
            println!("  {line}; rerunning alone");
            self.append_status(&format!("ui\t{line}"));
            return;
        }
        let mut note = String::new();
        if seen.status.is_none() && !kind.ok() {
            note = match exit.code {
                Some(code) => format!("no result line from ctest (exit {code})"),
                None => "no result line from ctest (killed)".to_owned(),
            };
        }
        if seen.disk_full && kind == ResultKind::Environment {
            note = "the disk was full".to_owned();
        }
        if seen.stopped && !kind.ok() {
            note = if stopped_by_build {
                "stopped by the runner: the build step beside the run failed".to_owned()
            } else {
                limit::stopped_note(active.timeout, wall, waited)
            };
        }
        if let Some(others) = t.again {
            note = format!("rerun alone after failing beside {others} other UI entries");
        }
        if let Some(node) = &t.lost {
            let ran = match &host {
                Some(other) => format!("ran again alone on {other} after its node {node} was lost"),
                None => format!("ran again here after its node {node} was lost"),
            };
            note = if note.is_empty() {
                ran
            } else {
                format!("{note}; {ran}")
            };
        }
        // The result of a rerun after the time limit, with why it ran again
        // (W-133).
        let calm = share < self.o.sensitive_load;
        if t.timed_out.is_some() {
            self.late_reruns.result(Some(kind));
        }
        let threshold = self.o.sensitive_load;
        if let Some(first) = t.timed_out.as_ref().filter(|_| !stopped_by_build) {
            add_note(&mut note, &timeout_rerun_note(first.load, threshold, calm));
        }
        let late = scheduling
            && t.again.is_none()
            && t.timed_out.is_none()
            && self.stop.is_none()
            && !stopped_by_build
            && ran_late(kind, t.alone(), share, threshold);
        let run_again = late.then(|| self.late_reruns.next());
        if run_again == Some(Again::Never) {
            add_note(
                &mut note,
                &format!(
                    "at a load of {share:.2}, not run again alone: none of the first {TIMEOUT_RERUNS} ended in its time either"
                ),
            );
        }
        let mut quotes = if kind.ok() {
            ctest::finding_lines(&output, ctest::QUOTED_FAILURE_LINES)
        } else {
            ctest::failure_lines(&output, ctest::QUOTED_FAILURE_LINES)
        };
        // A crash's backtrace of every thread beside the log (mitcad#5742):
        // read here from the core dump of a test that ran here (a node's
        // side writes its own before it answers), named in the summary.
        if !exit.success && !stopped {
            let prefix = crash::prefix_of(&active.log);
            if active.host == 0 {
                let mut dirs = vec![self.cwd.clone()];
                dirs.extend(active.scratch.as_ref().map(|s| s.path().to_owned()));
                // The ctest's own folder, for a relative `core_pattern`
                // (mitcad#5782).
                dirs.extend(crash::working_dirs(&output));
                crash::collect(
                    &active.core_tag,
                    active.begun,
                    &dirs,
                    &prefix,
                    crash::names_a_crash(&output),
                    &Reader::here(Place::Runner),
                );
            }
            for file in crash::written_since(&prefix, active.begun) {
                quotes.push(format!(
                    "the backtrace of every thread at a crash: {}",
                    file.display()
                ));
            }
        }
        let outcome = Outcome {
            start: active.started_at,
            end,
            wall,
            cpu: usage.cpu,
            peak: usage.peak,
            limit: active.limit,
            log: Some(active.log.clone()),
            note,
            quotes,
            host,
            ..t.base_outcome(kind, end)
        };
        if let Some(again @ (Again::Now | Again::Held)) = run_again {
            self.run_again_after_timeout(i, share, outcome, again == Again::Held);
            return;
        }
        t.outcome = Some(outcome);
        self.finished += 1;
        self.report_finished(i);
        // Whether the load was the cause (mitcad#7480). Not a test others
        // wait for, nor one of a run that records nothing.
        if scheduling
            && first_try
            && self.stop.is_none()
            && self.o.record
            && self.profiles.is_some()
            && self.tests[i].learns_load
            && calm_rerun_due(kind, share, threshold, self.calm_reruns)
            && !self.tests.iter().any(|t| t.before.contains(&i))
        {
            self.run_again_calm(i, share);
        }
    }

    /// The UI entries at once, for the dry run and the run's start.
    fn ui_line(&self) -> String {
        match self.ui_bound {
            Some(bound) => format!(
                "UI entries at most {bound} at once (the bound; each within its room and the memory budget)"
            ),
            None => "UI entries not capped: memory budget only, no rooms (no bound)".to_owned(),
        }
    }

    /// A UI entry started: each running UI entry has the others beside it.
    /// On a cluster (mitcad#2843) the UI entries of the same host only.
    fn count_ui_beside(&mut self) {
        let mut per_host: HashMap<usize, usize> = HashMap::new();
        for t in self.tests.iter().filter(|t| t.ui) {
            if let Some(host) = t.host() {
                *per_host.entry(host).or_default() += 1;
            }
        }
        for t in self.tests.iter_mut().filter(|t| t.ui) {
            if let State::Running(active) = &mut t.state {
                let running = per_host.get(&active.host).copied().unwrap_or(1);
                let others = u32::try_from(running.saturating_sub(1)).unwrap_or(u32::MAX);
                active.beside = active.beside.max(others);
            }
        }
    }

    /// What this run's records tell of its UI entries
    /// (`concurrency::run_facts`), the report's line; the rooms were
    /// learnt with each test's runs (`profile::record`), and the machine's
    /// cap does not change with them (mitcad#2124).
    fn ui_run_line(&self) -> Option<String> {
        let facts = concurrency::run_facts(&self.records);
        (facts.at_once > 0).then(|| concurrency::summary(&facts, self.ui_cap))
    }

    /// One line per finished test, the findings of one that did not fail
    /// under it; failures also to the status file.
    fn report_finished(&self, i: usize) {
        let t = &self.tests[i];
        let Some(o) = &t.outcome else {
            return;
        };
        let total = self.tests.len();
        let cores = o.cpu / o.wall.max(0.01);
        println!(
            "[{:>4}/{total}] {:<17} {:>7.1} s {cores:>5.1} cores {:>9}  {}",
            self.finished,
            o.kind.label(),
            o.wall,
            report::size(o.peak),
            o.name
        );
        if o.kind.ok() {
            // A pass after the time limit says so (W-133).
            if o.over_time {
                println!("       {}: {}", o.name, o.note);
                self.append_status(&format!("again\t{}: {}", o.name, o.note));
            }
            for quote in &o.quotes {
                println!("       | {quote}");
            }
            return;
        }
        let lane = if o.lane { "priority lane" } else { "" };
        let log = o.log.as_ref().map(|p| p.display().to_string());
        let log = log.unwrap_or_default();
        if !o.note.is_empty() {
            println!("       {}: {}", o.name, o.note);
        }
        if !log.is_empty() {
            println!("       log: {log}");
        }
        for quote in &o.quotes {
            println!("       | {quote}");
        }
        let kind = o.kind.label();
        let line = format!("{kind}\t{}\t{lane}\t{log}\t{}", o.name, o.note);
        self.append_status(&line);
    }

    /// Adds the runs recorded since the last save to the profile file, and
    /// the corpus tests' file runs.
    fn save(&mut self) {
        if !self.o.record {
            return;
        }
        let Some(path) = &self.profiles else {
            return;
        };
        if self.saved < self.records.len() {
            let runs = &self.records[self.saved..];
            let load = self.o.sensitive_load;
            // The corpus tests keep no timing-sensitive mark (mitcad#5631).
            let untimed: Vec<String> = self
                .tests
                .iter()
                .filter(|t| t.corpus)
                .map(|t| t.def.name.clone())
                .collect();
            match profile::save_runs(path, runs, &self.machine, load, &untimed) {
                Ok(()) => self.saved = self.records.len(),
                Err(e) => eprintln!("testrun: {e}"),
            }
        }
        if self.saved_files < self.file_records.len() {
            let rows = &self.file_records[self.saved_files..];
            match profile::save_files(path, rows, unix_now()) {
                Ok(()) => self.saved_files = self.file_records.len(),
                Err(e) => eprintln!("testrun: {e}"),
            }
        }
    }

    /// Writes the end report and the results; the exit status. `ui`: what
    /// the run taught of the UI entries at once.
    fn finish_report(&self, ui: Option<&str>) -> i32 {
        let outcomes: Vec<Outcome> = self
            .tests
            .iter()
            .map(|t| t.outcome.clone().unwrap_or_default())
            .collect();
        let s = &self.samples;
        let per = |sum: f64, time: f64| if time > 0.0 { sum / time } else { 0.0 };
        let used = per(s.memory_used, s.memory_time);
        let mean_memory_used = (s.memory_time > 0.0).then_some(used);
        // The free budget: the report's budget is its cap, its line tells
        // what it was over the run.
        let free = self.free.map(|free| {
            let mean = (s.budget_time > 0.0).then(|| per(s.budget_sum, s.budget_time) as u64);
            free.line(mean)
        });
        let budget = self.free.map_or(self.limits.budget, |free| free.cap);
        let claims: Vec<(usize, f64)> = self.claims.iter().map(|(&i, &at)| (i, at)).collect();
        let claims = report::claims_line(&outcomes, &claims);
        // The release's skipped tests (a stale table of an earlier run goes).
        let release = self.release.as_ref().map(fingerprint::Plan::text);
        let table = self.out.join(fingerprint::SKIPPED_TABLE);
        match &self.release {
            Some(plan) => {
                let _ = fs::write(&table, plan.table());
            }
            None => {
                let _ = fs::remove_file(&table);
            }
        }
        let elapsed = self.started.elapsed().as_secs_f64();
        // Each host's tests, CPU time and busy share (mitcad#2870).
        let cluster = self.cluster.as_ref().map(|cluster| {
            let nodes: Vec<String> = cluster
                .nodes
                .iter()
                .map(|n| n.listed.host.clone())
                .collect();
            format!(
                "{}\n{}\n{}",
                cluster.report(),
                cluster::placement_line(self.local_first),
                report::hosts_lines(&outcomes, elapsed, &nodes)
            )
        });
        // The placement through the cluster's test queue (mitcad#2906).
        let cluster = match (cluster, &self.queue_note) {
            (Some(text), Some(note)) => Some(format!("{text}\n{note}")),
            (None, Some(note)) => Some(note.clone()),
            (text, None) => text,
        };
        let summary = Summary {
            mode: self.mode_name(),
            method: sys::method(self.cgroup),
            elapsed,
            cores: self.machine.cores,
            memory: self.machine.memory,
            budget,
            mean_load: per(s.load, s.time),
            mean_memory_used,
            outcomes: &outcomes,
            changes: &self.changes,
            stop: self.stop.as_deref(),
            profiles: self.profiles.as_deref().filter(|_| self.o.record),
            ui,
            free: free.as_deref(),
            release: release.as_deref(),
            claims: claims.as_deref(),
            cluster: cluster.as_deref(),
        };
        let text = report::render(&summary);
        println!("\n{text}");
        let _ = fs::write(self.out.join("report.txt"), &text);
        // With cluster nodes each test's host (mitcad#2843).
        let table = report::results_tsv(&outcomes, self.cluster.is_some());
        let _ = fs::write(self.out.join("results.tsv"), table);
        let failures = report::failures_tsv(&outcomes);
        let _ = fs::write(self.out.join("failures.tsv"), failures);
        // The UI entries' steps over 1 s from their logs (mitcad#5740).
        let slow: Vec<(String, slow_steps::SlowStep)> = outcomes
            .iter()
            .filter(|o| profile::kind_of(&o.name, &[]) == profile::Kind::Ui)
            .filter_map(|o| o.log.as_ref().map(|log| (o, log)))
            .flat_map(|(o, log)| {
                let text = fs::read(log).unwrap_or_default();
                slow_steps::parse_log(&String::from_utf8_lossy(&text))
                    .into_iter()
                    .map(|step| (o.name.clone(), step))
                    .collect::<Vec<_>>()
            })
            .collect();
        let _ = fs::write(
            self.out.join(slow_steps::RUN_TABLE),
            slow_steps::table(&slow),
        );
        let ok = outcomes.iter().all(|o| o.kind.ok());
        self.append_status(&format!("finished\t{}", report::counts(&outcomes)));
        if ok { 0 } else { 1 }
    }
}

/// Whether a run's tests are node-only entries of the queue now
/// (`--node-only`, mitcad#4802): within its first `limit` seconds. After
/// them the machine of the runs may take the tests no node took, so that a
/// run never waits for a node without end.
fn node_only_now(limit: Option<u64>, elapsed: Duration) -> bool {
    limit.is_some_and(|seconds| elapsed < Duration::from_secs(seconds))
}

/// Whether a test of a `--node-only` run (`limit`, its seconds, above 0)
/// stays a node-only entry of the queue past those seconds (mitcad#4897):
/// one predicted at least `cluster::NODE_WALL` (`wall`). Past them such a
/// test was a plain entry that still waited for a node
/// (`cluster::for_a_node`, mitcad#4906), so the machine of the runs did not
/// take it, but the queue held no node for it either (neither a long nor a
/// heavy entry, `World::hold_for_long`): `iam.corpus` (155 to 216 s, 3.2 to
/// 3.8 cores) waited on nodes kept busy by the check's ctest and UI steps
/// until every other corpus test had ended, and started 790 to 1402 s into
/// the corpus step in bundle-dev-1129, -1132, -1136 and -1157 (the step 972
/// to 1589 s). As a node-only entry the queue holds a node for it (the one
/// whose entries end first), and one no node could take still starts here
/// at once (`World::strand`). The shorter tests may still go to the machine
/// of the runs past the seconds when no node will take them (those with a
/// history, mitcad#7329; the others whenever none takes them now), so that
/// the run never waits for a node without end.
fn node_only_long(limit: Option<u64>, wall: f64) -> bool {
    limit.is_some_and(|seconds| seconds > 0) && wall >= cluster::NODE_WALL
}

/// Whether a test waits for a node and never starts on the machine of the
/// run (`queue::Entry::node_only`): the run's tests within its node-only
/// seconds (`run`: `--node-only`, mitcad#4802) but its UI entries, or a test
/// labelled node-only (`labelled`, mitcad#5268), a UI entry too
/// (mitcad#7279: `app.ui-linux-tutorials-hold` took 35 and 56 s on the
/// machine of the runs at a load of 0.96 and 0.98, 18 s on a node); not a
/// fixture's setup or cleanup, a rerun or a test lost twice, which keep
/// their own placement rules (`cluster::Movable`).
fn waits_for_a_node(run: bool, labelled: bool, ui: bool, m: &Movable) -> bool {
    (labelled || (run && !ui)) && !m.fixture && !m.lost && !m.rerun && !m.node_lost
}

/// The line of a test labelled node-only that starts on the machine of the
/// run in a run with nodes (mitcad#5268): why. A node that could take it
/// gets it; so it starts here only when none could (the strand rule,
/// mitcad#4852) or it keeps to this machine anyway.
fn node_only_here_line(name: &str, m: &Movable, nodes_up: bool, largest_room: u64) -> String {
    let why = if m.fixture {
        "it sets up or cleans up a fixture".to_owned()
    } else if m.lost {
        "it lost its node twice".to_owned()
    } else if m.alone {
        "it runs alone across the hosts (RUN_SERIAL)".to_owned()
    } else if !nodes_up {
        "no node of the run takes tests".to_owned()
    } else if m.node_lost || m.rerun {
        "a rerun no idle node took".to_owned()
    } else {
        format!(
            "no node could take it ({} predicted, the largest node's room {})",
            report::size(m.memory),
            report::size(largest_room)
        )
    };
    format!("testrun: {name} is labelled node-only but runs on this machine: {why}")
}

/// A test as the rule of the last tests left sees it (`last_left`,
/// mitcad#5652).
#[derive(Clone, Copy, Debug, Default)]
struct Left {
    running: bool,
    /// Waiting, with what it waits for done (`Runner::ready`).
    ready: bool,
    /// It waits for an empty host: it runs alone (RUN_SERIAL, a rerun
    /// after its memory limit or after failing beside other UI entries) or
    /// it is a rerun that waits for an idle node.
    alone: bool,
    /// Labelled node-only, with a node that could hold it
    /// (`Runner::waits_for_its_node`): it does not start here.
    for_a_node: bool,
    rank: f64,
}

/// The last tests left (mitcad#5652): when nothing of the run runs on any
/// host, the ready test that waits for an empty host ranked highest (the
/// first of equals); None while anything of the run runs or no such test
/// is ready. The other tests keep their placement: they need no empty host,
/// or they wait for a node (`Left::for_a_node`).
fn last_left(tests: &[Left]) -> Option<usize> {
    if tests.iter().any(|t| t.running) {
        return None;
    }
    let mut best: Option<usize> = None;
    for (i, t) in tests.iter().enumerate() {
        if t.ready && t.alone && !t.for_a_node && best.is_none_or(|b| t.rank > tests[b].rank) {
            best = Some(i);
        }
    }
    best
}

/// The waiting clock of the last tests left (mitcad#5652): `since` (seconds
/// from the run's start) is set at the first decision that finds such a
/// test (`found`, `last_left`) and cleared at one that finds none; once it
/// has waited `LAST_WAIT`, the test to start here now (and the clock is
/// cleared).
fn last_left_due(since: &mut Option<f64>, found: Option<usize>, now: f64) -> Option<usize> {
    let Some(i) = found else {
        *since = None;
        return None;
    };
    let start = *since.get_or_insert(now);
    if now - start < LAST_WAIT {
        return None;
    }
    *since = None;
    Some(i)
}

/// A node's load as the profiles keep it (the share of its threads busy, by
/// which `profile::calm_runs` tells a test's own length) and as the admission
/// counts it (`cluster::Reading::cpu_share`, the share of what its processor
/// runs at full speed). `--sensitive-load` is a limit of the second: a node
/// that runs 11.5 of its 20 threads at full speed is full with 0.58 of its
/// threads busy, and a test that failed there failed under load (mitcad#7480).
fn node_loads(reading: &cluster::Reading) -> (f64, f64) {
    (reading.load, reading.cpu_share())
}

/// The loads (`node_loads`) of the host a test runs on: of node `host - 1`,
/// or of this machine (`here`, both the same) for host 0.
fn host_loads(host: usize, here: f64, nodes: &[(f64, f64)]) -> (f64, f64) {
    match host.checked_sub(1) {
        Some(n) => nodes.get(n).copied().unwrap_or((0.0, 0.0)),
        None => (here, here),
    }
}

/// The mean loads of a test's host over its run, from the `sums` of its
/// `samples`; of a test that ended before the first one (within a `TICK`)
/// its host's loads `now`. Those were this machine's also for a test on a
/// node, so a short rerun on a calm node told nothing while this machine was
/// loaded (mitcad#7664).
fn mean_loads(sums: (f64, f64), samples: u32, now: (f64, f64)) -> (f64, f64) {
    if samples == 0 {
        return now;
    }
    let samples = f64::from(samples);
    (sums.0 / samples, sums.1 / samples)
}

/// Whether a test that ended so runs again on a calm host (mitcad#7480):
/// it failed at a mean load of at least `threshold`, and the run has run
/// fewer than `CALM_RERUNS` (`before`) again. A time limit or a memory limit
/// marks no test, as before.
fn calm_rerun_due(kind: ResultKind, load: f64, threshold: f64, before: usize) -> bool {
    kind == ResultKind::Failed && load >= threshold && before < CALM_RERUNS
}

/// Whether a test that ended so runs once more with nothing beside it (W-133,
/// W-144): it went over its time limit, and it had not run `alone` on its host
/// anyway, or that was at a mean load of at least `threshold` by other work, as
/// the admission counts it (`node_loads`).
fn ran_late(kind: ResultKind, alone: bool, load: f64, threshold: f64) -> bool {
    kind == ResultKind::Timeout && (!alone || load >= threshold)
}

/// The note of a rerun's result after a time limit at a load of `load`, on a
/// full host from `threshold` (`--sensitive-load`) on; `calm`: the rerun's own
/// mean load was below that.
fn timeout_rerun_note(load: f64, threshold: f64, calm: bool) -> String {
    let full = if load >= threshold {
        " on a full host"
    } else {
        ""
    };
    let loaded = if calm {
        ""
    } else {
        ", on a host that other work loaded"
    };
    format!(
        "stopped once at its time limit{full} (load {load:.2}), then run again alone{loaded}, and that result counts"
    )
}

/// Adds a sentence to a test's note.
fn add_note(note: &mut String, more: &str) {
    if !note.is_empty() {
        note.push_str("; ");
    }
    note.push_str(more);
}

/// What a rerun on a calm host told, from how it ended; as an error why it
/// tells nothing: `stopped` by the runner, its environment's fault, or its
/// host did not stay calm (`calm`: its own mean load below
/// `--sensitive-load`), where a test sensitive to load fails again too.
fn calm_rerun_told(
    kind: ResultKind,
    stopped: bool,
    calm: bool,
) -> Result<&'static str, &'static str> {
    match kind {
        _ if stopped => Err("not told: it was stopped"),
        _ if !calm => Err("not told: its host did not stay calm"),
        ResultKind::Passed => Ok("passed, so the load was the cause"),
        ResultKind::Failed | ResultKind::Timeout => Ok("failed again, so not by the load"),
        _ => Err("not told: it did not run to its end"),
    }
}

/// The clock of the reruns on a calm host (mitcad#7480): `since` (seconds
/// from the run's start) is set at the first decision that finds only them
/// left (`only_they`) and cleared at one that does not; whether they have
/// been the last for `wait` (`CALM_RERUN_WAIT`, or `TIMEOUT_RERUN_WAIT` with
/// one after a time limit among them). A calm host may never come while
/// other checks keep every host busy.
fn calm_reruns_over(since: &mut Option<f64>, only_they: bool, now: f64, wait: f64) -> bool {
    if !only_they {
        *since = None;
        return false;
    }
    now - *since.get_or_insert(now) >= wait
}

/// The run's line when it starts one of its last tests left here itself
/// (mitcad#5652).
fn last_left_line(name: &str) -> String {
    format!(
        "{name}: waited {LAST_WAIT:.0} s for a host to run it alone with nothing else of the run running; starting it here"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tests_wait_for_nodes_only_within_the_node_only_seconds() {
        assert!(!node_only_now(None, Duration::ZERO));
        assert!(node_only_now(Some(300), Duration::from_secs(299)));
        assert!(!node_only_now(Some(300), Duration::from_secs(300)));
        assert!(!node_only_now(Some(0), Duration::ZERO));
    }

    #[test]
    fn a_long_test_of_a_node_only_run_stays_node_only_past_its_seconds() {
        // mitcad#4897: `iam.corpus`, predicted 155 to 186 s, waited unheld
        // past the node-only seconds; it stays a node-only entry now, a test
        // below `NODE_WALL` does not, nor a run without --node-only.
        assert!(node_only_long(Some(300), 154.7));
        assert!(node_only_long(Some(300), cluster::NODE_WALL));
        assert!(!node_only_long(Some(300), cluster::NODE_WALL - 1.0));
        assert!(!node_only_long(None, 600.0));
        assert!(!node_only_long(Some(0), 600.0));
        // Past the seconds the run's decision is the two together, and a
        // rerun or a fixture's test keeps its own rules either way.
        let past = Duration::from_secs(301);
        let waits = |wall: f64, m: &Movable| {
            waits_for_a_node(
                node_only_now(Some(300), past) || node_only_long(Some(300), wall),
                false,
                false,
                m,
            )
        };
        let plain = Movable::default();
        assert!(waits(154.7, &plain));
        assert!(!waits(44.5, &plain));
        let rerun = Movable {
            rerun: true,
            ..plain
        };
        assert!(!waits(154.7, &rerun));
    }

    #[test]
    fn a_test_labelled_node_only_waits_for_a_node_but_keeps_its_own_rules() {
        // mitcad#5268: the label makes a plain test a node-only entry over
        // the whole run; a fixture's test, a rerun and a test lost twice
        // keep their placement rules, as under --node-only.
        let plain = Movable::default();
        assert!(waits_for_a_node(false, true, false, &plain));
        assert!(!waits_for_a_node(false, false, false, &plain));
        // mitcad#7279: a labelled UI entry waits too; under --node-only
        // alone a UI entry keeps its own rules.
        assert!(waits_for_a_node(false, true, true, &plain));
        assert!(waits_for_a_node(true, false, false, &plain));
        assert!(!waits_for_a_node(true, false, true, &plain));
        let fixture = Movable {
            fixture: true,
            ..plain
        };
        let lost = Movable {
            lost: true,
            ..plain
        };
        let rerun = Movable {
            rerun: true,
            ..plain
        };
        let node_lost = Movable {
            node_lost: true,
            ..plain
        };
        for m in [fixture, lost, rerun, node_lost] {
            assert!(!waits_for_a_node(false, true, false, &m), "{m:?}");
            assert!(!waits_for_a_node(false, true, true, &m), "{m:?}");
        }
    }

    #[test]
    fn a_node_only_test_that_runs_here_says_why_in_one_line() {
        // mitcad#5268: the strand rule's case names the memory it needs and
        // the largest node's room; the other cases say what keeps it here.
        let big = Movable {
            memory: 20 << 30,
            ..Movable::default()
        };
        let line = node_only_here_line("cli.big", &big, true, 13 << 30);
        assert!(line.starts_with("testrun: cli.big is labelled node-only but runs on this machine: no node could take it ("), "{line}");
        assert!(!line.contains('\n'), "{line}");
        let line = node_only_here_line("cli.big", &big, false, 0);
        assert!(line.ends_with("no node of the run takes tests"), "{line}");
        let fixture = Movable {
            fixture: true,
            ..big
        };
        let line = node_only_here_line("cli.big", &fixture, true, 13 << 30);
        assert!(
            line.ends_with("it sets up or cleans up a fixture"),
            "{line}"
        );
    }

    fn def(name: &str) -> TestDef {
        TestDef {
            name: name.to_owned(),
            available: true,
            ..TestDef::default()
        }
    }

    #[test]
    fn dependencies_and_fixtures_link() {
        let mut build = def("build");
        build.fixtures_setup = vec!["cargo".into()];
        let mut a = def("a");
        a.fixtures_required = vec!["cargo".into()];
        let mut b = def("b");
        b.fixtures_required = vec!["cargo".into()];
        b.depends = vec!["a".into(), "elsewhere".into()];
        let mut clean = def("clean");
        clean.fixtures_cleanup = vec!["cargo".into()];
        let (before, setups) = link(&[build, a, b, clean]);
        assert!(before[0].is_empty());
        assert_eq!(before[1], [0]);
        assert_eq!(before[2], [0, 1]);
        assert_eq!(before[3], [0, 1, 2]);
        assert_eq!(setups[1], [0]);
        assert_eq!(setups[2], [0]);
        assert!(setups[3].is_empty());
    }

    #[test]
    fn siblings_share_a_fixture_or_a_label() {
        let mut a = def("core.model");
        a.fixtures_required = vec!["cargo".into()];
        let mut b = def("core.vcs.rest");
        b.fixtures_required = vec!["cargo".into()];
        b.labels = vec!["vcs".into()];
        let mut c = def("core.vcs.sync");
        c.labels = vec!["vcs".into()];
        let d = def("alone");
        let groups = siblings(&[a, b, c, d]);
        assert_eq!(groups[0], [1]);
        assert_eq!(groups[1], [0, 2]);
        assert_eq!(groups[2], [1]);
        assert!(groups[3].is_empty());
    }

    #[test]
    fn log_names_are_plain() {
        assert_eq!(
            file_name("core.model.sketch-refs"),
            "core.model.sketch-refs"
        );
        assert_eq!(file_name("a/b c:d"), "a_b_c_d");
    }

    #[test]
    fn a_cut_ssh_keeps_an_answering_node_once() {
        // mitcad#3451: ssh exit 255 with an empty reply while the node's
        // agent answers: the node stays and the test runs again.
        let end = remote::parse_reply("", Some(255));
        assert!(matches!(end, remote::End::Cut(_)), "{end:?}");
        assert!(cut_keeps_node(true, 0));
        // The same test cut again, or the agent silent too: a lost node.
        assert!(!cut_keeps_node(true, 1));
        assert!(!cut_keeps_node(false, 0));
        // ssh's own words with exit 255 stay a lost node as before.
        let end = remote::parse_reply("Timeout, server 192.0.2.5 not responding.\n", Some(255));
        assert!(matches!(end, remote::End::Lost(_)), "{end:?}");
    }

    #[test]
    fn a_test_killed_for_memory_as_the_last_one_left_starts_and_the_run_ends() {
        // mitcad#5652: the check's last test went over its memory limit
        // of 12.2 GiB and was set to rerun alone, its prediction raised to
        // that limit. The queue never placed it: a node could hold it by
        // its cap (85 % of 16 GiB), so the machine of the runs left it to
        // the nodes (`cluster::here_first`), but an idle node's budget is
        // its free memory less its reserve (13.3 less 2 GiB), below the
        // prediction, so no node admitted it either; and another check's
        // entry on the machine of the runs refuses a test that runs alone
        // there. The run slept for hours with nothing running.
        const GIB: u64 = 1 << 30;
        let rerun = queue::Entry {
            name: "fake.last".to_owned(),
            memory: 12 * GIB + GIB / 5,
            cores: 1.0,
            wall: 120.0,
            rank: 120.0,
            alone: true,
            rerun: true,
            ..queue::Entry::default()
        };
        let ours = queue::Ask {
            format: queue::FORMAT,
            check: "older".to_owned(),
            since: 100,
            client: "ctest".to_owned(),
            pid: 0,
            hosts: vec!["node-a".to_owned()],
            rules: queue::Rules {
                budget: 48 * GIB,
                available: Some(37 * GIB),
                cores: 16.0,
                max_parallel: 16,
                ..queue::Rules::default()
            },
            ready: vec![rerun],
            running: Vec::new(),
        };
        let node = queue::NodeView {
            name: "node-a".to_owned(),
            ip: "10.0.0.6".to_owned(),
            reading: Some(cluster::Reading {
                total: 16 * GIB,
                available: 13 * GIB + 3 * GIB / 10,
                threads: 20,
                load: 0.0,
                cores: 20.0,
                full_cores: 20.0,
                whole_core_from: 0.0,
                overcommit: crate::processor::Overcommit::default(),
                reserved: 0,
            }),
            age: Duration::ZERO,
            // No idle reading kept (`decide` without the service): the
            // placement by the node's cap alone. The service's idle reading
            // starts it here at once (mitcad#5656, the queue's tests).
            idle_available: None,
        };
        // The node idle and no other check: still not placed.
        let placed = queue::decide(std::slice::from_ref(&ours), std::slice::from_ref(&node));
        assert!(placed.is_empty(), "{placed:?}");
        // Without nodes, another check's entry here keeps it waiting too.
        let mut alone_here = ours.clone();
        alone_here.hosts.clear();
        let mut other = alone_here.clone();
        other.check = "newer".to_owned();
        other.since = 200;
        other.ready.clear();
        other.running = vec![queue::Entry {
            name: "other.running".to_owned(),
            memory: GIB,
            cores: 1.0,
            wall: 600.0,
            host: Some(queue::LOCAL.to_owned()),
            ..queue::Entry::default()
        }];
        let placed = queue::decide(&[alone_here, other], &[]);
        assert!(placed.is_empty(), "{placed:?}");

        // The run, one decision every half second as its loop makes them:
        // the other tests have ended, the rerun is ready and nothing of the
        // run runs. The placement starts nothing; the rule of the last
        // tests left starts it here after `LAST_WAIT`, and the run ends
        // when it has.
        let mut tests = vec![
            Left {
                rank: 300.0,
                ..Left::default()
            },
            Left {
                ready: true,
                alone: true,
                rank: 120.0,
                ..Left::default()
            },
        ];
        let mut since = None;
        let mut started_at = None;
        let mut now = 0.0;
        let mut ended = false;
        while now < 3600.0 {
            if let Some(at) = started_at
                && now - at >= 120.0
            {
                tests[1].running = false;
                ended = true;
                break;
            }
            if let Some(i) = last_left_due(&mut since, last_left(&tests), now) {
                assert_eq!(i, 1);
                tests[i].ready = false;
                tests[i].running = true;
                started_at = Some(now);
            }
            now += 0.5;
        }
        assert!(ended, "the run never ended");
        assert_eq!(started_at, Some(LAST_WAIT));
        assert_eq!(
            last_left_line("fake.last"),
            "fake.last: waited 60 s for a host to run it alone with nothing else of the run running; starting it here"
        );
    }

    #[test]
    fn a_rerun_on_a_calm_host_never_holds_a_run_up() {
        // mitcad#7480: only a failure under load, and a few of a broken
        // build's many.
        let failed = ResultKind::Failed;
        assert!(calm_rerun_due(failed, 0.7, 0.7, CALM_RERUNS - 1));
        assert!(!calm_rerun_due(failed, 0.99, 0.7, CALM_RERUNS));
        assert!(!calm_rerun_due(failed, 0.69, 0.7, 0));
        assert!(!calm_rerun_due(ResultKind::Timeout, 0.99, 0.7, 0));
        // A node is loaded by what it runs at full speed, not by its threads:
        // with 12 of 20 busy it is full where it runs 11.5 so.
        let json = r#"{"cpu": 60, "cores": [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            "mem": {"total": 1, "available": 1}}"#;
        let equal = cluster::parse_reading(json).unwrap();
        let hybrid = cluster::Reading {
            cores: 11.5,
            ..equal
        };
        assert!(!calm_rerun_due(failed, node_loads(&equal).1, 0.7, 0));
        assert!(calm_rerun_due(failed, node_loads(&hybrid).1, 0.7, 0));
        assert_eq!(node_loads(&hybrid).0, node_loads(&equal).0);
        // With other checks keeping every host busy no calm one comes: once
        // only the reruns are left they are given up in time.
        let mut since = None;
        let over = |since: &mut Option<f64>, only_they: bool, now: f64| {
            calm_reruns_over(since, only_they, now, CALM_RERUN_WAIT)
        };
        assert!(!over(&mut since, false, 500.0));
        assert!(!over(&mut since, true, 600.0));
        assert!(!over(&mut since, true, 599.0 + CALM_RERUN_WAIT));
        assert!(!over(&mut since, false, 700.0));
        assert!(!over(&mut since, true, 800.0));
        assert!(over(&mut since, true, 800.0 + CALM_RERUN_WAIT));
        // One stopped so tells nothing, nor one whose host was loaded again:
        // a test sensitive to load fails there too.
        assert!(calm_rerun_told(ResultKind::Timeout, true, true).is_err());
        assert!(calm_rerun_told(failed, false, false).is_err());
        assert!(calm_rerun_told(failed, false, true).is_ok());
    }

    #[test]
    fn a_test_over_its_time_limit_runs_again_alone_and_a_few_first() {
        // W-144: at any load, unless it had its host to itself already.
        let late = ResultKind::Timeout;
        assert!(ran_late(late, false, 0.2, 0.7));
        assert!(!ran_late(late, true, 0.2, 0.7));
        assert!(ran_late(late, true, 0.9, 0.7));
        assert!(!ran_late(ResultKind::Failed, false, 0.9, 0.7));
        // The first ones run again, the others wait for what those tell.
        let mut reruns = LateReruns::default();
        for _ in 0..TIMEOUT_RERUNS {
            assert_eq!(reruns.next(), Again::Now);
        }
        assert_eq!(reruns.next(), Again::Held);
        for _ in 1..TIMEOUT_RERUNS {
            reruns.result(Some(late));
            assert_eq!(reruns.next(), Again::Held);
        }
        // One ended in its time, also with a failure: so do the others run.
        let mut one = reruns;
        one.result(Some(ResultKind::Failed));
        assert!(one.ended && !one.over());
        assert_eq!(one.next(), Again::Held);
        // None did, or the last could not run: a broken build's.
        for last in [Some(late), None] {
            let mut none = reruns;
            none.result(last);
            assert!(none.over());
            assert_eq!(none.next(), Again::Never);
        }
    }

    #[test]
    fn a_test_that_ends_before_a_sample_has_the_load_of_its_own_host() {
        // mitcad#7664: a rerun of a few milliseconds on a calm node, while
        // this machine is at 78 %.
        let nodes = [(0.8, 0.9), (0.05, 0.06)];
        let short = |host| mean_loads((0.0, 0.0), 0, host_loads(host, 0.78, &nodes));
        assert_eq!(short(2), (0.05, 0.06));
        assert_eq!(short(0), (0.78, 0.78));
        // A sampled one has its samples' mean, whatever its host's load now.
        assert_eq!(mean_loads((1.0, 1.5), 2, (0.05, 0.06)), (0.5, 0.75));
    }

    #[test]
    fn the_last_tests_left_wait_only_while_nothing_of_the_run_runs() {
        // mitcad#5652: a test of the run running anywhere, or no ready test
        // that waits for an empty host, keeps the clock stopped; the
        // highest rank goes first; a test that needs no empty host keeps
        // its placement.
        let ready_alone = |rank: f64| Left {
            ready: true,
            alone: true,
            rank,
            ..Left::default()
        };
        let running = Left {
            running: true,
            ..Left::default()
        };
        assert_eq!(last_left(&[ready_alone(1.0), running]), None);
        let plain = Left {
            ready: true,
            rank: 9.0,
            ..Left::default()
        };
        assert_eq!(last_left(&[plain]), None);
        let waiting_on_dependency = Left {
            alone: true,
            ..Left::default()
        };
        assert_eq!(last_left(&[waiting_on_dependency]), None);
        // mitcad#7521: a timed test labelled node-only waits for its node;
        // it went to the machine of the runs here and took over twice as long.
        let for_a_node = Left {
            for_a_node: true,
            ..ready_alone(9.0)
        };
        assert_eq!(last_left(&[for_a_node]), None);
        assert_eq!(
            last_left(&[plain, ready_alone(2.0), ready_alone(5.0), ready_alone(5.0)]),
            Some(2)
        );

        // The clock: set at the first finding, cleared by a decision that
        // finds none, due after `LAST_WAIT` of findings in a row.
        let mut since = None;
        assert_eq!(last_left_due(&mut since, Some(0), 10.0), None);
        assert_eq!(since, Some(10.0));
        assert_eq!(
            last_left_due(&mut since, Some(0), 10.0 + LAST_WAIT - 0.5),
            None
        );
        assert_eq!(last_left_due(&mut since, None, 69.8), None);
        assert_eq!(since, None);
        assert_eq!(last_left_due(&mut since, Some(1), 80.0), None);
        assert_eq!(
            last_left_due(&mut since, Some(1), 80.0 + LAST_WAIT),
            Some(1)
        );
        assert_eq!(since, None);
    }

    #[test]
    fn a_failed_test_whose_log_is_not_utf8_reads_as_failed() {
        // mitcad#6023: a Windows test's output in the console code page
        // (`…` as 0x85, `ß` as 0xDF) made the whole log unreadable, and an
        // ordinary ***Failed read as "no result line" (Environment) without
        // its failure lines.
        let dir = std::env::temp_dir().join(format!("mitcad-testrun-6023-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let seen_in = |log: &Path| {
            let output = ctest::read_log(log);
            let seen = Seen {
                status: ctest::parse_status(&output, "app.unit-1"),
                exit_ok: false,
                over_memory: false,
                stopped: false,
                disk_full: ctest::says_disk_full(&output),
            };
            (schedule::classify(&seen), output)
        };
        let failed = dir.join("failed.log");
        let mut bytes = b"1: ********* Start testing of DialogTest *********\n".to_vec();
        bytes.extend_from_slice(b"1: QDEBUG : DialogTest::title() Gr\xDF\xE9 \x85\n");
        bytes.extend_from_slice(
            b"1: FAIL!  : DialogTest::title() Compared values are not the same\n",
        );
        bytes.extend_from_slice(b"1/1 Test #7: app.unit-1 .......***Failed    2.31 sec\n");
        fs::write(&failed, &bytes).unwrap();
        assert!(String::from_utf8(bytes).is_err());
        let (kind, output) = seen_in(&failed);
        assert_eq!(kind, ResultKind::Failed);
        let quotes = ctest::failure_lines(&output, ctest::QUOTED_FAILURE_LINES);
        assert!(
            quotes
                .iter()
                .any(|q| q.contains("FAIL!  : DialogTest::title()")),
            "{quotes:?}"
        );
        // Unchanged: a log without a result line is still no result line,
        // with or without bytes that are not UTF-8.
        let missing = dir.join("missing.log");
        fs::write(
            &missing,
            b"1: Gr\xDF\xE9 \x85\nErrors while running CTest\n",
        )
        .unwrap();
        assert_eq!(seen_in(&missing).0, ResultKind::Environment);
        assert_eq!(seen_in(&dir.join("absent.log")).0, ResultKind::Environment);
    }
}
