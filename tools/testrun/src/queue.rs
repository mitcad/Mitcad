// SPDX-License-Identifier: MIT
//! One test queue for the cluster (mitcad#2906, README.md "One queue for
//! the cluster"). A service on the machine of the runs (`--serve`, run as a
//! user service) holds the ready and running entries of every check that
//! runs: each check's test runs (`--queue`: the runners of its ctest and
//! corpus steps) and its UI step (`--queue-ui`) ask it at each decision,
//! and it places the ready entries of all of them on the cluster's nodes
//! and on the machine of the runs by the rules a run keeps on its own
//! (`schedule`, `cluster`): the nodes first, `stays_here` and
//! `here_first`, the first claim on memory, reruns alone on idle nodes,
//! each host's memory, processors and UI entries (`MITCAD_UI_JOBS` and the
//! rooms) counted over all the checks. The older check's entries are
//! placed first, so that it ends and publishes first; a newer check fills
//! what is left. UI entries and timing-sensitive tests never share a node
//! (mitcad#2886's rule, here as a rule of the queue). A timing-sensitive
//! entry goes, before its client's other entries, to the least loaded node
//! whose load is below the sensitive threshold, and nothing else is placed
//! on that node while it runs; at most `SENSITIVE_NODES` (2) nodes hold one
//! at once over all the checks, and a further one waits for one of them
//! (mitcad#7460) or, when it is short or its time a guess, starts on the
//! machine of the runs when it is calm (mitcad#2984); a UI
//! entry with a
//! room below the cap goes to a node that then holds at most its room of UI
//! entries, itself counted; a UI rerun runs only on the machine of the runs
//! (mitcad#2953). A UI entry whose room is 0 is never started among other UI
//! entries: it goes, before its client's other entries, to a node with no
//! UI entry and no timing-sensitive entry running, and none joins it there
//! while it runs; while every node it may use has one, the node with the
//! fewest of them is held for it (it takes nothing else, of any check) and
//! the entry waits; only a client without a node to use starts it on the
//! machine of the runs, with no other UI entry there (mitcad#2965,
//! `Entry::lonely`). A check's heavy step (its corpus run, `step_node`)
//! is an entry only a node runs: a node is held for it until one has its
//! claim free, and its claim stays out of that node's budget while it runs
//! (mitcad#4759, `Entry::node_only`). A run's tests that wait for nodes
//! (`--node-only`) are node-only entries too, but one that no node could
//! take, not even once the entries there have ended, starts on the machine
//! of the runs at once (mitcad#4852, `Entry::here_if_no_node`).
//! The queue tells each UI entry how many UI entries run beside it on its
//! host over all the checks, which its room's update counts.
//!
//! Each client runs what it is given itself (its logs, timeouts, memory
//! limits and fixtures stay its own), so a check writes the same files as
//! without the queue. A client that gets no answer schedules its own run
//! as before; a queue that is there but too busy to answer in time is asked
//! again for about two minutes first (mitcad#7560, `BUSY_PAUSES`).
//!
//! The decisions are pure functions (`decide`, `Service::handle`); the
//! service's socket loop (`serve`) and the clients' side (`Link`,
//! `ui_command`) are thin. Unix only: elsewhere no client finds the queue.

use std::collections::{BTreeMap, HashMap};
use std::fs;
#[cfg(unix)]
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::cluster::{self, Host, Movable, Reading};
use crate::concurrency;
use crate::options::{self, Options};
use crate::profile::Prediction;
use crate::schedule::{self, Candidate, Limits, Now, Running};

mod refusal;

/// The format of the requests and answers; a client of another format
/// gets an error and schedules its own run.
pub const FORMAT: u32 = 1;
/// The kind of entry only a node runs (`Entry::node_only`, mitcad#4759), as
/// the service names it among the kinds it keeps (`KINDS`).
pub const NODE_ONLY: &str = "node_only";
/// The entry kinds the service keeps beyond the plain ones, named in each
/// of its answers (`Reply::kinds`, mitcad#4759): an older service reads an
/// entry's field it does not know as nothing, so a client that needs a kind
/// uses only a service that names it. bundle-dev-866 and the checks after
/// it asked a service built before mitcad#4054 for the corpus step's node:
/// it gave nodes with 7.3, 4.6 and 0 GiB available for claims of 4.4 to
/// 6.8 GiB, and held nothing on them while the step ran.
pub const KINDS: [&str; 1] = [NODE_ONLY];
/// The variable naming the queue's socket when `--queue-socket` is not
/// given.
pub const SOCKET_VARIABLE: &str = "MITCAD_TEST_QUEUE";
/// The variables naming the check a client belongs to and since when it
/// runs (seconds since 1970): the check script sets them for its steps, so
/// that its runners and its UI step are one check, its age theirs.
pub const CHECK_VARIABLE: &str = "MITCAD_QUEUE_CHECK";
pub const SINCE_VARIABLE: &str = "MITCAD_QUEUE_SINCE";
/// The host name of the machine of the runs.
pub const LOCAL: &str = "local";
/// The socket's file name in the default folder (`~/.cache/mitcad`).
const SOCKET_NAME: &str = "mitcad-testrun-queue.sock";
/// The state file's name (`--queue-state`, else in the cluster's `state`
/// folder or beside the socket).
pub const STATE_NAME: &str = "queue.json";
/// How long a request and its answer may take.
const ASK_TIMEOUT: Duration = Duration::from_secs(5);
/// The pauses before a busy queue is asked again (mitcad#7560,
/// `Failure::Busy`): with its six tries of up to `ASK_TIMEOUT` for the
/// request and as much for the answer, about two minutes in all. On
/// 28.12.2026 two checks' compiles kept every thread of the machine of the
/// runs busy, one request got no answer in time, and both checks placed
/// their other tests without the queue.
const BUSY_PAUSES: [Duration; 5] = [
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(20),
    Duration::from_secs(40),
];
/// A client that has not asked for this long is given up (besides one
/// whose process has ended).
const SILENT: Duration = Duration::from_secs(15 * 60);
/// How often the service reads the cluster's node list again.
#[cfg(unix)]
const NODES_EVERY: Duration = Duration::from_secs(30);
/// How often the service writes its state file.
#[cfg(unix)]
const STATE_EVERY: Duration = Duration::from_secs(1);
/// The exit status of `--queue-ui` and `--queue-ping` when the queue does
/// not answer.
pub const NOT_ANSWERING: u8 = 3;
/// A UI entry of the check script: its predicted memory and cores (the
/// runner's guess for its UI kind, `profile::kind_defaults`).
const UI_MEMORY: u64 = 1 << 30;
const UI_CORES: f64 = 1.0;
/// A UI entry without a last time is ranked as a long one.
const UI_UNKNOWN_WALL: f64 = 600.0;
/// How often the service samples the load of its own machine, the machine
/// of the runs, seconds (mitcad#7341, `Service::load`).
const LOAD_EVERY: f64 = 5.0;
/// An entry placed there less than this many seconds ago is not wholly in
/// that load yet: its predicted cores count besides (`World::busy_here`).
/// Two samples: the last one covers its whole span only after the next.
const LOAD_SEEN: f64 = 2.0 * LOAD_EVERY;
/// An entry predicted from its own runs at this or more, seconds, waits for
/// a node while builds and other jobs keep the machine of the runs busy
/// (`World::waits_while_busy`, mitcad#7469). Below it, twice the time there
/// is a second or two more, and most of a check's entries are that short.
const BUSY_WALL: f64 = 3.0;
/// At most this many nodes hold a timing-sensitive entry at once, counted
/// over every check (mitcad#2984). A node running one takes nothing else
/// (`World::node_host`, mitcad#2953), so each such entry keeps a whole
/// node's threads to itself: on 1.12.2026 four of the nine nodes ran one
/// entry each while 982 entries waited. Two nodes keep the timing-sensitive
/// entries moving and leave the other nodes to the rest; a further one
/// waits until one of those two is free again, or starts on the machine of
/// the runs when it is calm there (`World::here`; not one that waits for a
/// node, `World::sensitive_waits`), never on a third node.
const SENSITIVE_NODES: usize = 2;
/// An entry that books at least this share of what the CPU gate lets a
/// node book is heavy (`World::heavy`, mitcad#5544): a node takes it only
/// while the entries there keep less than the rest busy, so a node is held
/// for it as for a long entry (`World::hold_for_long`). Half: the corpus
/// step's `f3d.corpus_designs` parts book 5.7 to 7.0 of a node's 9 to 10,
/// `iam.corpus` (3.8) and the plain tests (1 to 3) stay below it.
const HEAVY_SHARE: f64 = 0.5;
/// How long a client keeps trying to reach a queue whose socket does not
/// take the connection (mitcad#4054): the service ends when its program has
/// been replaced and its user service starts the new one at once, so that
/// a client asking in between waits for it rather than placing its own
/// tests for the rest of its run.
const CONNECT_GRACE: Duration = Duration::from_secs(5);
/// A client's patience with the queue.
const PATIENCE: Patience = Patience {
    connect: CONNECT_GRACE,
    answer: ASK_TIMEOUT,
    pauses: &BUSY_PAUSES,
};
/// How long a service that has just started places nothing while a node
/// of the cluster has no reading of its agent yet (mitcad#4054): without
/// one a node takes nothing, and the clients' ready entries would all
/// start on the machine of the runs.
pub const WARM_UP: Duration = Duration::from_secs(10);

/// The sources of the placement rules: the queue's decision and the run's
/// own rules it applies (`rules_id`).
const RULE_SOURCES: [&str; 5] = [
    include_str!("queue.rs"),
    include_str!("schedule.rs"),
    include_str!("cluster.rs"),
    include_str!("concurrency.rs"),
    include_str!("processor.rs"),
];

/// The build of the placement rules (mitcad#4054): the first 12 hex digits
/// of the SHA-256 of their sources. The service names its own in each
/// answer and its ping line, and a client compares it with its own
/// (`rules_note`): the service decides where and when every entry of a
/// queued check starts, so a service built before a change of the rules
/// keeps the old ones whatever runner the check uses. bundle-dev-695 and
/// -696 ran the runner of mitcad#4038 through a service built eight days
/// and every queue change before: the checks' long entries still waited
/// three minutes for the priority lane after the compile gate.
pub fn rules_id() -> String {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| {
        let mut sources: Vec<u8> = Vec::new();
        for source in RULE_SOURCES {
            sources.extend_from_slice(source.as_bytes());
            sources.push(0);
        }
        let mut id = crate::fingerprint::digest(&sources);
        id.truncate(12);
        id
    })
    .clone()
}

/// What a client says when the queue decides by another build of the
/// placement rules than its own (`theirs`, empty from a service built
/// before mitcad#4054; `ours`); None when they are the same.
pub fn rules_note(theirs: &str, ours: &str) -> Option<String> {
    if theirs == ours {
        return None;
    }
    let build = if theirs.is_empty() {
        "a build from before mitcad#4054, which names none".to_owned()
    } else {
        format!("rules {theirs}")
    };
    Some(format!(
        "Placement: the cluster's test queue decides by other placement rules ({build}) than this runner's (rules {ours}): its placements follow its own build; `mitcad-testrun --queue-install` of this runner installs it as the queue's program (mitcad#4054)"
    ))
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// An entry as a client offers it (ready: its dependencies are done) or
/// reports it (running, with its host).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub name: String,
    /// Its prediction: memory with the margin (bytes), busy cores, wall
    /// time (seconds), and its rank (`schedule::ranks`).
    pub memory: u64,
    pub cores: f64,
    pub wall: f64,
    /// Whether `wall` comes from its own runs, not from a guess
    /// (`profile::Prediction::known`, `cluster::node_wall`, mitcad#7329). A
    /// client from before it says nothing: a guess, which keeps the bounds
    /// it had then.
    pub known: bool,
    pub rank: f64,
    pub score: f64,
    pub lane: bool,
    /// Timing-sensitive (its profile's mark, or `--sensitive`).
    pub sensitive: bool,
    /// A UI entry and its room (`concurrency`).
    pub ui: bool,
    pub ui_room: Option<usize>,
    /// Runs alone on its host; RUN_SERIAL (`Candidate::serial`).
    pub alone: bool,
    pub serial: bool,
    pub locks: Vec<String>,
    /// What keeps it from a node (`cluster::Movable`): it sets up or
    /// cleans up a fixture or is labelled here-only, it lost its node
    /// twice, it is a rerun.
    pub fixture: bool,
    pub lost: bool,
    pub rerun: bool,
    /// A rerun after its node was left out (`cluster::Movable::node_lost`,
    /// mitcad#3517): an idle node first, else the machine of the runs.
    pub node_lost: bool,
    /// Only the machine of the runs: a UI rerun (after failing among the
    /// others; mitcad#2886). A UI entry with a room below the cap may go
    /// to a node since mitcad#2953 (`Entry::node_candidate`).
    pub here: bool,
    /// Only a node: a check's heavy step (`step_node`, its corpus run,
    /// mitcad#4759), which the client runs on the node it is given, never
    /// on the machine of the runs (`World::place_client`). A node is held for
    /// it as for a long entry until one takes it (`World::hold_for_long`),
    /// and while it runs its whole claim (`memory`, less its `current`
    /// where the client tells one) stays out of that node's budget for the
    /// other entries (`World::node_host`): the step's own runner takes its
    /// tests' memory there over its run, long after a reading would show it.
    pub node_only: bool,
    /// A node-only entry of a run's tests (`--node-only`, mitcad#4852) that
    /// starts on the machine of the runs at once when no node could take it
    /// (`World::strand`): none whose budget holds its claim, not even once
    /// the queue's entries there have ended, whichever node is held for
    /// another entry. bundle-dev-884 to -888's corpus steps waited their
    /// whole node-only time for f3d.corpus_designs.1, planned at 8.3 GiB
    /// where the nodes' budgets were 5.5 GiB at most, and then ran it here: its
    /// 352 s ended each step. A step (`step_node`), which runs only on a
    /// node and bounds its own wait, leaves it false. An older service reads
    /// it as false: the entry waits as before.
    pub here_if_no_node: bool,
    /// A running entry's host (`LOCAL`, or a node as the client names it)
    /// and its working set now, where the client knows it.
    pub host: Option<String>,
    pub current: Option<u64>,
    /// Seconds since the queue placed it (the service's own; a node's
    /// reading does not show an entry started just before it).
    #[serde(skip)]
    pub ago: Option<f64>,
    /// The predicted wall time the queue placed a running entry with (the
    /// service's own, from the entry as it was ready, mitcad#5631): the
    /// check script reports its running UI entries without one
    /// (`parse_ui`), and `World::frees_in` would count them as ended.
    #[serde(skip)]
    pub placed_wall: Option<f64>,
}

impl Entry {
    pub fn candidate(&self) -> Candidate<'_> {
        Candidate {
            prediction: Prediction {
                wall: self.wall,
                cores: self.cores,
                memory: self.memory,
                memory_raw: self.memory,
                known: true,
            },
            rank: self.rank,
            score: self.score,
            lane: self.lane,
            sensitive: self.sensitive,
            ui: self.ui,
            ui_room: self.ui_room,
            alone: self.alone,
            serial: self.serial,
            locks: &self.locks,
        }
    }

    /// Whether the cores it books are a guess (mitcad#7520): a test without a
    /// history books its siblings' median (`profile::borrow`) or the
    /// default. Not a UI entry, which books its own measured runs
    /// (`ui_cores`; the check script reports a running one without its last
    /// time, `parse_ui`), nor a check's step (`step_node`: node-only, never
    /// here), whose own runner starts the tests there.
    fn guessed(&self) -> bool {
        !self.known && !self.ui && (!self.node_only || self.here_if_no_node)
    }

    /// As another check's entry counts on its host: its memory, cores, UI
    /// entry and its running alone there, but not its resource locks or
    /// its RUN_SERIAL across the hosts (they hold within its own build
    /// tree).
    fn foreign(&self) -> Candidate<'_> {
        Candidate {
            serial: false,
            locks: &[],
            ..self.candidate()
        }
    }

    /// As a node takes it (mitcad#2953): a UI entry with a room starts on
    /// a node only when the node then holds at most its room of UI entries,
    /// itself counted, so with one fewer beside it than its room allows on
    /// the machine of the runs (its room was learnt mostly there). The UI
    /// entries placed beside it later keep its room as on any host
    /// (`concurrency::admits`), so that a run on a node can still have its
    /// room beside it and the room can rise. (A room of 0 goes only to an
    /// idle node, `Entry::lonely`.)
    fn node_candidate(&self) -> Candidate<'_> {
        Candidate {
            ui_room: self.ui_room.map(|room| room.saturating_sub(1)),
            ..self.candidate()
        }
    }

    /// A timed test labelled node-only (mitcad#7521): it runs alone on its
    /// host and only on a node, so a node is held for it
    /// (`World::hold_for_timed`). Not a rerun (its own rule).
    fn timed_for_a_node(&self) -> bool {
        self.sensitive && self.alone && self.node_only && !self.rerun
    }

    /// A UI entry whose room is 0 (mitcad#2965): no other UI entry may run
    /// beside it. Until then it stayed on the machine of the runs, where
    /// the check's tests and corpus run, and the step that runs the failed
    /// UI entries again ran it there once more at the end while the nodes
    /// idled. Now its client places it before its other entries on a node
    /// with no UI entry and no timing-sensitive entry running
    /// (`World::place_client`); while it waits, a node is held for it
    /// (`World::reserve`) and the machine of the runs does not take it; only
    /// a client without a node to use starts it on the machine of the runs.
    /// Its room keeps every other UI entry off its host while it runs
    /// (`concurrency::admits`), and a UI entry there keeps the
    /// timing-sensitive entries off (`keep_apart`). A UI rerun (`here`)
    /// stays on the machine of the runs as before.
    pub fn lonely(&self) -> bool {
        self.ui && self.ui_room == Some(0) && !self.here
    }

    pub fn movable(&self) -> Movable {
        Movable {
            alone: self.serial,
            fixture: self.fixture || self.here,
            lost: self.lost,
            rerun: self.rerun,
            memory: self.memory,
            node_lost: self.node_lost,
            for_a_node: false,
        }
    }

    /// `movable` under the client's rules and its nodes (`hosts`, `caps`:
    /// those it may use at the decision): an entry of `cluster::node_wall`
    /// or more waits for a node while the machine of the runs is above the
    /// CPU gate by the client's reading of it (mitcad#3963) or the service's
    /// own (`Rules::measured`, mitcad#7329) or one of those nodes will
    /// take it (`cluster::for_a_node`, mitcad#4067, mitcad#4906).
    pub fn movable_under(&self, rules: &Rules, hosts: &[Option<Host>], caps: &[u64]) -> Movable {
        let movable = self.movable();
        let node_will_take = self.wall >= cluster::node_wall(self.ui, self.known)
            && cluster::will_take_any(&self.node_candidate(), &movable, hosts, caps);
        Movable {
            for_a_node: cluster::for_a_node(
                self.wall,
                self.ui,
                self.known,
                rules.load.max(rules.measured.unwrap_or(0.0)),
                rules.cpu_gate,
                node_will_take,
            ),
            ..movable
        }
    }

    /// What it may still grow into on the machine of the runs.
    fn pending(&self) -> u64 {
        schedule::pending(self.memory, self.current)
    }
}

/// A client's rules on the machine of the runs and on the nodes: the
/// limits its own run would keep (`schedule::Limits`), its budget and how
/// it reads the memory there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    /// The budget, bytes: as given, or with `free_reserve` the free
    /// budget's cap (`schedule::free_budget`).
    pub budget: u64,
    pub free_reserve: Option<u64>,
    /// The memory available to it now (its cgroup's headroom, where
    /// lower) and the machine's load, as it reads them.
    pub available: Option<u64>,
    pub load: f64,
    pub cores: f64,
    pub cpu_gate: f64,
    pub sensitive_load: f64,
    pub sensitive_max: usize,
    /// UI entries at once on each host (`usize::MAX`: no cap).
    pub ui_max: usize,
    pub lane_share: f64,
    /// Its own tests at once on the machine of the runs.
    pub max_parallel: usize,
    pub memory_floor: u64,
    /// The memory each node keeps for itself.
    pub node_reserve: u64,
    /// The old placement, this machine first (`cluster::local_first`).
    pub local_first: bool,
    /// The machine of the runs' whole cores (`schedule::Limits::full_cores`,
    /// mitcad#4906); 0 (a client from before it): its `cores`.
    pub full_cores: f64,
    /// The machine of the runs' load (0 to 1) as the service itself
    /// measures it (`Service::load`, mitcad#7329, mitcad#7341), None while it
    /// has not: what waits for a node (`Entry::movable_under`,
    /// `World::waits_while_busy`) goes by it. The check script's UI step
    /// asks through a process of its own each time, which has no earlier
    /// sample to measure from and says `load` 0, so its entries were placed
    /// there as on a calm machine while it compiled at a load of 0.95. Not
    /// for the admission there (`load`): what only that machine runs, a UI
    /// rerun, must not wait for its compiles to end.
    #[serde(skip)]
    pub measured: Option<f64>,
}

impl Default for Rules {
    fn default() -> Self {
        let o = Options::default();
        Rules {
            budget: 16 << 30,
            free_reserve: None,
            available: None,
            load: 0.0,
            cores: 1.0,
            cpu_gate: o.cpu_gate,
            sensitive_load: o.sensitive_load,
            sensitive_max: o.sensitive_max,
            ui_max: usize::MAX,
            lane_share: o.lane_share,
            max_parallel: 1,
            memory_floor: o.memory_floor,
            node_reserve: o.node_reserve,
            local_first: false,
            full_cores: 0.0,
            measured: None,
        }
    }
}

impl Rules {
    fn limits(&self, budget: u64, max_parallel: usize) -> Limits {
        Limits {
            budget,
            cores: self.cores,
            cpu_gate: self.cpu_gate,
            sensitive_load: self.sensitive_load,
            sensitive_max: self.sensitive_max,
            ui_max: self.ui_max,
            lane_share: self.lane_share,
            max_parallel,
            pair_window: 0.6,
            pair_weight: 0.5,
            memory_floor: self.memory_floor,
            full_cores: self.full_cores,
            whole_core_from: 0.0,
            tests_set: None,
            gate_set: None,
        }
    }
}

/// A client's question: its ready entries and what it runs, with its rules
/// and the nodes it may use (those its probe found, by name or address).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ask {
    pub format: u32,
    /// The check (a check's runners and UI step share it), since when it
    /// runs, the client within it (`ctest`, `corpus`, `ui`) and the
    /// client's process (given up when it has ended).
    pub check: String,
    pub since: u64,
    pub client: String,
    pub pid: u32,
    pub hosts: Vec<String>,
    pub rules: Rules,
    pub ready: Vec<Entry>,
    pub running: Vec<Entry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Request {
    /// Whether the queue answers, and its line.
    Ping,
    /// Which of the ready entries start now, and where.
    Ask(Box<Ask>),
    /// The client has ended: its entries go.
    Done { check: String, client: String },
    /// The queue's state, as its state file has it.
    State,
}

impl From<Ask> for Request {
    fn from(ask: Ask) -> Request {
        Request::Ask(Box::new(ask))
    }
}

/// An entry to start now on a host (`LOCAL`, or the node as the client
/// named it).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    pub name: String,
    pub host: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Reply {
    pub format: u32,
    pub start: Vec<Grant>,
    pub note: String,
    pub error: Option<String>,
    pub state: Option<Value>,
    /// The client's running UI entries (with those it starts now) and the
    /// UI entries beside each on its host now, over every check
    /// (mitcad#2953): the check script keeps the most for its room's
    /// update (`concurrency::update_room`), which so counts the other
    /// checks' UI entries on a node or on the machine of the runs too.
    pub beside: BTreeMap<String, usize>,
    /// The service's build of the placement rules (`rules_id`) and its
    /// program (`--queue-install` replaces it); both empty from a service
    /// built before mitcad#4054.
    pub rules: String,
    pub program: String,
    /// The entry kinds the service keeps beyond the plain ones (`KINDS`);
    /// empty from a service built before mitcad#4759.
    pub kinds: Vec<String>,
}

/// A cluster node as the service sees it: its agent's last reading (None
/// while it has none, or has been silent for `cluster::SILENT`) and its
/// age.
#[derive(Clone, Debug)]
pub struct NodeView {
    pub name: String,
    pub ip: String,
    pub reading: Option<Reading>,
    pub age: Duration,
    /// The smallest available memory its readings showed while it ran no
    /// entry of the queue, within `IDLE_KEPT` (`Service::note_idle`,
    /// mitcad#5656); None while none is known. What a test may predict
    /// there for "a node could take it" is at most the budget it gives
    /// (`cluster::idle_cap`).
    pub idle_available: Option<u64>,
}

/// How long the service keeps a node's smallest idle reading
/// (`NodeView::idle_available`, mitcad#5656) without a reading as small:
/// then the next idle reading takes its place, and a node busy all that
/// time has none (its cap counts until it is idle again). So a reading
/// taken while something outside the queue held its memory for a moment
/// keeps the larger tests off it for at most this long.
const IDLE_KEPT: Duration = Duration::from_secs(10 * 60);

/// A node's idle readings as the service keeps them (`Service::note_idle`):
/// the smallest available memory and when it was read, and when the node
/// was last seen running an entry of the queue.
///
/// A reading taken while the node's compile scopes or distcc's jobs
/// reserve room there (`Reading::reserved`, the agent's
/// `mem.reserved_unused`) is no idle reading (mitcad#5631): that room is
/// the compile's for seconds, not the node's own. Counted, it kept whole
/// nodes empty in the bundle checks of 20 and 21.12.2026 while hundreds of
/// entries waited: the compile gate sends its remote rustc units, and the
/// machine of the runs its distcc jobs, to the nodes with the most memory
/// free, which are the nodes running no entry; their reserved room (2 to 4
/// GiB a rustc unit,
/// 5 GiB for distcc's eight jobs over two minutes) left such a node an
/// idle reading of a few GiB or none, `cluster::idle_cap` cut what a test
/// may predict there below every test (`cluster::may_leave`), the node took
/// nothing, so it stayed the one with the most memory free, and the next
/// units went there again. In bundle-dev-1157 node-106 and node-159 ran no
/// entry for 22 and 29 minutes (1500 to 2700 entries waiting), node-106
/// taking entries again about ten minutes (`IDLE_KEPT`) after its last
/// unit; the late corpus tests waited for the other, full nodes.
#[derive(Clone, Copy, Debug, Default)]
struct IdleMemory {
    smallest: Option<(u64, Instant)>,
    busy: Option<Instant>,
}

impl IdleMemory {
    /// Notes a reading of `available` taken at `at`, seen at `now` with
    /// the node running `entries` of the queue's entries and `reserved` the
    /// room its compiles reserve (`Reading::reserved`): an idle one taken
    /// after the node was last seen busy, with nothing reserved, is kept
    /// when it is the smallest, or when the one kept is older than
    /// `IDLE_KEPT`.
    fn note(&mut self, available: u64, reserved: u64, at: Instant, entries: usize, now: Instant) {
        if entries > 0 {
            self.busy = Some(now);
            return;
        }
        if reserved > 0 || self.busy.is_some_and(|busy| at <= busy) {
            return;
        }
        let replace = match self.smallest {
            None => true,
            Some((smallest, since)) => {
                available <= smallest || now.saturating_duration_since(since) >= IDLE_KEPT
            }
        };
        if replace {
            self.smallest = Some((available, at));
        }
    }

    /// The smallest idle reading kept at `now`: None once older than
    /// `IDLE_KEPT`.
    fn smallest(&self, now: Instant) -> Option<u64> {
        self.smallest
            .filter(|&(_, since)| now.saturating_duration_since(since) < IDLE_KEPT)
            .map(|(available, _)| available)
    }
}

/// Where an entry runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Local,
    Node(usize),
    /// A node the service does not know: it counts for its check's locks
    /// and RUN_SERIAL tests only.
    Elsewhere,
}

/// A placement: the client (its index in the asks), the entry and the
/// host as the client named it.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub client: usize,
    pub name: String,
    pub host: String,
}

/// The decision of one moment over every client's entries.
struct World<'a> {
    asks: &'a [Ask],
    nodes: &'a [NodeView],
    /// The entries running, with those placed in this decision.
    running: Vec<(usize, Entry, Place)>,
    /// The memory the older checks' first claims hold on the machine of
    /// the runs (`schedule::claimant`): the newer ones leave it free.
    held: u64,
    /// The nodes held for the UI entries whose room is 0 (mitcad#2965,
    /// `reserve`): (the client, the node).
    reserved: Vec<(usize, usize)>,
    /// The nodes held for long entries that no node takes now (mitcad#4038,
    /// `hold_for_long`): (the client, its entry, the node).
    drains: Vec<(usize, usize, usize)>,
    /// The node-only entries no node could take (mitcad#4852, `strand`):
    /// (the client, its entry). They may start on the machine of the runs.
    stranded: Vec<(usize, usize)>,
}

/// Why a node is closed to a client's entries at a decision, before any of
/// them is looked at (`World::open_node`).
enum Closed {
    /// The client may not use it.
    Unknown,
    /// Held for a UI entry whose room is 0 of this client
    /// (`World::reserved`).
    Reserved(usize),
    /// Held for this client's entry (`World::drains`).
    Held(usize, usize),
    /// Its agent tells nothing.
    Silent,
    /// A timing-sensitive entry runs there.
    Timing,
}

/// Which ready entries of all the clients start now, and where: the
/// clients in the order of their checks' age (the oldest first; of one
/// check its clients by name), each placed as its own run would place it
/// (`Runner::start_ready`) with every client's entries counted on each
/// host. So the older check takes what it can, and a newer one what is
/// left.
pub fn decide(asks: &[Ask], nodes: &[NodeView]) -> Vec<Placed> {
    decide_in(asks, nodes).1
}

/// `decide`, with the world as the decision leaves it (`World::refusals`).
fn decide_in<'a>(asks: &'a [Ask], nodes: &'a [NodeView]) -> (World<'a>, Vec<Placed>) {
    let mut order: Vec<usize> = (0..asks.len()).collect();
    order.sort_by(|&a, &b| {
        let (a, b) = (&asks[a], &asks[b]);
        a.since
            .cmp(&b.since)
            .then_with(|| a.check.cmp(&b.check))
            .then_with(|| a.client.cmp(&b.client))
    });
    let mut world = World {
        asks,
        nodes,
        running: Vec::new(),
        held: 0,
        reserved: Vec::new(),
        drains: Vec::new(),
        stranded: Vec::new(),
    };
    for (c, ask) in asks.iter().enumerate() {
        for e in &ask.running {
            let place = world.place_of(e.host.as_deref());
            world.running.push((c, e.clone(), place));
        }
    }
    world.reserve(&order);
    world.hold_for_timed(&order);
    world.hold_for_long(&order);
    world.strand(&order);
    let mut placed = Vec::new();
    for c in order {
        world.place_client(c, &mut placed);
    }
    (world, placed)
}

/// The host's name for the state and the counts beside: `LOCAL`, a node's
/// name (the client may name it by its address), or the host as given.
fn host_name(nodes: &[NodeView], host: Option<&str>) -> String {
    match host {
        None | Some(LOCAL) => LOCAL.to_owned(),
        Some(host) => nodes
            .iter()
            .find(|n| n.name == host || n.ip == host)
            .map_or_else(|| host.to_owned(), |n| n.name.clone()),
    }
}

/// UI entries and timing-sensitive tests never share a node (mitcad#2886:
/// `geometry.port.0007`, a test with a time limit, got 8.5 s of CPU in
/// 12.3 s beside a dozen UI tests on a node): on a node with UI entries a
/// timing-sensitive test is refused as at its most at once, on a node with
/// a timing-sensitive test a UI entry as at the UI cap. (A node running a
/// timing-sensitive test takes nothing at all, `World::node_host`.)
fn keep_apart(running: &mut Running) {
    if running.ui > 0 {
        running.sensitive = usize::MAX;
    } else if running.sensitive > 0 {
        running.ui = usize::MAX;
    }
}

/// A timing-sensitive entry before the client's others (mitcad#2984): the
/// node that takes one (`cluster::takes`: its load below the sensitive
/// threshold, its memory) with the least load (`schedule::effective_load`;
/// of equal loads the one with fewer entries running, then the first
/// listed) takes the one `schedule::pick` chooses there. So the node it
/// holds to itself is the calmest one, and the other entries fill the other
/// nodes rather than taking the calm ones first. Reruns keep their own rule
/// (alone on an idle node, `cluster::place`). (candidate, host), or None.
fn calmest(
    candidates: &[Candidate],
    movable: &[Movable],
    hosts: &[Option<Host>],
    caps: &[u64],
) -> Option<(usize, usize)> {
    let sensitive: Vec<usize> = (0..candidates.len())
        .filter(|&k| candidates[k].sensitive && !movable[k].rerun)
        .collect();
    if sensitive.is_empty() {
        return None;
    }
    let mut order: Vec<(usize, &Host)> = hosts
        .iter()
        .enumerate()
        .filter_map(|(h, host)| host.as_ref().map(|host| (h, host)))
        .collect();
    let load = |host: &Host| schedule::effective_load(&host.running, &host.now, &host.limits);
    // A stable sort: of equal loads and counts the first listed first.
    order.sort_by(|(_, a), (_, b)| {
        load(a)
            .total_cmp(&load(b))
            .then(a.running.count.cmp(&b.running.count))
    });
    for (h, host) in order {
        let admissible: Vec<usize> = sensitive
            .iter()
            .copied()
            .filter(|&k| cluster::takes(&candidates[k], &movable[k], host, caps[h]))
            .collect();
        let offered: Vec<Candidate> = admissible.iter().map(|&k| candidates[k].clone()).collect();
        if let Some(j) = schedule::pick(&offered, &host.running, &host.now, &host.limits) {
            return Some((admissible[j], h));
        }
    }
    None
}

impl<'a> World<'a> {
    fn place_of(&self, host: Option<&str>) -> Place {
        match host {
            None | Some(LOCAL) => Place::Local,
            Some(host) => self
                .nodes
                .iter()
                .position(|n| n.name == host || n.ip == host)
                .map_or(Place::Elsewhere, Place::Node),
        }
    }

    /// The name under which the client may use the node (its probe found
    /// it), None when it may not.
    fn uses(&self, c: usize, n: usize) -> Option<&'a str> {
        let asks: &'a [Ask] = self.asks;
        let node = &self.nodes[n];
        asks[c]
            .hosts
            .iter()
            .find(|h| **h == node.name || **h == node.ip)
            .map(String::as_str)
    }

    /// What runs on a host for the client's decision: its check's entries
    /// as in its own run (`Running::add`, `add_elsewhere`), the other
    /// checks' entries on that host by their memory, cores and UI entries
    /// (`Entry::foreign`).
    fn running_on(&self, c: usize, place: Place) -> Running {
        let check = &self.asks[c].check;
        let mut running = Running::default();
        for (d, e, at) in &self.running {
            let same = self.asks[*d].check == *check;
            if *at == place {
                if same {
                    running.add(&e.candidate());
                } else {
                    running.add(&e.foreign());
                }
            } else if same {
                running.add_elsewhere(&e.candidate());
            }
        }
        running
    }

    /// Whether the client may use a node that tells its state (`uses`, a
    /// reading).
    fn usable(&self, c: usize, n: usize) -> bool {
        self.uses(c, n).is_some() && self.nodes[n].reading.is_some()
    }

    /// Whether the client's entry is a UI entry whose room is 0 that goes
    /// to a node (mitcad#2965, `Entry::lonely`): not with the old order
    /// (`Rules::local_first`), and only when one of the nodes the client
    /// may use could take it (`cluster::may_leave`); else it runs on the
    /// machine of the runs, with no other UI entry there.
    fn lonely_on_nodes(&self, c: usize, e: &Entry) -> bool {
        let rules = &self.asks[c].rules;
        !rules.local_first
            && e.lonely()
            && (0..self.nodes.len()).any(|n| {
                self.usable(c, n)
                    && self.nodes[n]
                        .reading
                        .is_some_and(|r| cluster::may_leave(&e.movable(), self.cap_of(c, n, &r)))
            })
    }

    /// What a test of the client may predict at most on node `n` with its
    /// `reading` for "a node could take it" (`cluster::idle_cap`,
    /// mitcad#5656): its cap, or the budget it gave while idle where lower
    /// (`NodeView::idle_available`).
    fn cap_of(&self, c: usize, n: usize, reading: &Reading) -> u64 {
        cluster::idle_cap(
            reading,
            self.asks[c].rules.node_reserve,
            self.nodes[n].idle_available,
        )
    }

    /// The UI entries, the timing-sensitive entries and all the entries
    /// running on a node, over every check.
    fn counts(&self, n: usize) -> (usize, usize, usize) {
        self.running
            .iter()
            .filter(|(_, _, at)| *at == Place::Node(n))
            .fold((0, 0, 0), |(ui, sensitive, all), (_, e, _)| {
                (
                    ui + usize::from(e.ui),
                    sensitive + usize::from(e.sensitive),
                    all + 1,
                )
            })
    }

    /// A node for each waiting UI entry whose room is 0 (mitcad#2965,
    /// `Entry::lonely`), the older check's first: of the nodes its client
    /// may use and no other such entry holds, the one with the fewest UI
    /// and timing-sensitive entries running (one with none takes it now),
    /// then the fewest entries, then the first listed. A held node takes
    /// nothing else, of any client, until the entry has started
    /// (`node_host`): so the clients placed before its own (the older
    /// checks, its check's test runs) neither fill a node without UI entries
    /// before it nor keep the held one busy, and the entry starts as soon
    /// as the UI entries there have ended. Only for the entries that go to
    /// a node (`lonely_on_nodes`); for the timing-sensitive ones among them
    /// (marked alone, W-141) no more nodes than `SENSITIVE_NODES` still
    /// lets hold one, as another node would only idle.
    fn reserve(&mut self, order: &[usize]) {
        let asks: &'a [Ask] = self.asks;
        let mut sensitive_left = SENSITIVE_NODES.saturating_sub(self.sensitive_nodes());
        for &c in order {
            let ask = &asks[c];
            let mut wanted = 0;
            for e in ask.ready.iter().filter(|e| self.lonely_on_nodes(c, e)) {
                if e.sensitive {
                    if sensitive_left == 0 {
                        continue;
                    }
                    sensitive_left -= 1;
                }
                wanted += 1;
            }
            for _ in 0..wanted {
                let best = (0..self.nodes.len())
                    .filter(|&n| self.usable(c, n))
                    .filter(|&n| !self.reserved.iter().any(|&(_, m)| m == n))
                    .min_by_key(|&n| {
                        let (ui, sensitive, all) = self.counts(n);
                        (ui + sensitive, all, n)
                    });
                match best {
                    Some(n) => self.reserved.push((c, n)),
                    None => break,
                }
            }
        }
    }

    /// Whether the client `c` is of a check older than that of the client
    /// `d` (`decide`'s order: the start, then the check's name), so that it
    /// is placed before every client of `d`'s check.
    fn older(&self, c: usize, d: usize) -> bool {
        let (a, b) = (&self.asks[c], &self.asks[d]);
        (a.since, &a.check) < (b.since, &b.check)
    }

    /// A node for each waiting long entry (mitcad#4038,
    /// `schedule::long_entry`), node-only entry (mitcad#4759) and heavy
    /// entry that waits for a node (`heavy`, mitcad#5544), the older check's
    /// first, the higher rank first within a client: the first node listed
    /// that takes it now, else the one `drain_node` chooses (tests running,
    /// a budget that holds the entry once they end, the tests there
    /// predicted to end first); at most `cluster::long_holds` of the nodes.
    /// A held node takes nothing else of its check's clients or the newer
    /// checks' until the entry starts (`node_host`, `place_client`, which
    /// places it there first); the older
    /// checks still go first. `cluster::place` holds such a node within one
    /// client's decision only, so the clients placed before it (the older
    /// checks, and of its check the corpus runner before the ctest runner)
    /// filled it again whenever it freed memory: a big check's longest entry
    /// waited minutes after the compile gate and ended the run. Not for a
    /// rerun (its own rule in `cluster::place`), a UI entry whose room is 0
    /// (`reserve`), a timing-sensitive entry (the calmest node, `calmest`;
    /// a timed node-only one: `hold_for_timed`), nor a client keeping the
    /// old order (`Rules::local_first`).
    fn hold_for_long(&mut self, order: &[usize]) {
        let asks: &'a [Ask] = self.asks;
        let readable = self.nodes.iter().filter(|n| n.reading.is_some()).count();
        let most = cluster::long_holds(readable);
        for &c in order {
            let ask = &asks[c];
            if ask.rules.local_first {
                continue;
            }
            let none = vec![false; ask.ready.len()];
            let lane_waiting = self.lane_waiting(c, &none);
            // A node-only entry (a check's heavy step, mitcad#4759) is held
            // for whatever its wall: no other host runs it. So is an entry
            // that only a nearly idle node takes (`heavy`, mitcad#5544),
            // while it waits for a node.
            let mut long: Vec<usize> = (0..ask.ready.len())
                .filter(|&k| {
                    let e = &ask.ready[k];
                    (e.wall >= schedule::LONG_WALL || e.node_only || self.heavy(c, e))
                        && !e.rerun
                        && !e.lonely()
                        && !e.sensitive
                })
                .collect();
            long.sort_by(|&a, &b| ask.ready[b].rank.total_cmp(&ask.ready[a].rank));
            for k in long {
                if self.drains.len() >= most {
                    return;
                }
                let e = &ask.ready[k];
                let (hosts, caps) = self.node_hosts(c, lane_waiting, false);
                let open: Vec<(usize, &Host)> = hosts
                    .iter()
                    .enumerate()
                    .filter_map(|(n, host)| host.as_ref().map(|host| (n, host)))
                    .collect();
                let candidate = e.node_candidate();
                let movable = e.movable_under(&ask.rules, &hosts, &caps);
                // A heavy entry that is neither long nor node-only is held
                // for only while it waits for a node (`Movable::for_a_node`):
                // else the machine of the runs may take it.
                if e.wall < schedule::LONG_WALL && !e.node_only && !movable.for_a_node {
                    continue;
                }
                let now = open
                    .iter()
                    .find(|&&(n, host)| cluster::takes(&candidate, &movable, host, caps[n]))
                    .map(|&(n, _)| n);
                let held = now.or_else(|| self.drain_node(&candidate, &movable, &open, &caps));
                if let Some(n) = held {
                    self.drains.push((c, k, n));
                }
            }
        }
    }

    /// A node for a waiting timed test labelled node-only (mitcad#7521,
    /// `Entry::timed_for_a_node`), one at a time over all the checks, the
    /// older check's first, the higher rank first within a client: the
    /// least loaded node that takes it now, else the one whose entries are
    /// predicted to end first (`frees_in`), then with the fewest entries, of
    /// those whose budget holds it once they have. Such a test starts only
    /// on a node that runs nothing, and a check's UI step keeps UI entries on
    /// every node for as long as it has any waiting: without a hold
    /// `cli.dense_dxf_raise_timing_reported` waited until nothing else of its
    /// run ran and then went to the machine of the runs, 80 to 96 s there
    /// against 34 s on a node. None while `SENSITIVE_NODES` nodes hold a
    /// timing-sensitive entry: the next one waits for one of those.
    fn hold_for_timed(&mut self, order: &[usize]) {
        let asks: &'a [Ask] = self.asks;
        if self.sensitive_full() {
            return;
        }
        for &c in order {
            let ask = &asks[c];
            if ask.rules.local_first {
                continue;
            }
            let mut timed: Vec<usize> = (0..ask.ready.len())
                .filter(|&k| ask.ready[k].timed_for_a_node())
                .collect();
            timed.sort_by(|&a, &b| ask.ready[b].rank.total_cmp(&ask.ready[a].rank));
            if timed.is_empty() {
                continue;
            }
            let none = vec![false; ask.ready.len()];
            let lane_waiting = self.lane_waiting(c, &none);
            let (hosts, caps) = self.node_hosts(c, lane_waiting, false);
            let open: Vec<(usize, &Host)> = hosts
                .iter()
                .enumerate()
                .filter_map(|(n, host)| host.as_ref().map(|host| (n, host)))
                .collect();
            let load =
                |host: &Host| schedule::effective_load(&host.running, &host.now, &host.limits);
            for k in timed {
                let e = &ask.ready[k];
                let candidate = e.node_candidate();
                let movable = e.movable_under(&ask.rules, &hosts, &caps);
                let now = open
                    .iter()
                    .filter(|&&(n, host)| cluster::takes(&candidate, &movable, host, caps[n]))
                    .min_by(|&&(_, a), &&(_, b)| load(a).total_cmp(&load(b)));
                let held = now.or_else(|| {
                    open.iter()
                        .filter(|&&(n, host)| {
                            host.running.count > 0
                                && cluster::may_leave(&movable, caps[n])
                                && host.limits.budget >= e.memory
                        })
                        .min_by(|&&(a, x), &&(b, y)| {
                            self.frees_in(a)
                                .total_cmp(&self.frees_in(b))
                                .then_with(|| x.running.count.cmp(&y.running.count))
                        })
                });
                if let Some(&(n, _)) = held {
                    self.drains.push((c, k, n));
                    return;
                }
            }
        }
    }

    /// Whether the entry books so many cores that a node takes it only
    /// while that node is nearly idle (mitcad#5544): an entry that is not a
    /// UI entry, of `cluster::NODE_WALL` or more, whose predicted cores are
    /// at least `HEAVY_SHARE` of what the CPU gate lets a node book (the
    /// largest node the client may use, by the cores it counts for the
    /// entry, `schedule::whole_cores`). Such an entry starts on a node only
    /// while the tests there keep the rest below the gate
    /// (`schedule::books_cpu`), which a node of a check's ctest step never
    /// is while hundreds of its entries wait: in bundle-dev-1064 and -1068
    /// the corpus step's `f3d.corpus_designs` parts 3, 5 and 8 (5.7 to 7.0
    /// cores, 170 to 250 s) had no node held for them once the run's
    /// node-only time had ended (none of them a long entry but part 8), and
    /// each started only when the part before it ended on the one node
    /// that part had kept nearly free: the step ended about 620 and 860 s
    /// after its other tests.
    fn heavy(&self, c: usize, e: &Entry) -> bool {
        if e.ui || e.wall < cluster::NODE_WALL {
            return false;
        }
        let base = self.asks[c].rules.limits(0, 1);
        let candidate = e.node_candidate();
        let largest = (0..self.nodes.len())
            .filter(|&n| self.usable(c, n))
            .filter_map(|n| self.nodes[n].reading)
            .map(|reading| {
                let limits = cluster::node_limits(&base, 0, &reading);
                let idle = Running::default();
                let limits = schedule::with_settings(&candidate, &idle, &limits);
                let (_, limits) =
                    schedule::whole_cores(&candidate, &idle, &Now::default(), &limits);
                limits.cpu_gate * limits.cores
            })
            .fold(0.0, f64::max);
        largest > 0.0 && e.cores >= HEAVY_SHARE * largest
    }

    /// The node held for an entry that no node takes now (mitcad#5544, in
    /// place of `cluster::drain_for` here): of the nodes in `open` that could
    /// be held for it (`cluster::drains_to`), the one whose running entries
    /// are predicted to end first (`frees_in`), then the most memory free
    /// (its budget less its running entries' predictions), then the fewer
    /// entries running, then the first listed. By the most memory free
    /// first, the node of a heavy entry that kept the others off was held
    /// for the next one, which so started there only when the first ended,
    /// while the nodes of short tests would have been free in a minute.
    /// A held node takes nothing new, so its time to free only falls, and
    /// the hold stays on it from one decision to the next.
    fn drain_node(
        &self,
        candidate: &Candidate,
        movable: &Movable,
        open: &[(usize, &Host)],
        caps: &[u64],
    ) -> Option<usize> {
        let free = |host: &Host| host.limits.budget.saturating_sub(host.running.memory);
        open.iter()
            .filter(|&&(n, host)| cluster::drains_to(candidate, movable, host, caps[n]))
            .min_by(|&&(a, x), &&(b, y)| {
                self.frees_in(a)
                    .total_cmp(&self.frees_in(b))
                    .then_with(|| free(y).cmp(&free(x)))
                    .then_with(|| x.running.count.cmp(&y.running.count))
                    .then_with(|| a.cmp(&b))
            })
            .map(|&(n, _)| n)
    }

    /// The seconds until the entries running on node `n`, of every check,
    /// are predicted to have ended (mitcad#5544): the most of their
    /// predicted walls less the time since the queue placed them
    /// (`Entry::ago`; an entry placed before this service knew it counts as
    /// ended, one without a time as just placed), at least 0. An entry its
    /// client reports without a wall (a UI entry of the check script) has
    /// the one the queue placed it with (`Entry::placed_wall`, mitcad#5631):
    /// counted as ended, the nodes full of a check's UI entries all looked
    /// free at once, and the hold chose among them by memory alone.
    fn frees_in(&self, n: usize) -> f64 {
        self.running
            .iter()
            .filter(|(_, _, at)| *at == Place::Node(n))
            .map(|(_, e, _)| {
                let wall = e.wall.max(e.placed_wall.unwrap_or(0.0));
                (wall - e.ago.unwrap_or(0.0)).max(0.0)
            })
            .fold(0.0, f64::max)
    }

    /// The run's node-only entries that no node could take (mitcad#4852,
    /// `Entry::here_if_no_node`): no node is held for one (`hold_for_long`)
    /// and none could hold it (`could_take`). They start on the machine of
    /// the runs at once (`place_client`, `here`) rather than waiting out the
    /// run's node-only time for a node that never has the room.
    fn strand(&mut self, order: &[usize]) {
        let asks: &'a [Ask] = self.asks;
        for &c in order {
            for (k, e) in asks[c].ready.iter().enumerate() {
                if e.node_only
                    && e.here_if_no_node
                    && !self
                        .drains
                        .iter()
                        .any(|&(owner, j, _)| owner == c && j == k)
                    && !self.could_take(c, e)
                {
                    self.stranded.push((c, k));
                }
            }
        }
    }

    /// Whether a node the client may use could take the entry (mitcad#4852):
    /// its prediction fits the node (`cluster::may_leave`) and its budget
    /// (`budget_on`: its available memory less the reserve, with the queue's
    /// entries running there counted back) holds it, so that it takes it
    /// once those entries have ended. Whatever holds the node now (a UI
    /// entry's, a long entry's, a timing-sensitive entry): those pass.
    fn could_take(&self, c: usize, e: &Entry) -> bool {
        let movable = e.movable();
        (0..self.nodes.len()).any(|n| {
            self.uses(c, n).is_some()
                && self.nodes[n].reading.is_some_and(|reading| {
                    let cap = self.cap_of(c, n, &reading);
                    let running = self.running_on(c, Place::Node(n));
                    cluster::may_leave(&movable, cap)
                        && self
                            .budget_on(c, n, running.memory)
                            .is_some_and(|budget| budget >= e.memory)
                })
        })
    }

    /// A node's memory budget for the client now (`cluster::node_budget`),
    /// with `running_memory` the predictions of the entries running there;
    /// None without a reading. The entries placed there since shortly
    /// before the reading are not in its available memory yet; nor is what
    /// a node-only step there may still grow into, over its whole run
    /// (mitcad#4759, `Entry::node_only`).
    fn budget_on(&self, c: usize, n: usize, running_memory: u64) -> Option<u64> {
        let node = &self.nodes[n];
        let reading = node.reading?;
        let fresh = (node.age + cluster::AGENT_LAG).as_secs_f64();
        let unseen: u64 = self
            .running
            .iter()
            .filter(|(_, _, at)| *at == Place::Node(n))
            .map(|(_, e, _)| {
                if e.node_only {
                    e.pending()
                } else if e.ago.is_some_and(|ago| ago < fresh) {
                    e.memory
                } else {
                    0
                }
            })
            .sum();
        Some(cluster::node_budget(
            &reading,
            self.asks[c].rules.node_reserve,
            running_memory,
            unseen,
        ))
    }

    /// Whether `SENSITIVE_NODES` nodes hold a timing-sensitive entry now,
    /// over every check, those placed in this decision included: then no
    /// node takes another one (mitcad#2984). A node is free again as soon
    /// as its entry has ended (it is no longer among the running).
    fn sensitive_full(&self) -> bool {
        self.sensitive_nodes() >= SENSITIVE_NODES
    }

    /// How many nodes hold a timing-sensitive entry now (`sensitive_full`).
    fn sensitive_nodes(&self) -> usize {
        let mut held: Vec<usize> = self
            .running
            .iter()
            .filter_map(|(_, e, at)| match at {
                Place::Node(n) if e.sensitive => Some(*n),
                _ => None,
            })
            .collect();
        held.sort_unstable();
        held.dedup();
        held.len()
    }

    fn own_count(&self, c: usize, place: Place) -> usize {
        self.running
            .iter()
            .filter(|(d, _, at)| *d == c && *at == place)
            .count()
    }

    /// Whether a lane entry of the client's check waits (another client of
    /// the check: any of its ready ones).
    fn lane_waiting(&self, c: usize, granted: &[bool]) -> bool {
        let ask = &self.asks[c];
        let own = ask
            .ready
            .iter()
            .zip(granted)
            .any(|(e, &done)| e.lane && !done);
        own || self.asks.iter().enumerate().any(|(d, other)| {
            d != c && other.check == ask.check && other.ready.iter().any(|e| e.lane)
        })
    }

    /// A node at the client's decision (`Runner::node_hosts`), with what a
    /// test there may predict at most; None where the client may not use
    /// it, its agent tells nothing, or a timing-sensitive entry runs there,
    /// and where it is held for a UI entry whose room is 0 (`reserve`),
    /// except for its own client placing those entries (`lonely`), or for a
    /// long entry (`hold_for_long`), except for its own client placing that
    /// entry (`drain`) and for the clients of an older check (`older`: they
    /// go first, as everywhere).
    fn node_host(
        &self,
        c: usize,
        n: usize,
        lane_waiting: bool,
        lonely: bool,
        drain: bool,
    ) -> Option<(Host, u64)> {
        self.open_node(c, n, lane_waiting, lonely, drain).ok()
    }

    /// `node_host`, or why the node is closed to the client's entries.
    fn open_node(
        &self,
        c: usize,
        n: usize,
        lane_waiting: bool,
        lonely: bool,
        drain: bool,
    ) -> Result<(Host, u64), Closed> {
        if self.uses(c, n).is_none() {
            return Err(Closed::Unknown);
        }
        if let Some(&(owner, _)) = self
            .reserved
            .iter()
            .find(|&&(owner, m)| m == n && !(lonely && owner == c))
        {
            return Err(Closed::Reserved(owner));
        }
        if let Some(&(owner, k, _)) = self
            .drains
            .iter()
            .find(|&&(owner, _, m)| m == n && !(drain && owner == c) && !self.older(c, owner))
        {
            return Err(Closed::Held(owner, k));
        }
        let node = &self.nodes[n];
        let reading = node.reading.ok_or(Closed::Silent)?;
        let rules = &self.asks[c].rules;
        let mut running = self.running_on(c, Place::Node(n));
        // A timing-sensitive entry (a test of the profile's mark, a UI
        // entry sensitive to load) starts on a node only below the
        // sensitive threshold (`schedule::admit_node`), and nothing else is
        // placed there while it runs (mitcad#2953).
        if running.sensitive > 0 {
            return Err(Closed::Timing);
        }
        keep_apart(&mut running);
        let budget = self.budget_on(c, n, running.memory).ok_or(Closed::Silent)?;
        let now = Now {
            load: reading.cpu_share(),
            available: Some(reading.available),
            lane_waiting,
        };
        let limits = cluster::node_limits(&rules.limits(budget, 1), budget, &reading);
        let cap = self.cap_of(c, n, &reading);
        Ok((
            Host {
                running,
                now,
                limits,
            },
            cap,
        ))
    }

    fn node_hosts(
        &self,
        c: usize,
        lane_waiting: bool,
        lonely: bool,
    ) -> (Vec<Option<Host>>, Vec<u64>) {
        (0..self.nodes.len())
            .map(
                |n| match self.node_host(c, n, lane_waiting, lonely, false) {
                    Some((host, cap)) => (Some(host), cap),
                    None => (None, 0),
                },
            )
            .unzip()
    }

    /// The client's ready entry a node takes now, each as a node takes it
    /// (`Entry::node_candidate`): a timing-sensitive entry first, on the
    /// least loaded node that takes it (`calmest`), else `cluster::place`.
    /// While `SENSITIVE_NODES` nodes hold a timing-sensitive entry
    /// (`sensitive_full`), no node takes one (mitcad#2984).
    fn on_node(
        &self,
        c: usize,
        ready: &[usize],
        hosts: &[Option<Host>],
        caps: &[u64],
    ) -> Option<(usize, usize)> {
        let ask = &self.asks[c];
        let full = self.sensitive_full();
        let ready: Vec<usize> = ready
            .iter()
            .copied()
            .filter(|&k| !(full && ask.ready[k].sensitive))
            .collect();
        let candidates: Vec<Candidate> = ready
            .iter()
            .map(|&k| ask.ready[k].node_candidate())
            .collect();
        let movable: Vec<Movable> = ready
            .iter()
            .map(|&k| ask.ready[k].movable_under(&ask.rules, hosts, caps))
            .collect();
        calmest(&candidates, &movable, hosts, caps)
            .or_else(|| cluster::place(&candidates, &movable, hosts, caps))
            .map(|(k, n)| (ready[k], n))
    }

    /// Which of the client's long entries a node is held for (`drained`:
    /// the entry and its node, `hold_for_long`) starts on a node now, and
    /// where: on its own node when that takes it, else on one of the other
    /// nodes (`hosts`, `caps`: the client's, the held ones left out) that
    /// takes it now (`cluster::place`). The highest rank first.
    fn on_drained(
        &self,
        c: usize,
        drained: &[(usize, usize)],
        lane_waiting: bool,
        hosts: &[Option<Host>],
        caps: &[u64],
    ) -> Option<(usize, usize)> {
        let ask = &self.asks[c];
        let mut drained = drained.to_vec();
        drained.sort_by(|&(a, _), &(b, _)| ask.ready[b].rank.total_cmp(&ask.ready[a].rank));
        for (k, n) in drained {
            let e = &ask.ready[k];
            // A timed test's node (`hold_for_timed`): another check's entry
            // placed in this decision may have been the last one allowed.
            if e.sensitive && self.sensitive_full() {
                continue;
            }
            let candidate = e.node_candidate();
            let movable = e.movable_under(&ask.rules, hosts, caps);
            if let Some((host, cap)) = self.node_host(c, n, lane_waiting, false, true)
                && cluster::takes(&candidate, &movable, &host, cap)
            {
                return Some((k, n));
            }
            if let Some((_, h)) = cluster::place(&[candidate], &[movable], hosts, caps) {
                return Some((k, h));
            }
        }
        None
    }

    /// The client's budget on the machine of the runs: its free budget over
    /// every client's entries there (their predictions and what they may
    /// still grow into), or its budget as given; less what the older
    /// checks' claims hold.
    fn local_budget(&self, c: usize, running: &Running) -> u64 {
        let rules = &self.asks[c].rules;
        let budget = match rules.free_reserve {
            Some(reserve) => {
                let pending: u64 = self
                    .running
                    .iter()
                    .filter(|(_, _, at)| *at == Place::Local)
                    .map(|(_, e, _)| e.pending())
                    .sum();
                schedule::free_budget(
                    rules.budget,
                    running.memory,
                    pending,
                    rules.available,
                    reserve,
                )
            }
            None => rules.budget,
        };
        budget.saturating_sub(self.held)
    }

    /// The busy threads of the machine of the runs at the client's decision
    /// (mitcad#7341): those the service measured, whoever keeps them busy
    /// (the queue's entries, a build, another job), and the predicted cores
    /// of the entries placed there since (`LOAD_SEEN`); or the predicted
    /// cores of all its entries there where more. None while not measured.
    fn busy_here(&self, c: usize) -> Option<f64> {
        let rules = &self.asks[c].rules;
        let measured = rules.measured? * rules.cores.max(1.0);
        let here = |e: &&(usize, Entry, Place)| e.2 == Place::Local;
        let booked: f64 = self.running.iter().filter(here).map(|r| r.1.cores).sum();
        let fresh: f64 = self
            .running
            .iter()
            .filter(here)
            .filter(|r| r.1.ago.is_some_and(|ago| ago < LOAD_SEEN))
            .map(|r| r.1.cores)
            .sum();
        Some((measured + fresh).max(booked))
    }

    /// Whether an entry waits for a node rather than starting on the machine
    /// of the runs because that machine is busy: one of the client's nodes
    /// (`usable`, `caps`) could take it (`may_leave`) once what runs there
    /// ends, or takes it now, and
    ///
    /// - it is a UI entry (mitcad#7341) or one predicted from its own runs
    ///   at `BUSY_WALL` or more (mitcad#7469), and that machine's busy
    ///   threads with its own would pass its whole cores
    ///   (`Rules::full_cores`); or
    /// - it is timing-sensitive, and that machine is not calm
    ///   (`Rules::sensitive_load`; mitcad#7469).
    ///
    /// For a test of the first kind that is not timing-sensitive it is a node
    /// that will take it (`cluster::will_take`, mitcad#7512), as for the
    /// longer tests, which wait for such a node on a calm machine too.
    ///
    /// An idle node that refuses it holds nothing back: it then starts here
    /// as before. So does an entry only this machine runs, and every entry
    /// without a node.
    ///
    /// The UI step said its machine's load was 0, so UI entries started
    /// there up to their cap however busy builds and other jobs kept it. By
    /// the machine's samples over some 8500 UI runs of 30.11. to 27.12.2026
    /// they took the nodes' time there below half its threads busy, 1.1
    /// times it at 50 to 60 %, 1.45 times at 80 to 90 % and 2.1 times above
    /// 90 %, where five of six ran. Which tests that hit changed from
    /// check to check, and the timing alarm found 19 slower at once.
    ///
    /// With the UI entries and those of `cluster::WAIT_WALL` on the nodes,
    /// the entries of 2 to 10 s filled this machine instead: a third of them
    /// started here, against a tenth before, and took 1.8 to 2.2 times
    /// their node time (mitcad#7469). A timing-sensitive entry started here
    /// at any load once nothing else of the queue ran here
    /// (`schedule::admit`): 221 s against 42 to 46 s on a node.
    ///
    /// The tests of 5 to 10 s started there up to 30 in one instant when its
    /// load had fallen for a moment (mitcad#7512): 131 of the 226 predicted so
    /// in one check of 27.12.2026, against 17 of the 419 at 10 to 60 s.
    /// `busy_here` counts those placed in the same decision, so such a burst
    /// ends at the whole cores.
    fn waits_while_busy(&self, c: usize, e: &Entry, usable: &[Option<Host>], caps: &[u64]) -> bool {
        let rules = &self.asks[c].rules;
        let whole = if rules.full_cores > 0.0 {
            rules.full_cores.min(rules.cores)
        } else {
            rules.cores
        };
        let Some(busy) = self.busy_here(c) else {
            return false;
        };
        let crowded = (e.ui || (e.known && e.wall >= BUSY_WALL)) && busy + e.cores > whole;
        let not_calm = e.sensitive && busy >= rules.sensitive_load * rules.cores.max(1.0);
        if !crowded && !not_calm {
            return false;
        }
        let movable = e.movable();
        let candidate = e.node_candidate();
        if crowded && !e.ui && !e.sensitive {
            return cluster::will_take_any(&candidate, &movable, usable, caps);
        }
        usable.iter().zip(caps).any(|(host, &cap)| {
            host.as_ref().is_some_and(|host| {
                cluster::may_leave(&movable, cap)
                    && (host.running.count > 0 || cluster::takes(&candidate, &movable, host, cap))
            })
        })
    }

    /// Whether a timing-sensitive entry waits for one of the nodes that hold
    /// one (`sensitive_full`) rather than starting on the machine of the runs
    /// (mitcad#7460): it is predicted at `cluster::node_wall` or more, as
    /// every entry that waits for a node, and a node could take it once its
    /// entries have ended (`could_take`). A rerun keeps its own rule, and a
    /// node-only entry no node could take starts there at once (`strand`).
    ///
    /// Calm there tells only the moment. At the compile gate that machine has
    /// just ended its build, so it is calm, and the check's other entries and
    /// the next bundle's compiles fill it seconds later. In the checks of
    /// bundle-dev-1332 and -1333 `core.mcp` and `app.unit-6` took the two
    /// nodes there, so `core.model` (28 s on a node) started on the machine of
    /// the runs both times, at a load of 0.94 to 0.96, and took 58 and 64 s;
    /// `cli.f3d_reported_symmetric_extent` took 221 s there against 46 s. The
    /// two nodes ran such entries for 20 to 50 % of a check, and the last one
    /// ended minutes before it, so there is room for the few that wait.
    fn sensitive_waits(&self, c: usize, e: &Entry) -> bool {
        e.sensitive
            && !e.rerun
            && e.wall >= cluster::node_wall(e.ui, e.known)
            && self.could_take(c, e)
    }

    /// The client's ready entry that starts on the machine of the runs, as
    /// its own run would choose it there (admission, the first claim on
    /// memory, the entries only this machine can run first, the pick); and
    /// the memory of its claimant when that waits for memory. Its own
    /// tests at once are its `max_parallel`, the other clients' entries
    /// there besides. `usable` and `caps`: the nodes the client may use
    /// (`place_client`), for what waits for a node (`cluster::here_first`).
    fn here(
        &self,
        c: usize,
        ready: &[usize],
        lane_waiting: bool,
        nodes_first: bool,
        usable: &[Option<Host>],
        caps: &[u64],
    ) -> (Option<usize>, Option<u64>) {
        let ask = &self.asks[c];
        let rules = &ask.rules;
        let running = self.running_on(c, Place::Local);
        let others = running
            .count
            .saturating_sub(self.own_count(c, Place::Local));
        let budget = self.local_budget(c, &running);
        let limits = rules.limits(budget, rules.max_parallel.saturating_add(others));
        let now = Now {
            load: rules.load,
            available: rules.available,
            lane_waiting,
        };
        let all: Vec<Candidate> = ready.iter().map(|&k| ask.ready[k].candidate()).collect();
        let refusals: Vec<_> = all
            .iter()
            .map(|candidate| schedule::admit(candidate, &running, &now, &limits))
            .collect();
        let claim = schedule::claimant(&all, &refusals, rules.budget);
        let admissible: Vec<usize> = (0..all.len())
            .filter(|&k| refusals[k].is_ok())
            .filter(|&k| match claim {
                Some(h) if h != k => schedule::leaves_room(&all[k], &all[h], &running, &limits),
                _ => true,
            })
            .collect();
        let waiting = claim
            .filter(|&h| refusals[h].is_err())
            .map(|h| all[h].prediction.memory);
        // While `SENSITIVE_NODES` nodes hold a timing-sensitive entry, no
        // node takes another one: it is among those only this machine runs
        // now, and starts here when this machine is calm (its admission,
        // `--sensitive-load`), else waits (mitcad#2984), also while nothing
        // of the queue runs here and only other jobs keep the machine busy
        // (`waits_while_busy`, mitcad#7469); but one that waits for a node
        // waits for one of those two (mitcad#7460).
        let full = self.sensitive_full();
        let admissible: Vec<usize> = if nodes_first {
            let movable: Vec<Movable> = admissible
                .iter()
                .map(|&k| {
                    let e = &ask.ready[ready[k]];
                    let mut m = e.movable_under(rules, usable, caps);
                    let waits = self.waits_while_busy(c, e, usable, caps)
                        || (full && self.sensitive_waits(c, e));
                    m.fixture |= full && e.sensitive && !waits;
                    m.for_a_node |= waits;
                    // A node-only entry no node could take (mitcad#4852)
                    // waits for none here either.
                    m.for_a_node &= !self.stranded.contains(&(c, ready[k]));
                    m
                })
                .collect();
            cluster::here_first(&movable, caps)
                .into_iter()
                .map(|j| admissible[j])
                .collect()
        } else {
            admissible
        };
        let candidates: Vec<Candidate> = admissible.iter().map(|&k| all[k].clone()).collect();
        let picked = schedule::pick(&candidates, &running, &now, &limits);
        (picked.map(|j| ready[admissible[j]]), waiting)
    }

    fn grant(
        &mut self,
        c: usize,
        k: usize,
        place: Place,
        granted: &mut [bool],
        placed: &mut Vec<Placed>,
    ) {
        let asks: &'a [Ask] = self.asks;
        granted[k] = true;
        let host = match place {
            Place::Node(n) => self
                .uses(c, n)
                .unwrap_or(self.nodes[n].name.as_str())
                .to_owned(),
            Place::Local | Place::Elsewhere => LOCAL.to_owned(),
        };
        // A node held for the entry is free again (`hold_for_long`).
        self.drains.retain(|&(owner, j, _)| !(owner == c && j == k));
        let mut entry = asks[c].ready[k].clone();
        entry.host = Some(host.clone());
        entry.current = None;
        entry.ago = Some(0.0);
        self.running.push((c, entry, place));
        placed.push(Placed {
            client: c,
            name: asks[c].ready[k].name.clone(),
            host,
        });
    }

    /// Places the client's ready entries as its run would (the nodes first
    /// unless it keeps the old order), until none starts. Its UI entries
    /// whose room is 0 come first (mitcad#2965, `Entry::lonely`): each on a
    /// node that admits it (none with a UI entry running, as its room says;
    /// none with a timing-sensitive entry, `keep_apart`), the nodes held for
    /// them (`reserve`) included; while none does, they wait, and the
    /// machine of the runs takes them only when no node the client may use
    /// could (`lonely_on_nodes`).
    fn place_client(&mut self, c: usize, placed: &mut Vec<Placed>) {
        let asks: &'a [Ask] = self.asks;
        let ask = &asks[c];
        let mut granted = vec![false; ask.ready.len()];
        let mut claim = None;
        let lonely: Vec<usize> = (0..ask.ready.len())
            .filter(|&k| self.lonely_on_nodes(c, &ask.ready[k]))
            .collect();
        loop {
            let mut ready: Vec<usize> = (0..ask.ready.len()).filter(|&k| !granted[k]).collect();
            if ready.is_empty() {
                break;
            }
            let lane_waiting = self.lane_waiting(c, &granted);
            let waiting: Vec<usize> = lonely.iter().copied().filter(|&k| !granted[k]).collect();
            if !waiting.is_empty() {
                let (hosts, caps) = self.node_hosts(c, lane_waiting, true);
                if let Some((k, n)) = self.on_node(c, &waiting, &hosts, &caps) {
                    self.grant(c, k, Place::Node(n), &mut granted, placed);
                    continue;
                }
                ready.retain(|k| !waiting.contains(k));
                if ready.is_empty() {
                    break;
                }
            }
            let (hosts, caps) = self.node_hosts(c, lane_waiting, false);
            // Its long entries a node is held for (`hold_for_long`): each
            // on that node as soon as it takes it, else on another node that
            // takes it now; not through `on_node`, which would hold a second
            // node for it. The machine of the runs may still take them.
            let drained: Vec<(usize, usize)> = self
                .drains
                .iter()
                .filter(|&&(owner, k, _)| owner == c && !granted[k])
                .map(|&(_, k, n)| (k, n))
                .collect();
            if let Some((k, n)) = self.on_drained(c, &drained, lane_waiting, &hosts, &caps) {
                self.grant(c, k, Place::Node(n), &mut granted, placed);
                continue;
            }
            let to_nodes: Vec<usize> = ready
                .iter()
                .copied()
                .filter(|&k| !drained.iter().any(|&(j, _)| j == k))
                .collect();
            // The nodes it may use, those held for its long entries among
            // them, so that what such a node could take still waits for a
            // node rather than starting here (`cluster::here_first`), and a
            // long entry one of them will take waits for it (mitcad#4067).
            let (mut usable, mut usable_caps): (Vec<Option<Host>>, Vec<u64>) = hosts
                .iter()
                .zip(&caps)
                .filter(|(host, _)| host.is_some())
                .map(|(host, &cap)| (host.clone(), cap))
                .unzip();
            for &(_, n) in &drained {
                if let Some((host, cap)) = self.node_host(c, n, lane_waiting, false, true) {
                    usable.push(Some(host));
                    usable_caps.push(cap);
                }
            }
            let nodes_first = !ask.rules.local_first && !usable.is_empty();
            if nodes_first && let Some((k, n)) = self.on_node(c, &to_nodes, &hosts, &caps) {
                self.grant(c, k, Place::Node(n), &mut granted, placed);
                continue;
            }
            // A node-only entry (mitcad#4759) never starts on the machine of
            // the runs: it waits for a node; but a run's test no node could
            // take starts here at once (mitcad#4852, `strand`).
            let local: Vec<usize> = ready
                .iter()
                .copied()
                .filter(|&k| !ask.ready[k].node_only || self.stranded.contains(&(c, k)))
                .collect();
            let (here, waiting) =
                self.here(c, &local, lane_waiting, nodes_first, &usable, &usable_caps);
            claim = waiting;
            if let Some(k) = here {
                self.grant(c, k, Place::Local, &mut granted, placed);
                continue;
            }
            if !nodes_first
                && !usable.is_empty()
                && let Some((k, n)) = self.on_node(c, &to_nodes, &hosts, &caps)
            {
                self.grant(c, k, Place::Node(n), &mut granted, placed);
                continue;
            }
            break;
        }
        // Its first claim on this machine's memory holds the clients after
        // it (the newer checks) to what leaves it room.
        if let Some(memory) = claim {
            self.held = self.held.saturating_add(memory);
        }
    }
}

/// From how long after its start a node's readings tell what an entry
/// without a history keeps busy (`Service::note_shown`, mitcad#7520): the
/// agent's load is a mean over its last seconds, so an earlier reading may
/// still show what ran there before.
const SHOWN_AFTER: Duration = Duration::from_secs(10);
/// The least time between two readings counted for an entry: every client's
/// question sees the same reading until the agent gives the next.
const SHOWN_EVERY: Duration = Duration::from_millis(500);

/// What a node's readings showed an entry without a history keep busy there
/// (`Service::note_shown`, mitcad#7520): the sum of the cores of each
/// reading, how many there were, and when the last one was taken.
#[derive(Clone, Copy, Debug)]
struct Shown {
    cores: f64,
    readings: u32,
    last: Instant,
}

impl Shown {
    /// The mean over the readings: a test of serial and parallel stretches
    /// books what it keeps busy over its run, not the last moment's.
    fn mean(&self) -> f64 {
        self.cores / f64::from(self.readings.max(1))
    }
}

/// A client the service knows: its last question, when it asked, when
/// each of its running entries was placed, with the wall time predicted
/// for it then (`Entry::placed_wall`), and what the nodes showed those
/// without a history keep busy (`Service::note_shown`).
struct Client {
    ask: Ask,
    seen: Instant,
    started: HashMap<String, (Instant, f64)>,
    shown: HashMap<String, Shown>,
}

/// The queue's state between requests.
#[derive(Default)]
pub struct Service {
    clients: Vec<Client>,
    /// Its program, as its answers name it (`Reply::program`).
    pub program: String,
    /// Until when it places nothing while a node has no reading yet
    /// (`WARM_UP`; None: it places at once).
    pub warm_until: Option<Instant>,
    /// The load of its own machine, the machine of the runs (0 to 1), over
    /// the last `LOAD_EVERY` (`serve`; None: not measured), for every
    /// client's decision (`Rules::measured`, mitcad#7329, mitcad#7341).
    pub load: Option<f64>,
    /// Each node's idle readings, by its address (`note_idle`,
    /// mitcad#5656).
    idle: HashMap<String, IdleMemory>,
    /// Why each node took no more tests, by its name (`note_refusals`).
    refused: HashMap<String, refusal::Stood>,
}

impl Service {
    /// Notes each node's reading with the queue's entries running there,
    /// over every client, and the room its compiles reserve
    /// (`IdleMemory::note`, mitcad#5656, mitcad#5631), and gives the
    /// nodes with the smallest idle reading kept of each
    /// (`NodeView::idle_available`), for "a node could take it"
    /// (`cluster::idle_cap`).
    fn note_idle(&mut self, nodes: &[NodeView], now: Instant) -> Vec<NodeView> {
        nodes
            .iter()
            .map(|node| {
                let entries = self
                    .clients
                    .iter()
                    .flat_map(|k| &k.ask.running)
                    .filter(|e| host_name(nodes, e.host.as_deref()) == node.name)
                    .count();
                let memory = self.idle.entry(node.ip.clone()).or_default();
                match node.reading {
                    Some(reading) => {
                        let at = now.checked_sub(node.age).unwrap_or(now);
                        memory.note(reading.available, reading.reserved, at, entries, now);
                    }
                    None if entries > 0 => memory.busy = Some(now),
                    None => {}
                }
                NodeView {
                    idle_available: memory.smallest(now),
                    ..node.clone()
                }
            })
            .collect()
    }

    /// Notes what each node's reading shows its entries without a history
    /// (`Entry::guessed`) keep busy (mitcad#7520): the node's busy threads
    /// beyond the cores all its entries book, in equal parts to those
    /// entries, each on top of its guess. A running entry then books the
    /// mean of its readings where that is more than its guess (`ask`).
    ///
    /// The measured load alone (`schedule::effective_load`) does not hold
    /// the other entries off such a node: whenever the test does its serial
    /// work the load is low for a moment, and an entry starts there.
    /// bundle-dev-1336's `cli.combine_wrapped_tube_ring_reported.bent-Body92`
    /// booked 4.2 cores, its siblings' median, and kept 10 busy for 979 s;
    /// `ui-render-image` started beside it and took 69 s instead of 53 s.
    ///
    /// Not from a reading while the node's compiles reserve room there
    /// (`Reading::reserved`): their threads are not the entries'.
    fn note_shown(&mut self, nodes: &[NodeView], now: Instant) {
        for node in nodes {
            let Some(reading) = node.reading.filter(|r| r.reserved == 0) else {
                continue;
            };
            let at = now.checked_sub(node.age).unwrap_or(now);
            let here = |e: &Entry| host_name(nodes, e.host.as_deref()) == node.name;
            let mut booked = 0.0;
            let mut guessed = 0_u32;
            for e in self.clients.iter().flat_map(|k| &k.ask.running) {
                if here(e) {
                    booked += e.cores;
                    guessed += u32::from(e.guessed());
                }
            }
            if guessed == 0 {
                continue;
            }
            let busy = reading.load * reading.threads as f64;
            let beyond = (busy - booked) / f64::from(guessed);
            for k in &mut self.clients {
                for e in k.ask.running.iter().filter(|e| e.guessed() && here(e)) {
                    // Only an entry this service placed: of another it does
                    // not know since when it runs.
                    let Some(&(started, _)) = k.started.get(&e.name) else {
                        continue;
                    };
                    if at < started + SHOWN_AFTER {
                        continue;
                    }
                    let cores = (e.cores + beyond).max(0.0);
                    match k.shown.get_mut(&e.name) {
                        Some(shown) if at < shown.last + SHOWN_EVERY => {}
                        Some(shown) => {
                            shown.cores += cores;
                            shown.readings += 1;
                            shown.last = at;
                        }
                        None => {
                            let first = Shown {
                                cores,
                                readings: 1,
                                last: at,
                            };
                            k.shown.insert(e.name.clone(), first);
                        }
                    }
                }
            }
        }
    }

    /// Whether no client is known: the service may end without leaving a
    /// check's runs without their queue (`serve`, a replaced program).
    pub fn idle(&self) -> bool {
        self.clients.is_empty()
    }

    /// Answers a request. `alive`: whether a client's process still runs.
    pub fn handle(
        &mut self,
        request: Request,
        nodes: &[NodeView],
        now: Instant,
        alive: &dyn Fn(u32) -> bool,
    ) -> Reply {
        let mut reply = Reply {
            format: FORMAT,
            rules: rules_id(),
            program: self.program.clone(),
            kinds: KINDS.iter().map(|kind| (*kind).to_owned()).collect(),
            ..Reply::default()
        };
        match request {
            Request::Ping => reply.note = self.line(),
            Request::State => reply.state = Some(self.state(nodes, now)),
            Request::Done { check, client } => {
                self.clients
                    .retain(|k| !(k.ask.check == check && k.ask.client == client));
                self.settle_refusals(now);
            }
            Request::Ask(ask) if ask.format != FORMAT => {
                reply.error = Some(format!(
                    "the queue speaks format {FORMAT}, the client {}",
                    ask.format
                ));
            }
            Request::Ask(ask) => {
                let (check, client) = (ask.check.clone(), ask.client.clone());
                reply.start = self.ask(*ask, nodes, now, alive);
                reply.beside = self.beside(&check, &client, nodes);
            }
        }
        reply
    }

    /// The client's running UI entries and the UI entries beside each on
    /// its host, over every client (`Reply::beside`).
    fn beside(&self, check: &str, client: &str, nodes: &[NodeView]) -> BTreeMap<String, usize> {
        let Some(own) = self
            .clients
            .iter()
            .find(|k| k.ask.check == check && k.ask.client == client)
        else {
            return BTreeMap::new();
        };
        let hosts: Vec<String> = self
            .clients
            .iter()
            .flat_map(|k| &k.ask.running)
            .filter(|e| e.ui)
            .map(|e| host_name(nodes, e.host.as_deref()))
            .collect();
        own.ask
            .running
            .iter()
            .filter(|e| e.ui)
            .map(|e| {
                let at = host_name(nodes, e.host.as_deref());
                let on = hosts.iter().filter(|h| **h == at).count();
                (e.name.clone(), on.saturating_sub(1))
            })
            .collect()
    }

    fn ask(
        &mut self,
        ask: Ask,
        nodes: &[NodeView],
        now: Instant,
        alive: &dyn Fn(u32) -> bool,
    ) -> Vec<Grant> {
        self.drop_gone(now, alive);
        let known = self
            .clients
            .iter()
            .position(|k| k.ask.check == ask.check && k.ask.client == ask.client);
        let index = match known {
            Some(i) => {
                let k = &mut self.clients[i];
                k.started
                    .retain(|name, _| ask.running.iter().any(|e| e.name == *name));
                k.shown
                    .retain(|name, _| ask.running.iter().any(|e| e.name == *name));
                k.ask = ask;
                k.seen = now;
                i
            }
            None => {
                self.clients.push(Client {
                    ask,
                    seen: now,
                    started: HashMap::new(),
                    shown: HashMap::new(),
                });
                self.clients.len() - 1
            }
        };
        // Just started (its program replaced, or its service restarted):
        // a node without a reading of its agent yet takes nothing, so the
        // entries wait for the readings rather than all starting here.
        // Each node's idle readings, for what it can give once idle
        // (mitcad#5656).
        let nodes = &self.note_idle(nodes, now);
        if self.warming(nodes, now) {
            return Vec::new();
        }
        // What the entries without a history keep busy (mitcad#7520).
        self.note_shown(nodes, now);
        let asks: Vec<Ask> = self
            .clients
            .iter()
            .map(|k| {
                let mut ask = k.ask.clone();
                ask.rules.measured = self.load;
                for e in &mut ask.running {
                    let placed = k.started.get(&e.name);
                    let ago = placed.map_or(f64::MAX, |(at, _)| {
                        now.saturating_duration_since(*at).as_secs_f64()
                    });
                    e.ago = Some(ago);
                    e.placed_wall = placed.map(|&(_, wall)| wall);
                    if let Some(shown) = k.shown.get(&e.name) {
                        e.cores = e.cores.max(shown.mean());
                    }
                }
                ask
            })
            .collect();
        let (world, placed) = decide_in(&asks, nodes);
        let refusals = world.refusals(index);
        self.note_refusals(nodes, refusals, now);
        let k = &mut self.clients[index];
        let mut grants = Vec::new();
        for p in placed.into_iter().filter(|p| p.client == index) {
            let mut wall = 0.0;
            if let Some(at) = k.ask.ready.iter().position(|e| e.name == p.name) {
                let mut entry = k.ask.ready.remove(at);
                wall = entry.wall;
                entry.host = Some(p.host.clone());
                entry.current = None;
                k.ask.running.push(entry);
            }
            k.started.insert(p.name.clone(), (now, wall));
            k.shown.remove(&p.name);
            grants.push(Grant {
                name: p.name,
                host: p.host,
            });
        }
        grants
    }

    /// Gives up the clients whose process has ended or that have not asked
    /// for `SILENT`: their entries no longer hold a host.
    pub fn drop_gone(&mut self, now: Instant, alive: &dyn Fn(u32) -> bool) {
        self.clients
            .retain(|k| alive(k.ask.pid) && now.saturating_duration_since(k.seen) < SILENT);
        self.settle_refusals(now);
    }

    /// Notes why each node takes no more tests after a decision (W-164,
    /// `World::refusals`), for the state.
    fn note_refusals(
        &mut self,
        nodes: &[NodeView],
        refusals: Vec<Option<refusal::Refused>>,
        now: Instant,
    ) {
        for (node, refused) in nodes.iter().zip(refusals) {
            self.refused
                .entry(node.name.clone())
                .or_default()
                .note(now, refused);
        }
    }

    /// Once no entry waits any more no node refuses one: no decision comes
    /// that would note it.
    fn settle_refusals(&mut self, now: Instant) {
        if self.clients.iter().all(|k| k.ask.ready.is_empty()) {
            for stood in self.refused.values_mut() {
                stood.note(now, None);
            }
        }
    }

    /// Whether it places nothing now (`warm_until`, `WARM_UP`): it has just
    /// started and a node has no reading yet.
    pub fn warming(&self, nodes: &[NodeView], now: Instant) -> bool {
        self.warm_until.is_some_and(|until| now < until)
            && nodes.iter().any(|n| n.reading.is_none())
    }

    /// The ping's line, with its build of the placement rules
    /// (`rules_id`, mitcad#4054).
    pub fn line(&self) -> String {
        let mut checks: Vec<&str> = self.clients.iter().map(|k| k.ask.check.as_str()).collect();
        checks.sort_unstable();
        checks.dedup();
        let ready: usize = self.clients.iter().map(|k| k.ask.ready.len()).sum();
        let running: usize = self.clients.iter().map(|k| k.ask.running.len()).sum();
        format!(
            "the test queue (format {FORMAT}, rules {}): {} checks, {} clients, {ready} entries waiting, {running} running",
            rules_id(),
            checks.len(),
            self.clients.len()
        )
    }

    /// The state for the dashboard (the state file): each check by age,
    /// its clients, its entries waiting (ready, not yet placed) and running,
    /// those per host, the first names waiting; each node with its entries,
    /// why it takes no more of those waiting, and for how many seconds of
    /// the last ten minutes each reason stood (W-164, `World::refusals`).
    pub fn state(&self, nodes: &[NodeView], now: Instant) -> Value {
        let host_name = |host: Option<&str>| host_name(nodes, host);
        let mut checks: BTreeMap<(u64, &str), Vec<&Client>> = BTreeMap::new();
        for k in &self.clients {
            checks
                .entry((k.ask.since, k.ask.check.as_str()))
                .or_default()
                .push(k);
        }
        let checks: Vec<Value> = checks
            .iter()
            .map(|((since, check), clients)| {
                let ready: usize = clients.iter().map(|k| k.ask.ready.len()).sum();
                let running: usize = clients.iter().map(|k| k.ask.running.len()).sum();
                let mut hosts: BTreeMap<String, usize> = BTreeMap::new();
                for e in clients.iter().flat_map(|k| &k.ask.running) {
                    *hosts.entry(host_name(e.host.as_deref())).or_default() += 1;
                }
                let waiting: Vec<&str> = clients
                    .iter()
                    .flat_map(|k| k.ask.ready.iter().map(|e| e.name.as_str()))
                    .take(12)
                    .collect();
                let each: Vec<Value> = clients
                    .iter()
                    .map(|k| {
                        json!({
                            "client": k.ask.client,
                            "ready": k.ask.ready.len(),
                            "running": k.ask.running.len(),
                        })
                    })
                    .collect();
                json!({
                    "check": check,
                    "since": since,
                    "clients": each,
                    "ready": ready,
                    "running": running,
                    "hosts": hosts,
                    "waiting": waiting,
                })
            })
            .collect();
        let nodes: Vec<Value> = nodes
            .iter()
            .map(|n| {
                let entries = self
                    .clients
                    .iter()
                    .flat_map(|k| &k.ask.running)
                    .filter(|e| host_name(e.host.as_deref()) == n.name)
                    .count();
                let refused = self.refused.get(&n.name);
                json!({
                    "name": n.name,
                    "ip": n.ip,
                    "entries": entries,
                    "threads": n.reading.map(|r| r.threads),
                    "cores": n.reading.map(|r| r.cores),
                    "available": n.reading.map(|r| r.available),
                    "load": n.reading.map(|r| r.load),
                    "refusal": refused.and_then(refusal::Stood::last),
                    "refused_seconds": refused.map(|r| r.seconds(now)).unwrap_or_default(),
                })
            })
            .collect();
        json!({
            "format": FORMAT,
            "time": unix_now(),
            "checks": checks,
            "nodes": nodes,
        })
    }
}

/// The queue's socket: `--queue-socket`, else `MITCAD_TEST_QUEUE`, else
/// `~/.cache/mitcad/mitcad-testrun-queue.sock`.
pub fn socket_path(option: Option<&Path>) -> PathBuf {
    if let Some(path) = option {
        return path.to_owned();
    }
    if let Some(value) = std::env::var_os(SOCKET_VARIABLE).filter(|v| !v.is_empty()) {
        return PathBuf::from(value);
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join(".cache").join("mitcad").join(SOCKET_NAME)
}

/// The service's state file: `--queue-state`, else `state/queue.json` in
/// the cluster's folder when it has one, else beside the socket.
#[cfg(unix)]
fn state_path(o: &Options, cluster_dir: Option<&Path>, socket: &Path) -> PathBuf {
    if let Some(path) = &o.queue_state {
        return path.clone();
    }
    if let Some(dir) = cluster_dir.map(|d| d.join("state")).filter(|d| d.is_dir()) {
        return dir.join(STATE_NAME);
    }
    socket.with_file_name(STATE_NAME)
}

/// The check a client belongs to: `--queue-check`, else
/// `MITCAD_QUEUE_CHECK`, else `default`; since when it runs:
/// `--queue-since`, else `MITCAD_QUEUE_SINCE`, else now.
fn identity(o: &Options, default: &str) -> (String, u64) {
    let check = o
        .queue_check
        .clone()
        .or_else(|| std::env::var(CHECK_VARIABLE).ok().filter(|v| !v.is_empty()))
        .unwrap_or_else(|| default.to_owned());
    let since = o
        .queue_since
        .or_else(|| {
            std::env::var(SINCE_VARIABLE)
                .ok()
                .and_then(|v| v.trim().parse().ok())
        })
        .unwrap_or_else(unix_now);
    (check, since)
}

/// Why a request got no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The queue is there but did not take the request or answer it in
    /// time ("temporarily unavailable" or timed out, mitcad#7560): it is
    /// asked again.
    Busy(String),
    /// No queue there, or no use asking it again.
    Gone(String),
}

/// How long a client tries (`PATIENCE`): to connect, for the request and
/// for its answer, and its pauses before it asks a busy queue again.
#[derive(Clone, Copy, Debug)]
struct Patience {
    connect: Duration,
    answer: Duration,
    pauses: &'static [Duration],
}

/// The failure of a step of a request: a timeout on a Unix socket reads
/// "Resource temporarily unavailable" (`WouldBlock`).
#[cfg(unix)]
fn failure(what: &str, e: &std::io::Error) -> Failure {
    use std::io::ErrorKind;
    let text = format!("{what}: {e}");
    match e.kind() {
        ErrorKind::WouldBlock | ErrorKind::TimedOut => Failure::Busy(text),
        _ => Failure::Gone(text),
    }
}

/// One request and its answer; an answer with an error is an error. A
/// socket that does not take the connection is tried again for
/// `CONNECT_GRACE` (mitcad#4054: the service restarting with a replaced
/// program), a busy queue after each of `BUSY_PAUSES` (mitcad#7560). It
/// waits meanwhile: a run with tests to watch uses `Link::ask_now`.
pub fn exchange(path: &Path, request: &Request) -> Result<Reply, String> {
    exchange_with(path, request, &PATIENCE)
}

/// `exchange` with this patience.
fn exchange_with(path: &Path, request: &Request, patience: &Patience) -> Result<Reply, String> {
    let mut pauses = patience.pauses.iter();
    loop {
        match ask_once(path, request, patience) {
            Ok(reply) => return Ok(reply),
            Err(Failure::Gone(e)) => return Err(e),
            Err(Failure::Busy(e)) => match pauses.next() {
                Some(pause) => std::thread::sleep(*pause),
                None => return Err(asked_out(&e, patience)),
            },
        }
    }
}

/// Why a queue that stayed busy over every try is given up.
fn asked_out(e: &str, patience: &Patience) -> String {
    format!("{e}, asked {} times", patience.pauses.len() + 1)
}

/// One try of a request (its connection for at most `patience.connect`).
#[cfg(unix)]
fn ask_once(path: &Path, request: &Request, patience: &Patience) -> Result<Reply, Failure> {
    use std::os::unix::net::UnixStream;
    let since = Instant::now();
    let stream = loop {
        match UnixStream::connect(path) {
            Ok(stream) => break stream,
            Err(e) if since.elapsed() >= patience.connect => {
                return Err(failure(&path.display().to_string(), &e));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    let _ = stream.set_read_timeout(Some(patience.answer));
    let _ = stream.set_write_timeout(Some(patience.answer));
    let text = serde_json::to_string(request).map_err(|e| Failure::Gone(e.to_string()))?;
    (&stream)
        .write_all(format!("{text}\n").as_bytes())
        .map_err(|e| failure("cannot ask the queue", &e))?;
    let mut line = String::new();
    BufReader::new(&stream)
        .read_line(&mut line)
        .map_err(|e| failure("no answer from the queue", &e))?;
    if line.trim().is_empty() {
        return Err(Failure::Gone(
            "the queue closed without an answer".to_owned(),
        ));
    }
    let reply: Reply = serde_json::from_str(line.trim())
        .map_err(|e| Failure::Gone(format!("the queue's answer does not parse: {e}")))?;
    match reply.error.clone() {
        Some(error) => Err(Failure::Gone(error)),
        None => Ok(reply),
    }
}

#[cfg(not(unix))]
fn ask_once(_path: &Path, _request: &Request, patience: &Patience) -> Result<Reply, Failure> {
    let _ = (patience.connect, patience.answer);
    Err(Failure::Gone(
        "the test queue is not available on this platform".to_owned(),
    ))
}

/// Whether the queue answers in this format; its line.
pub fn ping(path: &Path) -> Result<String, String> {
    ping_reply(path).map(|reply| reply.note)
}

/// Whether the queue answers in this format; its whole answer (its line,
/// its build of the rules and its program).
pub fn ping_reply(path: &Path) -> Result<Reply, String> {
    let reply = exchange(path, &Request::Ping)?;
    if reply.format != FORMAT {
        return Err(format!(
            "the queue speaks format {}, this runner {FORMAT}",
            reply.format
        ));
    }
    Ok(reply)
}

/// `--queue-ping`: the queue's line, or why it does not answer; a second
/// line when it decides by other placement rules than this runner's
/// (`rules_note`, mitcad#4054).
pub fn ping_command(o: &Options) -> u8 {
    let path = socket_path(o.queue_socket.as_deref());
    match ping_reply(&path) {
        Ok(reply) => {
            println!("{} ({})", reply.note, path.display());
            if let Some(note) = rules_note(&reply.rules, &rules_id()) {
                println!("{note}");
            }
            0
        }
        Err(e) => {
            eprintln!("mitcad-testrun: no test queue at {}: {e}", path.display());
            NOT_ANSWERING
        }
    }
}

/// Copies `program` to `target` through a file beside it and a rename
/// (mitcad#4054, `--queue-install`): the running service keeps the program
/// it started with, and nothing sees half a program. False when `target`
/// already is that program.
pub fn install(program: &Path, target: &Path) -> Result<bool, String> {
    let new = fs::read(program).map_err(|e| format!("cannot read {}: {e}", program.display()))?;
    if fs::read(target).is_ok_and(|old| old == new) {
        return Ok(false);
    }
    let name = target
        .file_name()
        .ok_or_else(|| format!("{} names no file", target.display()))?;
    let mut partial_name = std::ffi::OsString::from(".");
    partial_name.push(name);
    partial_name.push(format!(".install-{}", std::process::id()));
    let partial = target.with_file_name(partial_name);
    // fs::copy keeps the program's permissions (executable).
    fs::copy(program, &partial).map_err(|e| format!("cannot write {}: {e}", partial.display()))?;
    fs::rename(&partial, target).map_err(|e| {
        format!(
            "cannot put {} in place of {}: {e}",
            partial.display(),
            target.display()
        )
    })?;
    Ok(true)
}

/// `--queue-install`: installs this runner as the queue's program (the one
/// its answer names, else `--queue-program FILE`); the service, built from
/// mitcad#4054 on, ends once no check asks it and its user service starts
/// the new program (`serve`). Exit 0 when installed or already the same, 2
/// otherwise.
pub fn install_command(o: &Options) -> u8 {
    let path = socket_path(o.queue_socket.as_deref());
    let reply = ping_reply(&path);
    let named = reply
        .as_ref()
        .ok()
        .map(|r| r.program.clone())
        .filter(|p| !p.is_empty())
        .map(PathBuf::from);
    let Some(target) = o.queue_program.clone().or(named) else {
        let why = match &reply {
            Ok(_) => "it is a build from before mitcad#4054, which does not name it".to_owned(),
            Err(e) => format!("it does not answer: {e}"),
        };
        eprintln!(
            "mitcad-testrun: the test queue at {} does not name its program ({why}); give it with --queue-program FILE",
            path.display()
        );
        return 2;
    };
    let program = match std::env::current_exe() {
        Ok(program) => program,
        Err(e) => {
            eprintln!("mitcad-testrun: this runner's program: {e}");
            return 2;
        }
    };
    match install(&program, &target) {
        Ok(false) => {
            println!(
                "the test queue's program {} already is this runner (rules {})",
                target.display(),
                rules_id()
            );
            0
        }
        Ok(true) => {
            let next = match &reply {
                Ok(r) if !r.program.is_empty() => {
                    "the queue starts it once no check asks it (its user service starts the new program)"
                }
                _ => {
                    "the queue running now does not watch its program: restart its service once (it watches from this build on)"
                }
            };
            println!(
                "installed this runner (rules {}) as the test queue's program {}; {next}",
                rules_id(),
                target.display()
            );
            0
        }
        Err(e) => {
            eprintln!("mitcad-testrun: {e}");
            2
        }
    }
}

/// A run's side (`--queue`): its check, its client and its process, and
/// the queue's build of the placement rules (`Reply::rules`).
pub struct Link {
    path: PathBuf,
    pub check: String,
    pub since: u64,
    pub client: String,
    pid: u32,
    rules: String,
    kinds: Vec<String>,
    patience: Patience,
    /// How often `ask_now` found the queue busy since its last answer, and
    /// until when it is not asked again.
    busy: usize,
    again: Option<Instant>,
}

/// The queue's answer to a run that goes on meanwhile (`Link::ask_now`).
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    /// The entries to start now, and where; the UI entries beside each
    /// running one (`Reply::beside`).
    Placed(Vec<Grant>, BTreeMap<String, usize>),
    /// Busy (why): asked again after this pause (`Link::waits`).
    Later(String, Duration),
    /// Given up (why).
    Gone(String),
}

impl Link {
    /// The queue when it answers; `client`: the run's name within its check
    /// (the name of its output folder), `default_check` its check when the
    /// caller names none (the build tree).
    pub fn open(o: &Options, client: &str, default_check: &str) -> Result<Link, String> {
        let path = socket_path(o.queue_socket.as_deref());
        let reply = ping_reply(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let (check, since) = identity(o, default_check);
        Ok(Link {
            path,
            check,
            since,
            client: client.to_owned(),
            pid: o.queue_pid.unwrap_or_else(std::process::id),
            rules: reply.rules,
            kinds: reply.kinds,
            patience: PATIENCE,
            busy: 0,
            again: None,
        })
    }

    /// Whether the queue keeps entries of `kind` (one of `KINDS`, as its
    /// answer to the ping named them; mitcad#4759).
    pub fn keeps(&self, kind: &str) -> bool {
        self.kinds.iter().any(|k| k == kind)
    }

    /// Whether the queue answers again after an answer that did not come
    /// (mitcad#7521), in this format and with the entry kinds it kept at the
    /// run's start. A socket that takes no connection is not waited for.
    pub fn back(&self) -> bool {
        let at_once = Patience {
            connect: Duration::ZERO,
            ..self.patience
        };
        ask_once(&self.path, &Request::Ping, &at_once).is_ok_and(|reply| {
            reply.format == FORMAT && self.kinds.iter().all(|kind| reply.kinds.contains(kind))
        })
    }

    /// The run's line on its placement; a second one when the queue
    /// decides by other placement rules than this runner's (`rules_note`,
    /// mitcad#4054).
    pub fn line(&self) -> String {
        let line = format!(
            "Placement: through the cluster's test queue ({}), as {} of the check {} (mitcad#2906)",
            self.path.display(),
            self.client,
            self.check
        );
        match rules_note(&self.rules, &rules_id()) {
            Some(note) => format!("{line}\n{note}"),
            None => line,
        }
    }

    fn request(
        &self,
        hosts: Vec<String>,
        rules: Rules,
        ready: Vec<Entry>,
        running: Vec<Entry>,
    ) -> Request {
        Request::from(Ask {
            format: FORMAT,
            check: self.check.clone(),
            since: self.since,
            client: self.client.clone(),
            pid: self.pid,
            hosts,
            rules,
            ready,
            running,
        })
    }

    /// The entries to start now, and where; waits while the queue is busy
    /// (`exchange`).
    pub fn ask(
        &self,
        hosts: Vec<String>,
        rules: Rules,
        ready: Vec<Entry>,
        running: Vec<Entry>,
    ) -> Result<Vec<Grant>, String> {
        let request = self.request(hosts, rules, ready, running);
        exchange_with(&self.path, &request, &self.patience).map(|reply| reply.start)
    }

    /// `ask` for a run that watches its running tests meanwhile
    /// (mitcad#7560): one try, and when the queue is busy the time of the
    /// next one, until then `waits`.
    pub fn ask_now(
        &mut self,
        hosts: Vec<String>,
        rules: Rules,
        ready: Vec<Entry>,
        running: Vec<Entry>,
    ) -> Asked {
        let request = self.request(hosts, rules, ready, running);
        match ask_once(&self.path, &request, &self.patience) {
            Ok(reply) => {
                self.busy = 0;
                self.again = None;
                Asked::Placed(reply.start, reply.beside)
            }
            Err(Failure::Gone(e)) => Asked::Gone(e),
            Err(Failure::Busy(e)) => match self.patience.pauses.get(self.busy) {
                Some(&pause) => {
                    self.busy += 1;
                    self.again = Some(Instant::now() + pause);
                    Asked::Later(e, pause)
                }
                None => {
                    // Once it is back (`back`), its next busy spell anew.
                    self.busy = 0;
                    self.again = None;
                    Asked::Gone(asked_out(&e, &self.patience))
                }
            },
        }
    }

    /// Whether a busy queue is not asked again yet (`ask_now`).
    pub fn waits(&self) -> bool {
        self.again.is_some_and(|at| Instant::now() < at)
    }

    /// Tells the queue what the client runs, in one try: the client says it
    /// again.
    pub fn tell(&self, rules: Rules, running: Vec<Entry>) {
        let request = self.request(Vec::new(), rules, Vec::new(), running);
        let _ = ask_once(&self.path, &request, &self.patience);
    }

    /// The run has ended; in one try, as the queue gives up a client whose
    /// process has ended anyway.
    pub fn done(&self) {
        let _ = ask_once(
            &self.path,
            &Request::Done {
                check: self.check.clone(),
                client: self.client.clone(),
            },
            &self.patience,
        );
    }
}

/// A UI entry of the check script.
fn ui_entry(name: &str, wall: f64, room: Option<usize>, rerun: bool) -> Entry {
    Entry {
        name: name.to_owned(),
        memory: UI_MEMORY,
        cores: UI_CORES,
        wall,
        rank: wall,
        ui: true,
        ui_room: room,
        alone: rerun,
        rerun,
        ..Entry::default()
    }
}

/// A UI entry marked alone (its test's header line `# check-all alone:`,
/// W-141): with a room of 0 a node is held for it (`Entry::lonely`), and as a
/// timing-sensitive entry that runs alone on its host it starts on a calm
/// node that runs nothing, and nothing joins it there.
fn keep_alone(entry: &mut Entry) {
    entry.sensitive = true;
    entry.alone = true;
    entry.ui_room = Some(0);
}

/// The cores a check script's UI entry books (mitcad#4803): the p90 of its
/// runs' CPU time over wall time in the profiles (`ui-NAME`, which
/// `--record-ui` keeps from the script's UI runs), `UI_CORES` while none of
/// its runs has a CPU time (a run recorded before the script measured it
/// says 0), and a run's wait for a processor is taken out of its wall time
/// (`profile::own_runs`), as for every test. So a UI entry that keeps several cores busy books them on its
/// host (`schedule::books_cpu`) instead of one.
pub fn ui_cores(profiles: &crate::profile::Profiles, name: &str) -> f64 {
    let Some(test) = profiles.tests.get(&format!("ui-{name}")) else {
        return UI_CORES;
    };
    let measured = |r: &&crate::profile::Run| r.result.measured() && r.cpu > 0.0 && r.wall > 0.0;
    let runs: Vec<&crate::profile::Run> = test.runs.iter().filter(measured).collect();
    let busy: Vec<f64> = crate::profile::own_runs(&runs)
        .iter()
        .map(|r| r.cpu / r.wall.max(0.01))
        .collect();
    crate::profile::p90(&busy).map_or(UI_CORES, |cores| cores.max(0.05))
}

/// The check script's UI entries (`--queue-ui FILE`), a line each,
/// tab-separated: `ready NAME SECONDS ROOM HERE RERUN ALONE` (its last time,
/// its room or empty, 1 when it runs only on this machine, 1 for a rerun, 1
/// when marked alone, `keep_alone`) and `running NAME HOST ROOM RERUN ALONE`
/// (the host as the script names it). A script from before ALONE leaves it out.
/// Empty lines and `#` comments are left out. (ready, running).
pub fn parse_ui(text: &str) -> Result<(Vec<Entry>, Vec<Entry>), String> {
    let mut ready = Vec::new();
    let mut running = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let field = |i: usize| fields.get(i).copied().unwrap_or("").trim();
        let room = |i: usize| field(i).parse::<usize>().ok();
        let flag = |i: usize| field(i) == "1";
        let name = field(1);
        if name.is_empty() {
            return Err(format!("line {}: no name: {line}", n + 1));
        }
        match field(0) {
            "ready" => {
                let last = field(2)
                    .parse::<f64>()
                    .ok()
                    .filter(|w| w.is_finite() && *w > 0.0);
                let wall = last.unwrap_or(UI_UNKNOWN_WALL);
                let mut entry = ui_entry(name, wall, room(3), flag(5));
                entry.known = last.is_some();
                entry.here = flag(4);
                if flag(6) {
                    keep_alone(&mut entry);
                }
                ready.push(entry);
            }
            "running" => {
                let mut entry = ui_entry(name, 0.0, room(3), flag(4));
                let host = field(2);
                entry.host = Some(if host.is_empty() { LOCAL } else { host }.to_owned());
                if flag(5) {
                    keep_alone(&mut entry);
                }
                running.push(entry);
            }
            other => return Err(format!("line {}: {other} is not ready or running", n + 1)),
        }
    }
    Ok((ready, running))
}

/// The UI step's rules: on this machine a free budget (85 % of the memory,
/// the reserve of `--memory-reserve` or its default) and the cores; on
/// every host the UI entries at once of `--ui-max`, else `MITCAD_UI_JOBS`.
fn ui_rules(o: &Options) -> Rules {
    let physical = crate::sys::physical_memory().unwrap_or(16 << 30);
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let jobs = std::env::var("MITCAD_UI_JOBS").ok();
    let bound = concurrency::bound(o.ui_max, jobs.as_deref());
    Rules {
        budget: options::Budget::Free.bytes(physical),
        free_reserve: Some(
            o.memory_reserve
                .unwrap_or_else(|| options::default_reserve(physical)),
        ),
        available: crate::sys::available_memory(),
        load: 0.0,
        cores: cores as f64,
        cpu_gate: o.cpu_gate,
        sensitive_load: o.sensitive_load,
        sensitive_max: o.sensitive_max,
        ui_max: concurrency::scheduled_cap(concurrency::machine_cap(bound)),
        lane_share: o.lane_share,
        max_parallel: cores,
        memory_floor: o.memory_floor,
        node_reserve: o.node_reserve,
        local_first: cluster::local_first(o.local_first),
        full_cores: crate::processor::whole_cores_here(cores),
        measured: None,
    }
}

/// `--queue-ui FILE`: asks the queue for the check script's UI entries
/// (`parse_ui`) and prints those to start now, `NAME<TAB>HOST` a line each
/// (`local`, or the node as `--queue-host` named it), and for each running
/// one with other UI entries on its host (over every check)
/// `beside<TAB>NAME<TAB>N` (`Reply::beside`); with `--queue-done`
/// tells it the UI step has ended. Exit 0, `NOT_ANSWERING` when the queue
/// does not answer (the script then runs its UI tests by its own order), 2
/// for a file that does not read.
pub fn ui_command(o: &Options) -> u8 {
    let path = socket_path(o.queue_socket.as_deref());
    let (check, since) = identity(o, "ui");
    let request = if o.queue_done {
        Request::Done {
            check,
            client: "ui".to_owned(),
        }
    } else {
        let Some(file) = &o.queue_ui else {
            eprintln!("mitcad-testrun: --queue-ui needs a file");
            return 2;
        };
        let parsed = fs::read_to_string(file)
            .map_err(|e| format!("cannot read {}: {e}", file.display()))
            .and_then(|text| parse_ui(&text));
        let (mut ready, mut running) = match parsed {
            Ok(entries) => entries,
            Err(e) => {
                eprintln!("mitcad-testrun: {e}");
                return 2;
            }
        };
        // Each entry books its measured cores (mitcad#4803); profiles that
        // do not read leave the default.
        let profiles = o
            .profiles
            .clone()
            .or_else(crate::profile::default_path)
            .and_then(|path| crate::profile::load(&path).ok())
            .unwrap_or_default();
        for entry in ready.iter_mut().chain(running.iter_mut()) {
            entry.cores = ui_cores(&profiles, &entry.name);
        }
        Request::from(Ask {
            format: FORMAT,
            check,
            since,
            client: "ui".to_owned(),
            pid: o.queue_pid.unwrap_or_else(std::process::id),
            hosts: o.queue_hosts.clone(),
            rules: ui_rules(o),
            ready,
            running,
        })
    };
    match exchange(&path, &request) {
        Ok(reply) => {
            for grant in reply.start {
                println!("{}\t{}", grant.name, grant.host);
            }
            for (name, beside) in reply.beside.iter().filter(|(_, n)| **n > 0) {
                println!("beside\t{name}\t{beside}");
            }
            0
        }
        Err(e) => {
            eprintln!("mitcad-testrun: the test queue at {}: {e}", path.display());
            NOT_ANSWERING
        }
    }
}

/// The nodes' agents the service asks (the cluster's list read again every
/// `NODES_EVERY`, without the nodes the cluster's watch keeps out,
/// `cluster::KEPT_OUT`, read as often; none while its switch is off).
#[cfg(unix)]
struct Agents {
    dir: Option<PathBuf>,
    nodes: Vec<(cluster::Listed, cluster::Agent)>,
    refreshed: Option<Instant>,
}

#[cfg(unix)]
impl Agents {
    fn refresh(&mut self, now: Instant) {
        if self
            .refreshed
            .is_some_and(|at| now.saturating_duration_since(at) < NODES_EVERY)
        {
            return;
        }
        self.refreshed = Some(now);
        let listed = self
            .dir
            .as_deref()
            .and_then(cluster::switched_on)
            .unwrap_or_default();
        self.nodes
            .retain(|(node, _)| listed.iter().any(|n| n.ip == node.ip));
        // Each node's processor read once over ssh (mitcad#4938: the service
        // runs no probe), counted with the cluster folder's shares, read
        // again with the list.
        let shares = self
            .dir
            .as_deref()
            .map(crate::processor::read_shares)
            .unwrap_or_default();
        for node in listed {
            if !self.nodes.iter().any(|(n, _)| n.ip == node.ip) {
                let agent = cluster::Agent::start(node.ip.clone());
                agent.read_processor(node.ip.clone());
                self.nodes.push((node, agent));
            }
        }
        for (_, agent) in &self.nodes {
            agent.set_shares(shares);
        }
    }

    fn views(&self, now: Instant) -> Vec<NodeView> {
        self.nodes
            .iter()
            .map(|(node, agent)| {
                // While its processor is being read (at most
                // `cluster::PROCESSOR_WAIT`) a node tells no reading, so
                // that it takes nothing booked by its threads meanwhile.
                let told = agent.reading().filter(|_| !agent.processor_pending(now));
                let (reading, age) = match told {
                    Some((at, reading)) => {
                        let age = now.saturating_duration_since(at);
                        ((age < cluster::SILENT).then_some(reading), age)
                    }
                    None => (None, Duration::ZERO),
                };
                NodeView {
                    name: node.host.clone(),
                    ip: node.ip.clone(),
                    reading,
                    age,
                    idle_available: None,
                }
            })
            .collect()
    }
}

/// Whether a client's process still runs (0: not told, taken as running).
#[cfg(unix)]
fn alive(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return true;
    };
    if pid == 0 {
        return true;
    }
    // SAFETY: signal 0 only asks whether the process exists.
    let status = unsafe { libc::kill(pid, 0) };
    status == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// Writes the state file through a file beside it, so that a reader never
/// sees half of it.
#[cfg(unix)]
fn write_state(path: &Path, state: &Value) {
    let mut partial = path.as_os_str().to_owned();
    partial.push(".partial");
    let partial = PathBuf::from(partial);
    if fs::write(&partial, format!("{state}\n")).is_ok() {
        let _ = fs::rename(&partial, path);
    }
}

/// Answers one connection: a request line, an answer line.
#[cfg(unix)]
fn answer(stream: &std::os::unix::net::UnixStream, service: &mut Service, nodes: &[NodeView]) {
    let _ = stream.set_read_timeout(Some(ASK_TIMEOUT));
    let _ = stream.set_write_timeout(Some(ASK_TIMEOUT));
    let mut line = String::new();
    if BufReader::new(stream).read_line(&mut line).is_err() {
        return;
    }
    let reply = match serde_json::from_str::<Request>(line.trim()) {
        Ok(request) => service.handle(request, nodes, Instant::now(), &alive),
        Err(e) => Reply {
            format: FORMAT,
            error: Some(format!("not a request: {e}")),
            ..Reply::default()
        },
    };
    let text = serde_json::to_string(&reply).unwrap_or_default();
    let mut writer = stream;
    let _ = writeln!(writer, "{text}");
}

/// `--serve`: the queue's service, until it is stopped. One request at a
/// time, so that every decision sees the one before it. Exit 1 when a
/// queue already answers at the socket, 2 when the socket cannot be made.
#[cfg(unix)]
pub fn serve(o: &Options) -> u8 {
    use std::os::unix::net::UnixListener;
    let path = socket_path(o.queue_socket.as_deref());
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    if path.exists() {
        let at_once = Patience {
            connect: Duration::ZERO,
            ..PATIENCE
        };
        if ask_once(&path, &Request::Ping, &at_once).is_ok() {
            eprintln!(
                "mitcad-testrun: a test queue already answers at {}",
                path.display()
            );
            return 1;
        }
        // The socket of a queue that has ended.
        let _ = fs::remove_file(&path);
    }
    let listener = match UnixListener::bind(&path) {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("mitcad-testrun: cannot listen at {}: {e}", path.display());
            return 2;
        }
    };
    if let Err(e) = listener.set_nonblocking(true) {
        eprintln!("mitcad-testrun: {e}");
        return 2;
    }
    let cluster_dir = cluster::folder(o.cluster.as_deref()).filter(|_| !o.no_cluster);
    let state = state_path(o, cluster_dir.as_deref(), &path);
    let mut agents = Agents {
        dir: cluster_dir,
        nodes: Vec::new(),
        refreshed: None,
    };
    // Its program (mitcad#4054): replaced by `--queue-install`, the service
    // ends once no check asks it, and its user service (Restart=always)
    // starts the new one.
    let program = std::env::current_exe().ok();
    let started_as = program.as_deref().and_then(Stamp::of);
    let mut replaced = false;
    let mut service = Service {
        program: program
            .as_deref()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        warm_until: Some(Instant::now() + WARM_UP),
        ..Service::default()
    };
    println!(
        "testrun: the test queue (rules {}) answers at {}; its state in {}",
        rules_id(),
        path.display(),
        state.display()
    );
    let mut written: Option<Instant> = None;
    // The load of this machine, the machine of the runs (mitcad#7341).
    let mut sampler = crate::sys::CpuSampler::start();
    let mut sampled = Instant::now();
    loop {
        let now = Instant::now();
        if now.saturating_duration_since(sampled).as_secs_f64() >= LOAD_EVERY {
            sampled = now;
            service.load = sampler.sample();
        }
        agents.refresh(now);
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = stream.set_nonblocking(false);
                answer(&stream, &mut service, &agents.views(now));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => {
                eprintln!("testrun: the queue's socket: {e}");
                std::thread::sleep(Duration::from_millis(200));
            }
        }
        if written.is_none_or(|at| now.saturating_duration_since(at) >= STATE_EVERY) {
            service.drop_gone(now, &alive);
            write_state(&state, &service.state(&agents.views(now), now));
            written = Some(now);
            if !replaced
                && let (Some(program), Some(start)) = (&program, &started_as)
                && start.replaced_by(Stamp::of(program).as_ref())
            {
                replaced = true;
                println!(
                    "testrun: the test queue's program {} was replaced; the queue ends once no check asks it",
                    program.display()
                );
            }
            if replaced && service.idle() {
                println!("testrun: no check asks the test queue: it ends for its new program");
                return 0;
            }
        }
    }
}

/// What tells that a program file was replaced: its size, its time and
/// its file (inode).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub len: u64,
    pub modified: Option<SystemTime>,
    pub file: u64,
}

impl Stamp {
    pub fn of(path: &Path) -> Option<Stamp> {
        let meta = fs::metadata(path).ok()?;
        #[cfg(unix)]
        let file = std::os::unix::fs::MetadataExt::ino(&meta);
        #[cfg(not(unix))]
        let file = 0;
        Some(Stamp {
            len: meta.len(),
            modified: meta.modified().ok(),
            file,
        })
    }

    /// Whether the file now (`now`, None while there is none: being put in
    /// place) is another one than at the start.
    pub fn replaced_by(&self, now: Option<&Stamp>) -> bool {
        now.is_some_and(|now| now != self)
    }
}

#[cfg(not(unix))]
pub fn serve(_o: &Options) -> u8 {
    eprintln!("mitcad-testrun: the test queue is not available on this platform");
    2
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

    pub(super) fn entry(name: &str, memory_gib: u64, wall: f64) -> Entry {
        Entry {
            name: name.to_owned(),
            memory: memory_gib * GIB,
            cores: 1.0,
            wall,
            rank: wall,
            ..Entry::default()
        }
    }

    fn rules() -> Rules {
        Rules {
            budget: 48 * GIB,
            free_reserve: None,
            available: Some(40 * GIB),
            cores: 16.0,
            max_parallel: 16,
            ..Rules::default()
        }
    }

    pub(super) fn ask(check: &str, since: u64, client: &str, ready: Vec<Entry>) -> Ask {
        Ask {
            format: FORMAT,
            check: check.to_owned(),
            since,
            client: client.to_owned(),
            pid: 0,
            hosts: vec!["node-a".to_owned(), "node-b".to_owned()],
            rules: rules(),
            ready,
            running: Vec::new(),
        }
    }

    /// A node of 16 GiB with `available` GiB and `threads` threads, idle.
    pub(super) fn node(name: &str, available: u64, threads: usize) -> NodeView {
        NodeView {
            name: name.to_owned(),
            ip: format!("10.0.0.{}", name.len()),
            reading: Some(Reading {
                total: 16 * GIB,
                available: available * GIB,
                threads,
                load: 0.0,
                cores: threads as f64,
                full_cores: threads as f64,
                whole_core_from: 0.0,
                overcommit: crate::processor::Overcommit::default(),
                reserved: 0,
            }),
            age: Duration::ZERO,
            idle_available: None,
        }
    }

    fn names(placed: &[Placed], client: usize) -> Vec<(String, String)> {
        placed
            .iter()
            .filter(|p| p.client == client)
            .map(|p| (p.name.clone(), p.host.clone()))
            .collect()
    }

    #[test]
    fn the_older_check_goes_first_and_a_newer_one_fills_what_is_left() {
        // One node with room for two entries of 5 GiB, none here (this
        // machine's budget is full).
        let nodes = vec![node("node-a", 14, 20)];
        let mut older = ask("bundle-1", 100, "ctest", vec![entry("old.a", 5, 60.0)]);
        let mut newer = ask(
            "bundle-2",
            200,
            "ctest",
            vec![entry("new.a", 5, 600.0), entry("new.b", 5, 500.0)],
        );
        for a in [&mut older, &mut newer] {
            a.rules.budget = 0;
            a.rules.available = Some(0);
            a.running.push(Entry {
                host: Some(LOCAL.to_owned()),
                ..entry("busy", 1, 1.0)
            });
        }
        // The newer check listed first changes nothing: the older one's
        // entry is placed first although the newer ones rank higher.
        let placed = decide(&[newer.clone(), older.clone()], &nodes);
        assert_eq!(
            names(&placed, 1),
            vec![("old.a".to_owned(), "node-a".to_owned())]
        );
        assert_eq!(
            names(&placed, 0),
            vec![("new.a".to_owned(), "node-a".to_owned())],
            "the newer check fills what is left: one more of 5 GiB"
        );
    }

    #[test]
    fn the_service_holds_a_place_for_the_older_check_until_it_asks() {
        let mut nodes = vec![node("node-a", 3, 20)];
        let mut service = Service::default();
        let now = Instant::now();
        let alive = |_: u32| true;
        let busy_here = |name: &str| Entry {
            host: Some(LOCAL.to_owned()),
            ..entry(name, 1, 1.0)
        };
        // This machine takes nothing (its budget is used up).
        let mut older = ask("bundle-1", 100, "ctest", vec![entry("old.a", 6, 10.0)]);
        older.rules.budget = 0;
        older.rules.available = Some(0);
        older.running.push(busy_here("busy.1"));
        let mut newer = older.clone();
        newer.check = "bundle-2".to_owned();
        newer.since = 200;
        newer.ready = vec![entry("new.a", 6, 900.0)];
        newer.running = vec![
            busy_here("busy.2"),
            Entry {
                host: Some("node-a".to_owned()),
                ..entry("new.run", 6, 100.0)
            },
        ];
        // The node is full: neither starts.
        let reply = service.handle(Request::from(newer.clone()), &nodes, now, &alive);
        assert!(reply.start.is_empty(), "{:?}", reply.start);
        let reply = service.handle(Request::from(older.clone()), &nodes, now, &alive);
        assert!(reply.start.is_empty(), "{:?}", reply.start);
        // new.run ends and the newer check asks first: the node's room is
        // held for the older check's entry, which it gets when it asks.
        nodes[0].reading = nodes[0].reading.map(|r| Reading {
            available: 9 * GIB,
            ..r
        });
        newer.running.truncate(1);
        let reply = service.handle(Request::from(newer.clone()), &nodes, now, &alive);
        assert!(reply.start.is_empty(), "{:?}", reply.start);
        let reply = service.handle(Request::from(older), &nodes, now, &alive);
        assert_eq!(
            reply.start,
            vec![Grant {
                name: "old.a".to_owned(),
                host: "node-a".to_owned()
            }]
        );
        // Once the older check is done, the newer one gets the node.
        service.handle(
            Request::Done {
                check: "bundle-1".to_owned(),
                client: "ctest".to_owned(),
            },
            &nodes,
            now,
            &alive,
        );
        let reply = service.handle(Request::from(newer), &nodes, now, &alive);
        assert_eq!(reply.start.len(), 1);
    }

    #[test]
    fn a_client_whose_process_ended_holds_no_host() {
        let nodes = vec![node("node-a", 9, 20)];
        let mut service = Service::default();
        let now = Instant::now();
        let mut gone = ask("bundle-1", 100, "ui", vec![entry("ui-a", 6, 10.0)]);
        gone.pid = 4242;
        gone.rules.budget = 0;
        gone.rules.available = Some(0);
        gone.running.push(Entry {
            host: Some(LOCAL.to_owned()),
            ..entry("busy", 1, 1.0)
        });
        let reply = service.handle(Request::from(gone.clone()), &nodes, now, &|_| true);
        assert_eq!(reply.start.len(), 1);
        let mut other = gone.clone();
        other.check = "bundle-2".to_owned();
        other.since = 200;
        other.pid = 7;
        other.ready = vec![entry("x", 6, 10.0)];
        let reply = service.handle(Request::from(other.clone()), &nodes, now, &|_| true);
        assert!(reply.start.is_empty(), "the node holds ui-a");
        let reply = service.handle(Request::from(other), &nodes, now, &|pid| pid != 4242);
        assert_eq!(reply.start.len(), 1, "the ended client's entry went");
        assert!(service.line().contains("1 checks"), "{}", service.line());
    }

    #[test]
    fn ui_entries_and_timing_sensitive_tests_never_share_a_node() {
        let nodes = vec![node("node-a", 14, 20)];
        let mut ui = ask("bundle-1", 100, "ui", Vec::new());
        ui.running.push(Entry {
            ui: true,
            host: Some("node-a".to_owned()),
            ..entry("ui-a", 1, 100.0)
        });
        let mut tests = ask(
            "bundle-1",
            100,
            "ctest",
            vec![
                Entry {
                    sensitive: true,
                    ..entry("geometry.port.7", 1, 50.0)
                },
                entry("plain", 1, 10.0),
            ],
        );
        tests.rules.budget = 0;
        tests.rules.available = Some(0);
        tests.running.push(Entry {
            host: Some(LOCAL.to_owned()),
            ..entry("busy", 1, 1.0)
        });
        let placed = decide(&[ui.clone(), tests.clone()], &nodes);
        assert_eq!(
            names(&placed, 1),
            vec![("plain".to_owned(), "node-a".to_owned())],
            "the timing-sensitive test waits while UI entries run there"
        );
        // And the other way round: a UI entry waits beside a timing-sensitive
        // test.
        ui.running.clear();
        ui.ready = vec![Entry {
            ui: true,
            ..entry("ui-b", 1, 100.0)
        }];
        ui.rules.budget = 0;
        ui.rules.available = Some(0);
        ui.running.push(Entry {
            host: Some(LOCAL.to_owned()),
            ..entry("busy-ui", 1, 1.0)
        });
        tests.ready.clear();
        tests.running.push(Entry {
            sensitive: true,
            host: Some("node-a".to_owned()),
            ..entry("geometry.port.7", 1, 50.0)
        });
        let placed = decide(&[ui, tests], &nodes);
        assert!(names(&placed, 0).is_empty(), "{placed:?}");
    }

    /// The machine of the runs takes nothing for the client (its budget
    /// is used up).
    pub(super) fn nothing_here(a: &mut Ask) {
        a.rules.budget = 0;
        a.rules.available = Some(0);
        a.running.push(Entry {
            host: Some(LOCAL.to_owned()),
            ..entry("busy", 1, 1.0)
        });
    }

    /// Another check running `count` UI entries on node-a.
    fn ui_on_node_a(count: usize) -> Ask {
        let mut other = ask("bundle-0", 50, "ui", Vec::new());
        for i in 0..count {
            other.running.push(Entry {
                ui: true,
                host: Some("node-a".to_owned()),
                ..entry(&format!("ui-run.{i}"), 1, 100.0)
            });
        }
        other
    }

    #[test]
    fn a_ui_rerun_runs_only_here_and_a_room_limited_entry_may_go_to_a_node() {
        let nodes = vec![node("node-a", 14, 20)];
        let ready = vec![
            Entry {
                ui: true,
                here: true,
                rerun: true,
                ..entry("ui-orbit", 1, 300.0)
            },
            Entry {
                ui: true,
                ui_room: Some(2),
                ..entry("ui-pick", 1, 100.0)
            },
        ];
        let mut ui = ask("bundle-1", 100, "ui", ready);
        ui.rules.ui_max = 12;
        let placed = decide(&[ui], &nodes);
        let mut got = names(&placed, 0);
        got.sort();
        assert_eq!(
            got,
            vec![
                ("ui-orbit".to_owned(), LOCAL.to_owned()),
                ("ui-pick".to_owned(), "node-a".to_owned())
            ]
        );
    }

    #[test]
    fn a_room_limited_ui_entry_goes_to_a_node_within_its_room() {
        let nodes = vec![node("node-a", 14, 20)];
        let mut ui = ask(
            "bundle-1",
            100,
            "ui",
            vec![Entry {
                ui: true,
                ui_room: Some(4),
                ..entry("ui-orbit", 1, 300.0)
            }],
        );
        ui.rules.ui_max = 12;
        nothing_here(&mut ui);
        // Three UI entries there (of another check): four with it.
        let placed = decide(&[ui_on_node_a(3), ui.clone()], &nodes);
        assert_eq!(
            names(&placed, 1),
            vec![("ui-orbit".to_owned(), "node-a".to_owned())]
        );
        // Four there: five with it, more than its room of four.
        let placed = decide(&[ui_on_node_a(4), ui.clone()], &nodes);
        assert!(names(&placed, 1).is_empty(), "{placed:?}");
        // An entry without a room still goes there (the cap is 12).
        ui.ready[0].ui_room = None;
        let placed = decide(&[ui_on_node_a(4), ui.clone()], &nodes);
        assert_eq!(names(&placed, 1).len(), 1, "{placed:?}");
        // A room of 0 goes to a node only while no UI entry runs there
        // (mitcad#2965).
        ui.ready[0].ui_room = Some(0);
        let placed = decide(&[ui_on_node_a(1), ui.clone()], &nodes);
        assert!(names(&placed, 1).is_empty(), "{placed:?}");
        let placed = decide(std::slice::from_ref(&ui), &nodes);
        assert_eq!(
            names(&placed, 0),
            vec![("ui-orbit".to_owned(), "node-a".to_owned())]
        );
        // Beside a timing-sensitive test it is refused.
        ui.ready[0].ui_room = Some(4);
        let mut tests = ask("bundle-0", 50, "tests", Vec::new());
        tests.running.push(Entry {
            sensitive: true,
            host: Some("node-a".to_owned()),
            ..entry("cli.perf_x", 1, 50.0)
        });
        let placed = decide(&[tests, ui], &nodes);
        assert!(names(&placed, 1).is_empty(), "{placed:?}");
    }

    #[test]
    fn a_ui_entry_waits_for_a_node_while_this_machines_cores_are_busy() {
        // mitcad#7341: UI entries started on the machine of the runs while
        // builds kept its 32 threads (16 cores) busy, and took twice their
        // time on a node. node-a runs its 12 UI entries at once.
        let nodes = vec![node("node-a", 14, 20)];
        let full = ui_on_node_a(12);
        let mut ui = ask(
            "bundle-1",
            100,
            "ui",
            vec![Entry {
                ui: true,
                cores: 2.0,
                ..entry("ui-pick", 1, 74.0)
            }],
        );
        ui.rules.ui_max = 12;
        ui.rules.cores = 32.0;
        ui.rules.full_cores = 16.0;
        ui.rules.max_parallel = 32;
        let here = vec![("ui-pick".to_owned(), LOCAL.to_owned())];
        let placed =
            |ui: &Ask, nodes: &[NodeView]| names(&decide(&[full.clone(), ui.clone()], nodes), 1);
        ui.rules.measured = Some(0.9);
        assert!(placed(&ui, &nodes).is_empty());
        // Without a node, or for an entry only this machine runs, it starts
        // here however busy that is.
        assert_eq!(placed(&ui, &[]), here);
        ui.ready[0].here = true;
        assert_eq!(placed(&ui, &nodes), here);
        ui.ready[0].here = false;
        // 9.6 busy threads and its 2 leave cores free; with 6 more of an
        // entry placed a second ago, which the load does not show, not.
        ui.rules.measured = Some(0.3);
        assert_eq!(placed(&ui, &nodes), here);
        ui.running.push(Entry {
            cores: 6.0,
            host: Some(LOCAL.to_owned()),
            ago: Some(1.0),
            ..entry("just-started", 1, 60.0)
        });
        assert!(placed(&ui, &nodes).is_empty());
        ui.running.clear();
        // The service decides by the load it measures, not by the client's.
        let mut service = Service {
            load: Some(0.9),
            ..Service::default()
        };
        let now = Instant::now();
        service.handle(Request::from(full.clone()), &nodes, now, &|_| true);
        let reply = service.handle(Request::from(ui.clone()), &nodes, now, &|_| true);
        assert!(reply.start.is_empty(), "{:?}", reply.start);
        service.load = Some(0.3);
        let reply = service.handle(Request::from(ui), &nodes, now, &|_| true);
        assert_eq!(reply.start.len(), 1, "{:?}", reply.start);
    }

    #[test]
    fn a_test_of_a_few_seconds_waits_for_a_node_while_this_machine_is_busy() {
        // mitcad#7469: with the UI entries and the tests of 10 s or more on
        // the nodes, tests of 8 s took 20 s on the machine of the runs beside
        // the next bundle's build. node-a's processor is full. The entry is
        // of 4 s: from `cluster::WAIT_WALL` on (5 s since mitcad#7417) it
        // would wait for the node with cores free here too.
        let mut nodes = vec![node("node-a", 14, 20)];
        nodes[0].reading = nodes[0].reading.map(|r| Reading { load: 0.95, ..r });
        let known = |name: &str, wall: f64| Entry {
            known: true,
            ..entry(name, 1, wall)
        };
        let mut check = ask(
            "bundle-1",
            100,
            "ctest",
            vec![known("cli.flex_cable_onto_wire", 4.0), known("quick", 1.0)],
        );
        check.running.push(Entry {
            host: Some("node-a".to_owned()),
            ..entry("run", 1, 60.0)
        });
        check.rules.cores = 32.0;
        check.rules.full_cores = 16.0;
        check.rules.max_parallel = 32;
        let started = |ask: &Ask, nodes: &[NodeView]| {
            let mut on = names(&decide(std::slice::from_ref(ask), nodes), 0);
            on.sort();
            on
        };
        let on = |name: &str, host: &str| (name.to_owned(), host.to_owned());
        let both = vec![on("cli.flex_cable_onto_wire", LOCAL), on("quick", LOCAL)];
        check.rules.measured = Some(0.95);
        assert_eq!(started(&check, &nodes), vec![on("quick", LOCAL)]);
        // Without a node, or with cores free here, it starts here.
        assert_eq!(started(&check, &[]), both);
        check.rules.measured = Some(0.3);
        assert_eq!(started(&check, &nodes), both);
        // Once the node has room it goes there.
        check.rules.measured = Some(0.95);
        nodes[0].reading = nodes[0].reading.map(|r| Reading { load: 0.2, ..r });
        assert!(started(&check, &nodes).contains(&on("cli.flex_cable_onto_wire", "node-a")));
    }

    #[test]
    fn a_timing_sensitive_entry_waits_while_other_jobs_keep_this_machine_busy() {
        // mitcad#7469: `cli.f3d_reported_symmetric_extent` (42 to 46 s on a
        // node) started here at a load of 0.997 and took 221 s: two nodes
        // held such an entry, and nothing of the queue ran here.
        let hosts = ["node-a", "node-b", "node-c"].map(str::to_owned);
        let nodes: Vec<NodeView> = hosts.iter().map(|n| node(n, 14, 20)).collect();
        let sensitive = |name: &str| Entry {
            sensitive: true,
            ..entry(name, 1, 45.0)
        };
        let mut check = ask("bundle-1", 100, "ctest", vec![sensitive("extent")]);
        check.hosts = hosts.to_vec();
        for host in &hosts[..2] {
            check.running.push(Entry {
                host: Some(host.clone()),
                ..sensitive(&format!("on-{host}"))
            });
        }
        let started = |ask: &Ask| names(&decide(std::slice::from_ref(ask), &nodes), 0);
        check.rules.measured = Some(0.95);
        assert!(started(&check).is_empty());
        // Calm here it starts here; and busy or not, one that only this
        // machine runs does.
        let here = vec![("extent".to_owned(), LOCAL.to_owned())];
        check.rules.measured = Some(0.3);
        assert_eq!(started(&check), here);
        check.rules.measured = Some(0.95);
        check.ready[0].fixture = true;
        assert_eq!(started(&check), here);
        // A node is free again: it goes there.
        check.ready[0].fixture = false;
        check.running.pop();
        assert_eq!(started(&check)[0].0, "extent");
        assert_ne!(started(&check)[0].1, LOCAL);
    }

    #[test]
    fn a_test_below_the_wait_bound_waits_only_while_this_machine_is_busy() {
        // mitcad#7512: `geometry.fillet_wave_crests` (9 s on a node) started
        // on the machine of the runs at a load of 0.96 to 0.99 and took 19 to
        // 28 s. node-a runs as many tests as it has threads. A test of
        // `cluster::WAIT_WALL` or more waits on a calm machine too
        // (mitcad#7417); below it, from `BUSY_WALL` on, only the load holds
        // it back.
        let short = Entry {
            known: true,
            ..entry("geometry.short", 1, 4.5)
        };
        let mut check = ask("bundle-1", 100, "ctest", vec![short]);
        check.running = (0..20)
            .map(|i| Entry {
                host: Some("node-a".to_owned()),
                ..entry(&format!("run.{i}"), 0, 60.0)
            })
            .collect();
        let here = vec![("geometry.short".to_owned(), LOCAL.to_owned())];
        let placed = |load: f64, nodes: &[NodeView]| {
            let mut check = check.clone();
            check.rules.measured = Some(load);
            names(&decide(&[check], nodes), 0)
        };
        let full = [node("node-a", 14, 20)];
        assert!(placed(0.96, &full).is_empty());
        // Calm, it starts here; so it does on the busy machine when no node
        // will take it: other work holds node-a's memory, or there is none.
        assert_eq!(placed(0.3, &full), here);
        assert_eq!(placed(0.96, &[node("node-a", 1, 20)]), here);
        assert_eq!(placed(0.96, &[]), here);
    }

    /// A UI entry whose room is 0 (mitcad#2965), ranked below `pick`.
    fn walk() -> Entry {
        Entry {
            ui: true,
            ui_room: Some(0),
            ..entry("ui-command-walk", 1, 50.0)
        }
    }

    #[test]
    fn a_ui_entry_with_room_0_goes_first_to_a_node_without_ui_entries() {
        let nodes = vec![node("node-a", 14, 20), node("node-b", 14, 20)];
        // Another check runs a UI entry on node-a and a plain test on
        // node-b.
        let mut other = ui_on_node_a(1);
        other.running.push(Entry {
            host: Some("node-b".to_owned()),
            ..entry("plain", 1, 10.0)
        });
        // This machine has room for both entries, and the other one ranks
        // higher: the walk still goes first, to the node without a UI
        // entry, and not here.
        let pick = Entry {
            ui: true,
            ..entry("ui-pick", 1, 300.0)
        };
        let mut ui = ask("bundle-1", 100, "ui", vec![pick, walk()]);
        ui.rules.ui_max = 12;
        let placed = decide(&[other, ui], &nodes);
        assert_eq!(
            names(&placed, 1),
            vec![
                ("ui-command-walk".to_owned(), "node-b".to_owned()),
                ("ui-pick".to_owned(), "node-a".to_owned())
            ]
        );
    }

    #[test]
    fn a_ui_entry_with_room_0_waits_while_every_node_has_ui_entries() {
        let nodes = vec![node("node-a", 14, 20)];
        // This machine has room, yet the walk waits for the node.
        let mut ui = ask("bundle-1", 100, "ui", vec![walk()]);
        ui.rules.ui_max = 12;
        // A newer check's plain test and UI entry find the node held for
        // the walk: it takes nothing more until the walk has started.
        let mut newer = ask(
            "bundle-2",
            200,
            "ctest",
            vec![
                entry("plain", 1, 10.0),
                Entry {
                    ui: true,
                    ..entry("ui-other", 1, 100.0)
                },
            ],
        );
        nothing_here(&mut newer);
        let placed = decide(&[ui_on_node_a(1), ui.clone(), newer.clone()], &nodes);
        assert!(placed.is_empty(), "{placed:?}");
        // Its UI entry has ended (a plain test runs there): the walk starts
        // there, and the newer check's entries wait for this decision.
        let mut plain_there = ask("bundle-0", 50, "ctest", Vec::new());
        plain_there.running.push(Entry {
            host: Some("node-a".to_owned()),
            ..entry("plain.0", 1, 10.0)
        });
        let placed = decide(&[plain_there, ui.clone(), newer], &nodes);
        assert_eq!(
            names(&placed, 1),
            vec![("ui-command-walk".to_owned(), "node-a".to_owned())]
        );
        assert!(names(&placed, 2).is_empty(), "{placed:?}");
        // A client without a node to use starts it here, where no other UI
        // entry runs ...
        ui.hosts.clear();
        let placed = decide(std::slice::from_ref(&ui), &nodes);
        assert_eq!(
            names(&placed, 0),
            vec![("ui-command-walk".to_owned(), LOCAL.to_owned())]
        );
        // ... and not beside one.
        ui.running.push(Entry {
            ui: true,
            host: Some(LOCAL.to_owned()),
            ..entry("ui-run", 1, 100.0)
        });
        let placed = decide(std::slice::from_ref(&ui), &nodes);
        assert!(placed.is_empty(), "{placed:?}");
    }

    #[test]
    fn a_ui_entry_with_room_0_never_has_another_ui_entry_beside_it() {
        let nodes = vec![node("node-a", 14, 20)];
        let mut ui = ask("bundle-1", 100, "ui", Vec::new());
        ui.running.push(Entry {
            host: Some("node-a".to_owned()),
            ..walk()
        });
        // Another check's UI entry, timing-sensitive test and plain test:
        // only the plain test joins it.
        let mut tests = ask(
            "bundle-2",
            200,
            "ctest",
            vec![
                Entry {
                    ui: true,
                    ..entry("ui-pick", 1, 300.0)
                },
                Entry {
                    sensitive: true,
                    ..entry("cli.perf_x", 1, 50.0)
                },
                entry("plain", 1, 10.0),
            ],
        );
        tests.rules.ui_max = 12;
        nothing_here(&mut tests);
        let placed = decide(&[ui.clone(), tests.clone()], &nodes);
        assert_eq!(
            names(&placed, 1),
            vec![("plain".to_owned(), "node-a".to_owned())]
        );
        // Its own check's UI entries neither.
        ui.ready.push(Entry {
            ui: true,
            ..entry("ui-sketch", 1, 100.0)
        });
        nothing_here(&mut ui);
        let placed = decide(std::slice::from_ref(&ui), &nodes);
        assert!(placed.is_empty(), "{placed:?}");
    }

    #[test]
    fn a_ui_entry_marked_alone_has_a_node_to_itself() {
        // W-141: `ui-motion-relief-reported` compares the frame times of three
        // runs; with a room of 0 only, plain tests ran beside it.
        let hosts = ["node-a", "node-b", "node-c"].map(str::to_owned);
        let nodes: Vec<NodeView> = hosts.iter().map(|n| node(n, 14, 20)).collect();
        let plain = |name: &str, host: Option<&str>| Entry {
            host: host.map(str::to_owned),
            ..entry(name, 1, 10.0)
        };
        let mut ui = ask(
            "bundle-1",
            100,
            "ui",
            parse_ui("ready\tui-relief\t294\t0\t0\t0\t1\n").unwrap().0,
        );
        ui.hosts = hosts[..1].to_vec();
        let mut tests = ask("bundle-2", 200, "ctest", vec![plain("next", None)]);
        tests.hosts = hosts[..1].to_vec();
        nothing_here(&mut tests);
        // A plain test runs on the only node: the entry waits, the node held.
        tests.running.push(plain("run", Some("node-a")));
        let placed = decide(&[ui.clone(), tests.clone()], &nodes[..1]);
        assert!(placed.is_empty(), "{placed:?}");
        // That has ended: the entry starts there, and nothing joins it, in
        // this decision or while it runs.
        tests.running.pop();
        let placed = decide(&[ui.clone(), tests.clone()], &nodes[..1]);
        let on_a = vec![("ui-relief".to_owned(), "node-a".to_owned())];
        assert_eq!(names(&placed, 0), on_a);
        assert!(names(&placed, 1).is_empty(), "{placed:?}");
        let mut runs = ui.clone();
        runs.ready.clear();
        runs.running = parse_ui("running\tui-relief\tnode-a\t0\t0\t1\n").unwrap().1;
        let placed = decide(&[runs, tests.clone()], &nodes[..1]);
        assert!(placed.is_empty(), "{placed:?}");
        // Two nodes hold a timing-sensitive entry: it waits, and the third
        // node is not held for it meanwhile.
        ui.hosts = hosts.to_vec();
        tests.hosts = hosts.to_vec();
        tests.running.extend(hosts[..2].iter().map(|host| Entry {
            sensitive: true,
            ..plain(&format!("on-{host}"), Some(host))
        }));
        let placed = decide(&[ui, tests], &nodes);
        assert!(names(&placed, 0).is_empty(), "{placed:?}");
        assert_eq!(
            names(&placed, 1),
            vec![("next".to_owned(), "node-c".to_owned())]
        );
    }

    #[test]
    fn a_timing_sensitive_entry_takes_a_calm_node_to_itself() {
        let calm = vec![node("node-a", 14, 20)];
        let sensitive = Entry {
            sensitive: true,
            ..entry("cli.perf_x", 1, 50.0)
        };
        let mut tests = ask("bundle-1", 100, "tests", vec![sensitive.clone()]);
        nothing_here(&mut tests);
        // An idle node takes it.
        let placed = decide(std::slice::from_ref(&tests), &calm);
        assert_eq!(
            names(&placed, 0),
            vec![("cli.perf_x".to_owned(), "node-a".to_owned())]
        );
        // A node loaded above the sensitive threshold (0.7) refuses it, and
        // still takes a plain test.
        let mut loaded = calm.clone();
        loaded[0].reading = loaded[0].reading.map(|r| Reading { load: 0.8, ..r });
        tests.ready.push(entry("plain", 1, 10.0));
        let placed = decide(std::slice::from_ref(&tests), &loaded);
        assert_eq!(
            names(&placed, 0),
            vec![("plain".to_owned(), "node-a".to_owned())]
        );
        // While it runs on the calm node, nothing else goes there: neither
        // a plain test nor a UI entry, of its check or another.
        tests.ready = vec![entry("plain", 1, 10.0)];
        tests.running.push(Entry {
            host: Some("node-a".to_owned()),
            ..sensitive
        });
        let mut ui = ask(
            "bundle-2",
            200,
            "ui",
            vec![Entry {
                ui: true,
                ..entry("ui-pick", 1, 100.0)
            }],
        );
        nothing_here(&mut ui);
        let placed = decide(&[tests, ui], &calm);
        assert!(placed.is_empty(), "{placed:?}");
    }

    #[test]
    fn a_node_is_held_for_a_timed_test_labelled_node_only() {
        // mitcad#7521: the UI step kept UI entries on every node, so the
        // timed test never got a node to itself. Now the node whose entries
        // end first (node-b) takes no further UI entry and then the test.
        let nodes = vec![node("node-a", 14, 20), node("node-b", 14, 20)];
        let ui_entry = |name: &str, host: Option<&str>, wall: f64| Entry {
            ui: true,
            host: host.map(str::to_owned),
            ..entry(name, 1, wall)
        };
        let mut ui = ask("bundle-1", 100, "ui", vec![ui_entry("ui-next", None, 90.0)]);
        ui.rules.ui_max = 12;
        ui.running = vec![
            ui_entry("ui-a.1", Some("node-a"), 100.0),
            ui_entry("ui-a.2", Some("node-a"), 100.0),
            ui_entry("ui-b", Some("node-b"), 20.0),
        ];
        let timed = Entry {
            sensitive: true,
            alone: true,
            node_only: true,
            here_if_no_node: true,
            ..entry("cli.timed", 7, 35.0)
        };
        let tests = ask("bundle-1", 100, "ctest", vec![timed]);
        let placed = decide(&[tests.clone(), ui.clone()], &nodes);
        assert!(names(&placed, 0).is_empty(), "{placed:?}");
        assert_eq!(
            names(&placed, 1),
            vec![("ui-next".to_owned(), "node-a".to_owned())]
        );
        ui.running.pop();
        let placed = decide(&[tests, ui], &nodes);
        assert_eq!(
            names(&placed, 0),
            vec![("cli.timed".to_owned(), "node-b".to_owned())]
        );
        assert_eq!(
            names(&placed, 1),
            vec![("ui-next".to_owned(), "node-a".to_owned())]
        );
    }

    #[test]
    fn at_most_two_nodes_hold_a_timing_sensitive_entry() {
        let names_of: Vec<String> = (1..=9).map(|i| format!("node-{i}")).collect();
        let nodes: Vec<NodeView> = names_of.iter().map(|n| node(n, 14, 20)).collect();
        let sensitive = |i: usize| Entry {
            sensitive: true,
            ..entry(&format!("timed.{i}"), 1, 50.0)
        };
        let mut ready: Vec<Entry> = (0..5).map(sensitive).collect();
        ready.extend((0..14).map(|i| entry(&format!("plain.{i}"), 1, 10.0)));
        let mut tests = ask("bundle-1", 100, "ctest", ready);
        tests.hosts = names_of.clone();
        nothing_here(&mut tests);
        let placed = decide(std::slice::from_ref(&tests), &nodes);
        let mut per_node: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (name, host) in names(&placed, 0) {
            per_node.entry(host).or_default().push(name);
        }
        let held: Vec<&String> = per_node
            .iter()
            .filter(|(_, run)| run.iter().any(|n| n.starts_with("timed.")))
            .map(|(host, _)| host)
            .collect();
        assert_eq!(held.len(), 2, "{per_node:?}");
        for host in &held {
            assert_eq!(per_node[*host].len(), 1, "alone there: {per_node:?}");
        }
        let plain_nodes = per_node
            .iter()
            .filter(|(_, run)| !run.is_empty() && run.iter().all(|n| n.starts_with("plain.")))
            .count();
        assert_eq!(plain_nodes, 7, "{per_node:?}");
        assert_eq!(per_node.len(), 9, "{per_node:?}");
        assert!(!per_node.contains_key(LOCAL), "{per_node:?}");

        // The node it holds is the least loaded one that takes it.
        let mut loaded = nodes.clone();
        for (n, load) in loaded
            .iter_mut()
            .zip([0.5, 0.1, 0.3, 0.8, 0.2, 0.4, 0.6, 0.65, 0.3])
        {
            n.reading = n.reading.map(|r| Reading { load, ..r });
        }
        tests.ready = vec![sensitive(0)];
        let placed = decide(std::slice::from_ref(&tests), &loaded);
        assert_eq!(
            names(&placed, 0),
            vec![("timed.0".to_owned(), "node-2".to_owned())]
        );

        // While two nodes hold one (of any check), a third timing-sensitive
        // entry goes to no other node: it waits while the machine of the
        // runs is busy, and the plain entries still take the free nodes.
        let mut other = ask("bundle-0", 50, "ctest", Vec::new());
        other.hosts = names_of.clone();
        other.running.push(Entry {
            host: Some("node-1".to_owned()),
            ..sensitive(7)
        });
        tests.running.push(Entry {
            host: Some("node-2".to_owned()),
            ..sensitive(8)
        });
        tests.ready = vec![sensitive(0), entry("plain.0", 1, 10.0)];
        let placed = decide(&[other.clone(), tests], &nodes);
        assert_eq!(
            names(&placed, 1),
            vec![("plain.0".to_owned(), "node-3".to_owned())]
        );
        // It starts on the machine of the runs when that is calm.
        let mut calm_here = ask("bundle-1", 100, "ctest", vec![sensitive(0)]);
        calm_here.hosts = names_of;
        calm_here.running.push(Entry {
            host: Some("node-2".to_owned()),
            ..sensitive(8)
        });
        let placed = decide(&[other.clone(), calm_here.clone()], &nodes);
        assert_eq!(
            names(&placed, 1),
            vec![("timed.0".to_owned(), LOCAL.to_owned())]
        );
        // Not one its own runs predict at `cluster::WAIT_WALL` or more
        // (mitcad#7460): `core.model` started here at the compile gate, calm
        // for that moment, and took twice its time. It waits for one of the
        // two nodes; a shorter one, and one too large for every node, start
        // here as before.
        let started = |e: Entry| {
            let mut check = calm_here.clone();
            check.ready = vec![e];
            names(&decide(&[other.clone(), check], &nodes), 1)
        };
        let known = |memory: u64, wall: f64| Entry {
            sensitive: true,
            known: true,
            ..entry("core.model", memory, wall)
        };
        let here = vec![("core.model".to_owned(), LOCAL.to_owned())];
        assert!(started(known(2, 28.0)).is_empty());
        assert_eq!(started(known(2, 3.0)), here);
        assert_eq!(started(known(20, 28.0)), here);
        // And a node is free for one again as soon as an entry there ends.
        calm_here.running.clear();
        calm_here.rules.load = 0.9;
        let placed = decide(&[other, calm_here], &nodes);
        assert_eq!(
            names(&placed, 1),
            vec![("timed.0".to_owned(), "node-2".to_owned())]
        );
    }

    #[test]
    fn the_reply_counts_the_ui_entries_beside_each_on_its_host() {
        let nodes = vec![node("node-a", 14, 20)];
        let mut service = Service::default();
        let now = Instant::now();
        let ui = |name: &str, host: &str| Entry {
            ui: true,
            host: Some(host.to_owned()),
            ..entry(name, 1, 100.0)
        };
        // This check names the node by its address, the other by its name.
        let mut a = ask("bundle-1", 100, "ui", Vec::new());
        a.running = vec![ui("ui-a", "10.0.0.6"), ui("ui-b", LOCAL)];
        let mut b = ask("bundle-2", 200, "ui", Vec::new());
        b.running = vec![
            ui("ui-c", "node-a"),
            ui("ui-d", "node-a"),
            Entry {
                host: Some("node-a".to_owned()),
                ..entry("plain", 1, 10.0)
            },
        ];
        service.handle(Request::from(b), &nodes, now, &|_| true);
        let reply = service.handle(Request::from(a), &nodes, now, &|_| true);
        assert_eq!(reply.beside.get("ui-a"), Some(&2), "{:?}", reply.beside);
        assert_eq!(reply.beside.get("ui-b"), Some(&0), "{:?}", reply.beside);
        assert_eq!(reply.beside.len(), 2);
    }

    #[test]
    fn locks_hold_within_a_check_not_between_checks() {
        // Nothing goes to a node: the clients may use none.
        let locked = |name: &str| Entry {
            locks: vec!["cargo_build".to_owned()],
            ..entry(name, 1, 10.0)
        };
        let mut ctest = ask("bundle-1", 100, "ctest", Vec::new());
        ctest.hosts.clear();
        ctest.running.push(Entry {
            host: Some(LOCAL.to_owned()),
            ..locked("core.cargo_build")
        });
        let mut corpus = ask("bundle-1", 100, "corpus", vec![locked("core.doctests")]);
        corpus.hosts.clear();
        let mut other = ask("bundle-2", 200, "ctest", vec![locked("core.doctests")]);
        other.hosts.clear();
        let placed = decide(&[ctest, corpus, other], &[]);
        assert!(names(&placed, 1).is_empty(), "the same check's lock holds");
        assert_eq!(names(&placed, 2).len(), 1, "another check's lock does not");
    }

    #[test]
    fn a_checks_own_tests_at_once_do_not_count_the_others() {
        let mut first = ask("bundle-1", 100, "ctest", Vec::new());
        first.hosts.clear();
        first.rules.max_parallel = 2;
        for i in 0..2 {
            first.running.push(Entry {
                host: Some(LOCAL.to_owned()),
                ..entry(&format!("first.{i}"), 1, 10.0)
            });
        }
        let mut second = ask(
            "bundle-2",
            200,
            "ctest",
            vec![
                entry("second.a", 1, 10.0),
                entry("second.b", 1, 10.0),
                entry("second.c", 1, 10.0),
            ],
        );
        second.hosts.clear();
        second.rules.max_parallel = 2;
        let placed = decide(&[first, second], &[]);
        assert_eq!(names(&placed, 1).len(), 2, "{placed:?}");
    }

    #[test]
    fn an_older_checks_claim_on_memory_here_holds_the_newer_ones() {
        // This machine: 20 GiB budget, 12 GiB used by the older check. Its
        // cargo build (16 GiB) waits for memory; the newer check's 6 GiB
        // test would fit but leaves the claim no room.
        let mut older = ask(
            "bundle-1",
            100,
            "ctest",
            vec![entry("core.cargo_build", 16, 1800.0)],
        );
        older.hosts.clear();
        older.rules.budget = 20 * GIB;
        older.running.push(Entry {
            host: Some(LOCAL.to_owned()),
            ..entry("big", 12, 100.0)
        });
        let mut newer = ask("bundle-2", 200, "ctest", vec![entry("small", 6, 10.0)]);
        newer.hosts.clear();
        newer.rules.budget = 20 * GIB;
        let placed = decide(&[older.clone(), newer.clone()], &[]);
        assert!(placed.is_empty(), "{placed:?}");
        // Without the older check's claim the newer test starts.
        older.ready.clear();
        let placed = decide(&[older, newer], &[]);
        assert_eq!(names(&placed, 1).len(), 1);
    }

    #[test]
    fn a_rerun_from_a_left_out_node_starts_here_while_other_checks_keep_the_nodes_busy() {
        // mitcad#3517: the older check's last test came back from a node
        // that was left out (node-b, no longer among its hosts); the newer
        // check keeps node-a busy with entries of its own. The rerun waited
        // for an idle node, which never came, and the older check's run
        // slept with nothing running.
        let nodes = vec![node("node-a", 14, 20)];
        let mut older = ask(
            "bundle-1",
            100,
            "ctest",
            vec![Entry {
                rerun: true,
                node_lost: true,
                ..entry("core.doctests", 2, 120.0)
            }],
        );
        older.hosts = vec!["node-a".to_owned()];
        let mut newer = ask(
            "bundle-2",
            200,
            "ctest",
            (0..20)
                .map(|i| entry(&format!("new.{i}"), 1, 60.0))
                .collect(),
        );
        newer.running.push(Entry {
            host: Some("node-a".to_owned()),
            ..entry("new.running", 1, 600.0)
        });
        let placed = decide(&[older.clone(), newer.clone()], &nodes);
        assert_eq!(
            names(&placed, 0),
            vec![("core.doctests".to_owned(), LOCAL.to_owned())],
            "{placed:?}"
        );
        // Another rerun (after its memory limit) keeps waiting for an idle
        // node, as before.
        older.ready[0].node_lost = false;
        let placed = decide(&[older.clone(), newer.clone()], &nodes);
        assert!(names(&placed, 0).is_empty(), "{placed:?}");
        // With node-a idle the rerun goes there first, alone.
        older.ready[0].node_lost = true;
        newer.running.clear();
        newer.ready.clear();
        let placed = decide(&[older, newer], &nodes);
        assert_eq!(
            names(&placed, 0),
            vec![("core.doctests".to_owned(), "node-a".to_owned())],
            "{placed:?}"
        );
    }

    #[test]
    fn a_long_entry_waits_for_a_node_while_this_machine_is_busy() {
        // mitcad#3963: the check's long entry found the nodes full and
        // started on the machine of the runs while that compiled the next
        // bundle; it ran there half again as long as on a node.
        let nodes = vec![node("node-a", 14, 20)];
        let mut check = ask(
            "bundle-1",
            100,
            "ctest",
            vec![entry("cli.long", 2, 650.0), entry("short", 1, 30.0)],
        );
        check.hosts = vec!["node-a".to_owned()];
        check.running = (0..20)
            .map(|i| Entry {
                host: Some("node-a".to_owned()),
                ..entry(&format!("run.{i}"), 0, 60.0)
            })
            .collect();
        // This machine above its CPU gate, node-a full: the short entry
        // starts here, the long one waits (node-a is held for it).
        check.rules.load = 0.95;
        let placed = decide(std::slice::from_ref(&check), &nodes);
        assert_eq!(
            names(&placed, 0),
            vec![("short".to_owned(), LOCAL.to_owned())],
            "{placed:?}"
        );
        // Calm, it still waits for node-a, which will take it once a test
        // there ends (mitcad#4067: calm at the compile gate, the check's
        // longest entry started here and ran 1307 s against 498 s on a node).
        check.rules.load = 0.3;
        let placed = decide(std::slice::from_ref(&check), &nodes);
        assert_eq!(
            names(&placed, 0),
            vec![("short".to_owned(), LOCAL.to_owned())],
            "{placed:?}"
        );
        // Calm, with no node whose memory ever holds it (node-a's budget is
        // 1 GiB), it starts here as before, ahead of the shorter one.
        let small = vec![node("node-a", 3, 20)];
        let placed = decide(std::slice::from_ref(&check), &small);
        assert_eq!(
            names(&placed, 0),
            vec![
                ("cli.long".to_owned(), LOCAL.to_owned()),
                ("short".to_owned(), LOCAL.to_owned())
            ],
            "{placed:?}"
        );
        // Busy here with node-a free: the long entry goes to node-a first.
        check.rules.load = 0.95;
        check.running.clear();
        let placed = decide(std::slice::from_ref(&check), &nodes);
        assert_eq!(
            names(&placed, 0).first(),
            Some(&("cli.long".to_owned(), "node-a".to_owned())),
            "{placed:?}"
        );
    }

    #[test]
    fn a_node_is_held_for_a_long_entry_across_the_clients() {
        // mitcad#4038: a big check's longest entry (4.2 GiB predicted) fit
        // no node; whenever a node freed memory, a shorter entry took it,
        // also one of a client placed before its own (the check's corpus
        // runner goes before its ctest runner), and it ended the run.
        let nodes = vec![node("node-a", 5, 20), node("node-b", 4, 20)];
        let mut corpus = ask(
            "bundle-1",
            100,
            "corpus",
            vec![entry("file.1", 1, 30.0), entry("file.2", 1, 30.0)],
        );
        nothing_here(&mut corpus);
        let mut ctest = ask(
            "bundle-1",
            100,
            "ctest",
            vec![entry("cli.long", 4, 650.0), entry("short", 1, 30.0)],
        );
        nothing_here(&mut ctest);
        // 4 GiB runs on each node: node-a's budget is 7 GiB (3 free), node-b's
        // 6 GiB (2 free). Neither takes the long entry now; both take a
        // short one.
        let on = |host: &str, count: usize| -> Vec<Entry> {
            (0..count)
                .map(|i| Entry {
                    host: Some(host.to_owned()),
                    ..entry(&format!("{host}.run.{i}"), 1, 60.0)
                })
                .collect()
        };
        ctest.running.extend(on("node-a", 4));
        ctest.running.extend(on("node-b", 4));
        let both = [corpus.clone(), ctest.clone()];
        let placed = decide(&both, &nodes);
        // node-a, with the most memory free, is held for the long entry:
        // the shorter entries of both clients go to node-b while it has
        // room, none to node-a.
        assert!(placed.iter().all(|p| p.host == "node-b"), "{placed:?}");
        assert_eq!(
            names(&placed, 0),
            vec![
                ("file.1".to_owned(), "node-b".to_owned()),
                ("file.2".to_owned(), "node-b".to_owned())
            ],
            "{placed:?}"
        );
        assert!(names(&placed, 1).is_empty(), "{placed:?}");
        // An older check still goes first: its entry may take node-a's room.
        let mut older = ask("bundle-0", 50, "ctest", vec![entry("old.1", 1, 30.0)]);
        nothing_here(&mut older);
        let placed = decide(&[older, corpus.clone(), ctest.clone()], &nodes);
        assert_eq!(
            names(&placed, 0),
            vec![("old.1".to_owned(), "node-a".to_owned())],
            "{placed:?}"
        );
        // Two of node-a's entries have ended: it takes the long entry, and
        // takes it before the corpus runner's entries, though that client is
        // placed first.
        ctest
            .running
            .retain(|e| e.name != "node-a.run.0" && e.name != "node-a.run.1");
        let nodes = vec![node("node-a", 7, 20), node("node-b", 4, 20)];
        let both = [corpus, ctest.clone()];
        let placed = decide(&both, &nodes);
        assert_eq!(
            names(&placed, 1).first(),
            Some(&("cli.long".to_owned(), "node-a".to_owned())),
            "{placed:?}"
        );
        assert!(
            names(&placed, 0).iter().all(|(_, host)| host == "node-b"),
            "{placed:?}"
        );
        // A client that keeps the old order holds no node.
        let mut old = ctest;
        old.rules.local_first = true;
        let mut world = World {
            asks: std::slice::from_ref(&old),
            nodes: &nodes,
            running: Vec::new(),
            held: 0,
            reserved: Vec::new(),
            drains: Vec::new(),
            stranded: Vec::new(),
        };
        world.hold_for_long(&[0]);
        assert!(world.drains.is_empty());
    }

    #[test]
    fn requests_and_answers_go_as_one_line_of_json() {
        let mut a = ask("bundle-1", 100, "ctest", vec![entry("core.model", 2, 30.0)]);
        a.rules.ui_max = usize::MAX;
        a.running.push(Entry {
            host: Some("node-a".to_owned()),
            current: Some(5),
            ..entry("geometry.x", 1, 5.0)
        });
        let text = serde_json::to_string(&Request::from(a.clone())).unwrap();
        assert!(!text.contains('\n'));
        assert!(text.starts_with("{\"kind\":\"ask\""), "{text}");
        let Request::Ask(back) = serde_json::from_str::<Request>(&text).unwrap() else {
            panic!("not an ask: {text}");
        };
        assert_eq!(back.ready, a.ready);
        assert_eq!(back.running, a.running);
        assert_eq!(back.rules, a.rules);
        let ping: Request = serde_json::from_str("{\"kind\":\"ping\"}").unwrap();
        assert!(matches!(ping, Request::Ping));
        // A newer client's fields the service does not know are left out.
        let reply: Reply = serde_json::from_str(
            "{\"format\":1,\"start\":[{\"name\":\"a\",\"host\":\"local\"}],\"later\":1}",
        )
        .unwrap();
        assert_eq!(reply.start.len(), 1);
    }

    /// A run's question as the client from before W-133 writes it. As text of
    /// its own, not from `Ask`: a field renamed there must not change here.
    /// Nothing starts on the machine of the runs; on node-a, of 20 threads,
    /// 17.5 cores are booked, so its CPU gate (18) has room for
    /// `geometry.small` and not for `geometry.core`.
    #[cfg(unix)]
    fn older_request() -> Value {
        let entry = |name: &str, cores: f64, host: Option<&str>| {
            let mut entry: Value = serde_json::from_str(
                r#"{"name": "", "memory": 1073741824, "cores": 0.0, "wall": 60.0,
                "known": true, "rank": 60.0, "score": 60.0, "lane": false,
                "sensitive": false, "ui": false, "ui_room": null, "alone": false,
                "serial": false, "locks": [], "fixture": false, "lost": false,
                "rerun": false, "node_lost": false, "here": false,
                "node_only": false, "here_if_no_node": false, "host": null,
                "current": null}"#,
            )
            .unwrap();
            entry["name"] = json!(name);
            entry["cores"] = json!(cores);
            entry["host"] = json!(host);
            entry
        };
        let mut request: Value = serde_json::from_str(
            r#"{"kind": "ask", "format": 1, "check": "bundle-1", "since": 100,
            "client": "ctest", "pid": 0, "hosts": ["node-a"],
            "rules": {"budget": 0, "free_reserve": null, "available": 0,
                "load": 0.25, "cores": 16.0, "cpu_gate": 0.9,
                "sensitive_load": 0.5, "sensitive_max": 1, "ui_max": 12,
                "lane_share": 0.5, "max_parallel": 16,
                "memory_floor": 1073741824, "node_reserve": 2147483648,
                "local_first": false, "full_cores": 16.0}}"#,
        )
        .unwrap();
        request["ready"] = json!([
            entry("geometry.core", 1.0, None),
            entry("geometry.small", 0.25, None),
        ]);
        request["running"] = json!([
            entry("geometry.here", 1.0, Some("local")),
            entry("geometry.wide", 17.5, Some("node-a")),
        ]);
        request
    }

    #[cfg(unix)]
    #[test]
    fn an_older_clients_request_is_placed_as_before() {
        // W-133, W-758: the service serves every check on the machine, also
        // those whose runner is older than it.
        let start = |request: &Value, nodes: &[NodeView]| {
            let (mut client, server) = std::os::unix::net::UnixStream::pair().unwrap();
            writeln!(client, "{request}").unwrap();
            answer(&server, &mut Service::default(), nodes);
            let mut line = String::new();
            BufReader::new(&client).read_line(&mut line).unwrap();
            // As the older client reads it: these fields, by these names.
            let reply: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(reply["format"], 1, "{line}");
            assert!(reply["error"].is_null(), "{line}");
            let mut start: Vec<String> = reply["start"]
                .as_array()
                .unwrap()
                .iter()
                .map(|grant| {
                    assert_eq!(grant["host"], "node-a", "{line}");
                    grant["name"].as_str().unwrap().to_owned()
                })
                .collect();
            start.sort();
            start
        };
        let before = older_request();
        // A client from before the fields that came to format 1 one by one.
        let mut first = before.clone();
        first["rules"].as_object_mut().unwrap().remove("full_cores");
        for list in ["ready", "running"] {
            for entry in first[list].as_array_mut().unwrap() {
                for field in ["known", "node_lost", "node_only", "here_if_no_node"] {
                    entry.as_object_mut().unwrap().remove(field);
                }
            }
        }
        for request in [before, first] {
            let mut nodes = vec![node("node-a", 14, 20)];
            assert_eq!(start(&request, &nodes), ["geometry.small"]);
            // What the cluster's folder sets holds for its entries too.
            if let Some(reading) = &mut nodes[0].reading {
                let text = "tests-per-thread 1.5\ncpu-gate 2\n";
                reading.overcommit = crate::processor::parse_shares(text).overcommit;
            }
            assert_eq!(start(&request, &nodes), ["geometry.core", "geometry.small"]);
        }
    }

    /// Whether `new` says all that `old` says; it may have further fields.
    #[cfg(unix)]
    fn says_all(new: &Value, old: &Value) -> bool {
        match (new, old) {
            (Value::Object(new), Value::Object(old)) => old
                .iter()
                .all(|(key, old)| new.get(key).is_some_and(|new| says_all(new, old))),
            (Value::Array(new), Value::Array(old)) => {
                new.len() == old.len() && new.iter().zip(old).all(|(new, old)| says_all(new, old))
            }
            _ => new == old,
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_older_services_answer_starts_what_it_places() {
        // W-133, W-758: a check's runner is often newer than the service.
        // The service's answers to the ping and to the question, as the one
        // from before W-133 writes them and as the first of format 1 did.
        let before = [
            r#"{"format":1,"start":[],"note":"rules 0123456789ab","error":null,"state":null,"beside":{},"rules":"0123456789ab","program":"/opt/mitcad-testrun","kinds":["node_only"]}"#,
            r#"{"format":1,"start":[{"name":"geometry.small","host":"node-a"}],"note":"","error":null,"state":null,"beside":{"ui-pick":2},"rules":"0123456789ab","program":"/opt/mitcad-testrun","kinds":["node_only"]}"#,
        ];
        let first = [
            r#"{"format":1,"start":[],"note":"the queue"}"#,
            r#"{"format":1,"start":[{"name":"geometry.small","host":"node-a"}],"note":""}"#,
        ];
        let path = std::env::temp_dir().join(format!("mitcad-tq-old-{}.sock", std::process::id()));
        for (answers, steps, beside) in [(before, true, Some(2)), (first, false, None)] {
            let _ = fs::remove_file(&path);
            let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
            let service = std::thread::spawn(move || {
                answers.map(|text| {
                    let (mut stream, _) = listener.accept().unwrap();
                    let mut line = String::new();
                    BufReader::new(&stream).read_line(&mut line).unwrap();
                    writeln!(stream, "{text}").unwrap();
                    serde_json::from_str::<Value>(&line).unwrap()
                })
            });
            let o = Options {
                queue_socket: Some(path.clone()),
                queue_pid: Some(0),
                ..Options::default()
            };
            let mut link = Link::open(&o, "ctest", "bundle-1").unwrap();
            link.check = "bundle-1".to_owned();
            link.since = 100;
            assert_eq!(link.keeps(NODE_ONLY), steps);
            let old = older_request();
            let Request::Ask(ask) = serde_json::from_value(old.clone()).unwrap() else {
                panic!("not an ask: {old}");
            };
            let placed = link.ask_now(ask.hosts, ask.rules, ask.ready, ask.running);
            let start = vec![Grant {
                name: "geometry.small".to_owned(),
                host: "node-a".to_owned(),
            }];
            let beside = beside.map(|n| ("ui-pick".to_owned(), n));
            assert_eq!(placed, Asked::Placed(start, beside.into_iter().collect()));
            // The older service finds in the requests all that it reads.
            let [ping, question] = service.join().unwrap();
            assert_eq!(ping, json!({"kind": "ping"}));
            assert!(says_all(&question, &old), "{question}\nis not\n{old}");
        }
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn another_format_is_refused() {
        let mut service = Service::default();
        let mut a = ask("bundle-1", 100, "ctest", Vec::new());
        a.format = FORMAT + 1;
        let reply = service.handle(Request::from(a), &[], Instant::now(), &|_| true);
        assert!(reply.error.is_some());
    }

    #[test]
    fn the_check_scripts_ui_entries_parse() {
        let text = "ready\tpick\t120\t3\t0\t0\nready\torbit-screens\t\t\t1\t0\n# a comment\n\nrunning\tsketch\t10.0.0.5\t\t0\n";
        let (ready, running) = parse_ui(text).unwrap();
        assert_eq!(ready.len(), 2);
        assert_eq!(ready[0].name, "pick");
        assert_eq!(ready[0].rank, 120.0);
        assert_eq!(ready[0].ui_room, Some(3));
        assert!(ready[0].ui && !ready[0].here);
        assert_eq!(ready[1].wall, UI_UNKNOWN_WALL);
        assert!(ready[0].known && !ready[1].known);
        assert!(ready[1].here);
        assert_eq!(ready[1].ui_room, None);
        assert_eq!(running[0].host.as_deref(), Some("10.0.0.5"));
        assert!(parse_ui("started\tx\n").is_err());
        assert!(parse_ui("ready\t\t1\n").is_err());
    }

    #[test]
    fn a_ui_entry_books_its_measured_cores() {
        // mitcad#4803: the p90 of the runs' CPU over wall time; runs without
        // a CPU time (recorded before the script measured it) do not count,
        // and an entry without such runs books one core.
        use crate::profile::{Profiles, ResultKind, Run, TestProfile};
        let run = |wall: f64, cpu: f64| Run {
            when: 0,
            result: ResultKind::Passed,
            wall,
            cpu,
            peak: 0,
            load: 0.0,
            limit: None,
            beside: Some(0),
            child_seconds: None,
            rerun_of: None,
            waited: None,
        };
        let mut profiles = Profiles::default();
        profiles.tests.insert(
            "ui-rvt-import".to_owned(),
            TestProfile {
                runs: vec![run(500.0, 0.0), run(460.0, 920.0), run(480.0, 960.0)],
                ..TestProfile::default()
            },
        );
        profiles.tests.insert(
            "ui-pick".to_owned(),
            TestProfile {
                runs: vec![run(40.0, 0.0)],
                ..TestProfile::default()
            },
        );
        assert!((ui_cores(&profiles, "rvt-import") - 2.0).abs() < 1e-9);
        assert_eq!(ui_cores(&profiles, "pick"), UI_CORES);
        // Half of its time it waited for a processor (W-540).
        let waits = Run {
            waited: Some(480.0),
            ..run(960.0, 960.0)
        };
        let import = profiles.tests.get_mut("ui-rvt-import").unwrap();
        import.runs = vec![run(480.0, 960.0), waits.clone(), waits];
        assert!((ui_cores(&profiles, "rvt-import") - 2.0).abs() < 1e-9);
        assert_eq!(ui_cores(&profiles, "unknown"), UI_CORES);
    }

    #[test]
    fn the_state_names_each_check_its_entries_and_hosts() {
        let nodes = vec![node("node-a", 14, 20)];
        let mut service = Service::default();
        // Larger than any host takes now: it waits.
        let mut a = ask("bundle-1", 100, "ctest", vec![entry("waits", 100, 1.0)]);
        a.running.push(Entry {
            host: Some("10.0.0.6".to_owned()),
            ..entry("runs", 1, 1.0)
        });
        a.running.push(Entry {
            host: Some(LOCAL.to_owned()),
            ..entry("busy", 1, 1.0)
        });
        let reply = service.handle(Request::from(a), &nodes, Instant::now(), &|_| true);
        assert!(reply.start.is_empty(), "{:?}", reply.start);
        let state = service.state(&nodes, Instant::now());
        let check = &state["checks"][0];
        assert_eq!(check["check"], "bundle-1");
        assert_eq!(check["ready"], 1);
        assert_eq!(check["running"], 2);
        assert_eq!(check["hosts"]["node-a"], 1);
        assert_eq!(check["hosts"][LOCAL], 1);
        assert_eq!(check["waiting"][0], "waits");
        assert_eq!(state["nodes"][0]["entries"], 1);
    }

    #[test]
    fn the_answers_name_the_services_rules_and_program() {
        // mitcad#4054: bundle-dev-695 and -696 ran the runner of mitcad#4038
        // through a service built before it; nothing told so.
        let id = rules_id();
        assert_eq!(id.len(), 12);
        assert!(id.chars().all(|c| c.is_ascii_hexdigit()), "{id}");
        assert_eq!(rules_id(), id);
        let mut service = Service {
            program: "/home/user/.local/bin/mitcad-testrun".to_owned(),
            ..Service::default()
        };
        let reply = service.handle(Request::Ping, &[], Instant::now(), &|_| true);
        assert_eq!(reply.rules, id);
        assert_eq!(reply.program, "/home/user/.local/bin/mitcad-testrun");
        assert!(
            reply.note.contains(&format!("rules {id}")),
            "{}",
            reply.note
        );
        let a = ask("bundle-1", 100, "ctest", vec![entry("t", 1, 1.0)]);
        let reply = service.handle(Request::from(a), &[], Instant::now(), &|_| true);
        assert_eq!(reply.rules, id);
        // A service built before names none: its answer still parses.
        let old: Reply = serde_json::from_str(r#"{"format":1,"start":[],"note":"x"}"#).unwrap();
        assert!(old.rules.is_empty() && old.program.is_empty());
        // mitcad#4759: each answer names the entry kinds the service keeps;
        // one built before names none (the step then leaves it).
        assert_eq!(reply.kinds, vec![NODE_ONLY.to_owned()]);
        let ping = service.handle(Request::Ping, &[], Instant::now(), &|_| true);
        assert!(
            ping.kinds.iter().any(|k| k == NODE_ONLY),
            "{:?}",
            ping.kinds
        );
        assert!(old.kinds.is_empty());
    }

    #[test]
    fn a_client_says_when_the_queue_has_other_rules() {
        assert_eq!(rules_note("0123456789ab", "0123456789ab"), None);
        let other = rules_note("0123456789ab", "ba9876543210").unwrap();
        assert!(other.contains("rules 0123456789ab"), "{other}");
        assert!(
            other.contains("this runner's (rules ba9876543210)"),
            "{other}"
        );
        assert!(other.contains("--queue-install"), "{other}");
        let old = rules_note("", "ba9876543210").unwrap();
        assert!(old.contains("before mitcad#4054"), "{old}");
    }

    #[test]
    fn a_service_just_started_waits_for_the_nodes_readings() {
        // mitcad#4054: a service started again (its program replaced) has
        // no node reading for a moment; without one a node takes nothing
        // and every ready entry would start on the machine of the runs.
        let now = Instant::now();
        let mut unread = node("node-b", 12, 20);
        unread.reading = None;
        let nodes = vec![node("node-a", 12, 20), unread];
        let mut service = Service {
            warm_until: Some(now + WARM_UP),
            ..Service::default()
        };
        assert!(service.warming(&nodes, now));
        let a = ask("bundle-1", 100, "ctest", vec![entry("t", 1, 1.0)]);
        let reply = service.handle(Request::from(a.clone()), &nodes, now, &|_| true);
        assert!(reply.start.is_empty(), "{:?}", reply.start);
        // The client is known meanwhile: the service is not idle.
        assert!(!service.idle());
        // Every node read: it places.
        let read = vec![node("node-a", 12, 20), node("node-b", 12, 20)];
        assert!(!service.warming(&read, now));
        let reply = service.handle(Request::from(a.clone()), &read, now, &|_| true);
        assert_eq!(reply.start.len(), 1);
        // After the warm-up it places without a node's reading too.
        let mut late = Service {
            warm_until: Some(now),
            ..Service::default()
        };
        assert!(!late.warming(&nodes, now + Duration::from_secs(1)));
        let reply = late.handle(
            Request::from(a),
            &nodes,
            now + Duration::from_secs(1),
            &|_| true,
        );
        assert_eq!(reply.start.len(), 1);
    }

    #[test]
    fn an_entry_of_nearly_five_minutes_goes_ahead_of_the_lane() {
        // mitcad#4054: in bundle-dev-695 and -696 a corpus entry predicted
        // 298.7 s (it ran 262 and 366 s) was not a long entry at 300 s and
        // started with the rest after the lane, three minutes after the
        // compile gate; the check's tail after the gate is some ten minutes.
        let nodes = vec![node("node-a", 12, 20)];
        let mut ready: Vec<Entry> = (0..20)
            .map(|i| Entry {
                lane: true,
                score: 5.0,
                ..entry(&format!("lane.{i}"), 1, 60.0)
            })
            .collect();
        ready.push(entry("corpus", 3, 298.7));
        let mut a = ask("bundle-1", 100, "ctest", ready);
        nothing_here(&mut a);
        let mut service = Service::default();
        let reply = service.handle(Request::from(a), &nodes, Instant::now(), &|_| true);
        assert_eq!(
            reply.start.first().map(|g| g.name.as_str()),
            Some("corpus"),
            "{:?}",
            reply.start
        );
    }

    #[test]
    fn the_runner_is_installed_through_a_file_beside_the_queues_program() {
        let dir = std::env::temp_dir().join(format!(
            "mitcad-testrun-queue-install-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let runner = dir.join("runner");
        let target = dir.join("mitcad-testrun");
        fs::write(&runner, b"new build").unwrap();
        // None there yet: it is put in place.
        assert_eq!(install(&runner, &target), Ok(true));
        assert_eq!(fs::read(&target).unwrap(), b"new build");
        // The same program: nothing to do.
        assert_eq!(install(&runner, &target), Ok(false));
        // An older one is replaced, by a new file (the running service
        // keeps its own), and no partial file is left beside it. The older
        // one has another size: on Windows a copy keeps the runner's write
        // time, which can fall in the same clock tick as the older one's,
        // and there is no inode, so size is what tells them apart there.
        fs::write(&target, b"an older build").unwrap();
        let before = Stamp::of(&target).unwrap();
        assert_eq!(install(&runner, &target), Ok(true));
        assert_eq!(fs::read(&target).unwrap(), b"new build");
        let after = Stamp::of(&target);
        assert!(before.replaced_by(after.as_ref()));
        // Where the service runs (unix), the program is a new file.
        #[cfg(unix)]
        assert_ne!(after.map(|s| s.file), Some(before.file));
        let mut names: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["mitcad-testrun", "runner"]);
        assert!(install(&dir.join("none"), &target).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_replaced_program_is_told_from_its_start() {
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let start = Stamp {
            len: 2_408_536,
            modified: Some(at),
            file: 7,
        };
        assert!(!start.replaced_by(Some(&start.clone())));
        // Being put in place: not yet.
        assert!(!start.replaced_by(None));
        for now in [
            Stamp {
                file: 8,
                ..start.clone()
            },
            Stamp {
                len: 2_500_000,
                ..start.clone()
            },
            Stamp {
                modified: Some(at + Duration::from_secs(60)),
                ..start.clone()
            },
        ] {
            assert!(start.replaced_by(Some(&now)), "{now:?}");
        }
    }

    #[test]
    fn a_node_is_held_for_a_checks_step_and_its_claim_kept_while_it_runs() {
        // mitcad#4759: the check's corpus step asked for a node with 10 GiB
        // available after the queue had filled every node with the check's
        // tests (8.4 GiB left on each, bundle-dev-862), found none and ran
        // on the machine of the check. As a node-only entry of the queue
        // (`step_node::entry`) a node is held for it until it has the room.
        let step = crate::step_node::entry("corpus", 8 * GIB);
        let mut corpus = ask("bundle-1", 100, "corpus-step", vec![step.clone()]);
        // Its client's rules leave no room here; but even a client with
        // room here never gets the step here.
        corpus.rules = rules();
        let mut ctest = ask(
            "bundle-1",
            100,
            "ctest",
            vec![entry("short.1", 1, 30.0), entry("short.2", 1, 30.0)],
        );
        nothing_here(&mut ctest);
        let on = |host: &str, count: usize| -> Vec<Entry> {
            (0..count)
                .map(|i| Entry {
                    host: Some(host.to_owned()),
                    ..entry(&format!("{host}.run.{i}"), 1, 60.0)
                })
                .collect()
        };
        ctest.running.extend(on("node-a", 4));
        ctest.running.extend(on("node-b", 4));
        // Each node's budget is 4 GiB running + 8 GiB available - 2 GiB
        // reserve = 10 GiB: neither takes the step's 8 GiB beside its 4.
        let nodes = vec![node("node-a", 8, 20), node("node-b", 8, 20)];
        let placed = decide(&[corpus.clone(), ctest.clone()], &nodes);
        assert!(names(&placed, 0).is_empty(), "{placed:?}");
        // node-a is held for it: the check's other entries go to node-b only.
        assert_eq!(
            names(&placed, 1),
            vec![
                ("short.1".to_owned(), "node-b".to_owned()),
                ("short.2".to_owned(), "node-b".to_owned())
            ],
            "{placed:?}"
        );
        // Two of node-a's tests have ended: it takes the step.
        ctest
            .running
            .retain(|e| e.name != "node-a.run.0" && e.name != "node-a.run.1");
        let nodes = vec![node("node-a", 10, 20), node("node-b", 8, 20)];
        let placed = decide(&[corpus.clone(), ctest.clone()], &nodes);
        assert_eq!(
            names(&placed, 0),
            vec![("corpus".to_owned(), "node-a".to_owned())],
            "{placed:?}"
        );
        // It runs there, its runner has not taken its memory yet (the
        // reading shows 10 GiB available still): the node's budget for the
        // other entries keeps the whole claim out, 2 + 8 running + 10 - 2
        // reserve - 8 pending = 10 GiB, all of it taken.
        corpus.ready.clear();
        corpus.running.push(Entry {
            host: Some("node-a".to_owned()),
            ..step.clone()
        });
        let asks = [corpus.clone(), ctest.clone()];
        let budget = |asks: &[Ask], nodes: &[NodeView]| {
            let mut world = World {
                asks,
                nodes,
                running: Vec::new(),
                held: 0,
                reserved: Vec::new(),
                drains: Vec::new(),
                stranded: Vec::new(),
            };
            for (c, a) in asks.iter().enumerate() {
                for e in &a.running {
                    let place = world.place_of(e.host.as_deref());
                    let mut e = e.clone();
                    e.ago = Some(f64::MAX);
                    world.running.push((c, e, place));
                }
            }
            let (host, _) = world.node_host(1, 0, false, false, false).unwrap();
            (host.limits.budget, host.running.memory)
        };
        assert_eq!(budget(&asks[..], &nodes[..]), (10 * GIB, 10 * GIB));
        let placed = decide(&asks, &nodes);
        assert!(
            placed.iter().all(|p| p.host == "node-b"),
            "nothing beside the step's claim on node-a: {placed:?}"
        );
        // Once it tells that it has grown into its claim (and the reading
        // shows it), only the rest of the node is free for others.
        corpus.running[0].current = Some(8 * GIB);
        let grown = [node("node-a", 4, 20), node("node-b", 8, 20)];
        let asks = [corpus, ctest];
        assert_eq!(budget(&asks[..], &grown[..]), (12 * GIB, 10 * GIB));
    }

    #[test]
    fn a_checks_step_never_starts_on_the_machine_of_the_runs() {
        // No node may take it (none listed for its client): it waits, though
        // this machine has the room; a plain entry of that size starts here.
        let mut step = ask(
            "bundle-1",
            100,
            "corpus-step",
            vec![crate::step_node::entry("corpus", 8 * GIB)],
        );
        step.hosts.clear();
        assert!(decide(&[step.clone()], &[node("node-a", 14, 20)]).is_empty());
        step.ready = vec![entry("corpus", 8, 300.0)];
        let placed = decide(&[step], &[node("node-a", 14, 20)]);
        assert_eq!(
            names(&placed, 0),
            vec![("corpus".to_owned(), LOCAL.to_owned())]
        );
    }

    #[test]
    fn a_runs_node_only_tests_spread_over_the_nodes_and_never_start_here() {
        // mitcad#4802: the corpus step's runner places each of its tests
        // through the queue as a node-only entry (`--node-only`), instead
        // of the whole step on one node: two that do not fit one node
        // beside each other go to two nodes, none to the machine of the
        // runs, though its rules leave room here.
        let only = |name: &str, memory: u64, wall: f64| Entry {
            node_only: true,
            ..entry(name, memory, wall)
        };
        let corpus = ask(
            "bundle-1",
            100,
            "corpus",
            vec![
                only("f3d.corpus_designs.1", 8, 600.0),
                only("iam.corpus", 6, 330.0),
                only("solidcraft.corpus", 2, 10.0),
            ],
        );
        // Each node's budget: 14 GiB available less the 2 GiB reserve.
        let nodes = vec![node("node-a", 14, 20), node("node-b", 14, 20)];
        let placed = names(&decide(std::slice::from_ref(&corpus), &nodes), 0);
        assert_eq!(placed.len(), 3, "{placed:?}");
        assert!(placed.iter().all(|(_, host)| host != LOCAL), "{placed:?}");
        let host_of = |name: &str| {
            placed
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, host)| host.clone())
        };
        assert_ne!(
            host_of("f3d.corpus_designs.1"),
            host_of("iam.corpus"),
            "{placed:?}"
        );
        // Without a node none starts: they wait (the runner's --node-only
        // seconds end the wait, `runner::node_only_now`).
        assert!(decide(&[corpus], &[]).is_empty());
    }

    #[test]
    fn a_ui_entry_labelled_node_only_waits_for_a_node_with_room_here() {
        // mitcad#7279: `app.ui-linux-tutorials-hold` started on the machine
        // of the runs whenever no node took it at that moment, and took 35
        // and 56 s there beside the next bundle's build (18 s on a node).
        // node-a is full of another check's test, which leaves it room for
        // the UI entry once it ends; this machine has room now.
        let hold = |node_only: bool| {
            let mut a = ask(
                "bundle-1",
                100,
                "ctest",
                vec![Entry {
                    ui: true,
                    node_only,
                    here_if_no_node: node_only,
                    ..entry("app.ui-linux-tutorials-hold", 2, 18.0)
                }],
            );
            a.rules.ui_max = 12;
            a
        };
        let mut other = ask("bundle-0", 50, "ctest", Vec::new());
        other.running.push(Entry {
            host: Some("node-a".to_owned()),
            ..entry("other.busy", 4, 600.0)
        });
        let full = vec![node("node-a", 3, 20)];
        // Without the label it starts here, as before.
        let placed = decide(&[other.clone(), hold(false)], &full);
        let name = "app.ui-linux-tutorials-hold".to_owned();
        assert_eq!(
            names(&placed, 1),
            vec![(name.clone(), LOCAL.to_owned())],
            "{placed:?}"
        );
        // Labelled it waits, and starts on the node once that has room.
        let placed = decide(&[other, hold(true)], &full);
        assert!(names(&placed, 1).is_empty(), "{placed:?}");
        let free = vec![node("node-a", 14, 20)];
        let labelled = hold(true);
        let placed = decide(std::slice::from_ref(&labelled), &free);
        assert_eq!(
            names(&placed, 0),
            vec![(name.clone(), "node-a".to_owned())],
            "{placed:?}"
        );
        // Without any node it starts here.
        let placed = decide(std::slice::from_ref(&labelled), &[]);
        assert_eq!(names(&placed, 0), vec![(name, LOCAL.to_owned())]);
    }

    #[test]
    fn a_runs_node_only_test_no_node_could_take_starts_here_at_once() {
        // mitcad#4852: bundle-dev-884 to -888 waited the whole node-only
        // time for f3d.corpus_designs.1, whose claim no node's budget held
        // (the nodes' available memory less their reserve), and then ran it
        // here, the step's last test. Now it starts here at once, while the
        // run's test a node takes goes there.
        let only = |name: &str, memory: u64, wall: f64| Entry {
            node_only: true,
            here_if_no_node: true,
            ..entry(name, memory, wall)
        };
        let corpus = ask(
            "bundle-1",
            100,
            "corpus",
            vec![
                only("f3d.corpus_designs.1", 8, 300.0),
                only("iam.corpus", 2, 300.0),
            ],
        );
        // Each node's budget: 7 GiB available less the 2 GiB reserve.
        let nodes = vec![node("node-a", 7, 20), node("node-b", 7, 20)];
        let placed = names(&decide(std::slice::from_ref(&corpus), &nodes), 0);
        assert!(
            placed.contains(&("f3d.corpus_designs.1".to_owned(), LOCAL.to_owned())),
            "{placed:?}"
        );
        assert!(
            placed
                .iter()
                .any(|(name, host)| name == "iam.corpus" && host != LOCAL),
            "{placed:?}"
        );
        // Without any node it starts here too.
        let alone = ask(
            "bundle-1",
            100,
            "corpus",
            vec![only("f3d.corpus_designs.1", 8, 300.0)],
        );
        assert_eq!(
            names(&decide(std::slice::from_ref(&alone), &[]), 0),
            vec![("f3d.corpus_designs.1".to_owned(), LOCAL.to_owned())]
        );
        // A node whose budget holds it once the entries running there have
        // ended (4 GiB of another check's beside 7 GiB available) is held
        // for it: it waits for that node, not here.
        let mut other = ask("bundle-0", 50, "ctest", Vec::new());
        other.running.push(Entry {
            host: Some("node-a".to_owned()),
            ..entry("other.busy", 4, 600.0)
        });
        let placed = decide(&[other, alone], &nodes);
        assert!(names(&placed, 1).is_empty(), "{placed:?}");
        // A step's node-only entry (`step_node`) never starts here: it
        // bounds its own wait for a node.
        let step = ask(
            "bundle-1",
            100,
            "corpus-step",
            vec![Entry {
                node_only: true,
                ..entry("corpus", 8, 240.0)
            }],
        );
        assert!(decide(std::slice::from_ref(&step), &nodes).is_empty());
        assert!(decide(&[step], &[]).is_empty());
    }

    #[test]
    fn the_edit_test_of_mitcad_4946_waits_for_a_node_through_the_queue() {
        // mitcad#4946: `cli.f3d_edit_reported` (predicted 178 s, 1.6 cores,
        // no long entry) started on the machine of the runs at the compile
        // gate in bundle-dev-967 to -978 and ran 312 to 412 s there, 170 to
        // 181 s on a node. The service decides where a queued check's entries
        // start by its own rules, and in bundle-dev-975 to -978 it still ran
        // the confirmed pin's runner, from before mitcad#4906's `NODE_WALL`;
        // under that rule the entry waits for a node, as here.
        let nodes = vec![node("node-a", 14, 20)];
        let edit = Entry {
            cores: 1.6,
            ..entry("cli.f3d_edit_reported", 2, 178.0)
        };
        let mut check = ask(
            "bundle-1",
            100,
            "ctest",
            vec![edit, entry("short", 1, 30.0)],
        );
        check.hosts = vec!["node-a".to_owned()];
        check.running = (0..20)
            .map(|i| Entry {
                host: Some("node-a".to_owned()),
                ..entry(&format!("run.{i}"), 0, 60.0)
            })
            .collect();
        // Calm here for a moment at the compile gate, node-a full: the short
        // entry starts here, the edit test waits for node-a.
        for load in [0.3, 0.95] {
            check.rules.load = load;
            let placed = decide(std::slice::from_ref(&check), &nodes);
            assert_eq!(
                names(&placed, 0),
                vec![("short".to_owned(), LOCAL.to_owned())],
                "load {load}: {placed:?}"
            );
        }
        // Once node-a has room, it goes there before the shorter entry.
        check.rules.load = 0.3;
        check.running.truncate(10);
        let placed = decide(std::slice::from_ref(&check), &nodes);
        assert_eq!(
            names(&placed, 0).first(),
            Some(&("cli.f3d_edit_reported".to_owned(), "node-a".to_owned())),
            "{placed:?}"
        );
        // With no node whose memory ever holds it (node-a's budget is
        // 1 GiB), it starts here as before.
        check.running = (0..20)
            .map(|i| Entry {
                host: Some("node-a".to_owned()),
                ..entry(&format!("run.{i}"), 0, 60.0)
            })
            .collect();
        let small = vec![node("node-a", 3, 20)];
        let placed = decide(std::slice::from_ref(&check), &small);
        assert_eq!(
            names(&placed, 0).first(),
            Some(&("cli.f3d_edit_reported".to_owned(), LOCAL.to_owned())),
            "{placed:?}"
        );
    }

    #[test]
    fn a_short_entry_with_a_history_waits_for_a_node_that_will_take_it() {
        // mitcad#7329: `cli.f3d_floor_loop_design` (56 s on a node) started
        // on the machine of the runs with the nodes full and took 264 s
        // beside the next bundle's compiles; `ui-pick` stands for the check
        // script's UI entries, which did the same. mitcad#7417:
        // `cli.draft_parting_line` (8 s on a node) took 20 and 28 s there.
        let nodes = vec![node("node-a", 14, 20)];
        let floor = Entry {
            known: true,
            ..entry("cli.f3d_floor_loop_design", 2, 56.0)
        };
        let draft = Entry {
            known: true,
            ..entry("cli.draft_parting_line", 1, 8.0)
        };
        let new = entry("new", 1, 60.0);
        // mitcad#7460: 9.6 s, 20 s on the busy machine of the runs.
        let gears = Entry {
            known: true,
            ..entry("cli.script_round_trip.gears_worm", 1, 9.6)
        };
        let quick = Entry {
            known: true,
            ..entry("quick", 1, 4.0)
        };
        let mut check = ask(
            "bundle-1",
            100,
            "ctest",
            vec![floor, draft, new, gears, quick],
        );
        let mut step = ask(
            "bundle-1",
            100,
            "ui",
            parse_ui("ready\tpick\t30\t\t0\t0\n").unwrap().0,
        );
        for a in [&mut check, &mut step] {
            a.hosts = vec!["node-a".to_owned()];
        }
        check.running = (0..20)
            .map(|i| Entry {
                host: Some("node-a".to_owned()),
                ..entry(&format!("run.{i}"), 0, 60.0)
            })
            .collect();
        // This machine is calm and node-a full: a test without a history and
        // one of a few seconds start here, the four others wait for node-a.
        let placed = decide(&[check.clone(), step.clone()], &nodes);
        let mut here = names(&placed, 0);
        here.sort();
        assert_eq!(
            here,
            vec![
                ("new".to_owned(), LOCAL.to_owned()),
                ("quick".to_owned(), LOCAL.to_owned())
            ],
            "{placed:?}"
        );
        assert!(names(&placed, 1).is_empty(), "{placed:?}");
        // Once node-a has room all of them go there.
        check.running.truncate(10);
        let placed = decide(&[check.clone(), step.clone()], &nodes);
        let on_node = |name: &str| (name.to_owned(), "node-a".to_owned());
        for name in [
            "cli.f3d_floor_loop_design",
            "cli.draft_parting_line",
            "cli.script_round_trip.gears_worm",
        ] {
            assert!(names(&placed, 0).contains(&on_node(name)), "{placed:?}");
        }
        assert_eq!(names(&placed, 1), vec![on_node("pick")], "{placed:?}");
        // Without a node they run here.
        let placed = decide(&[check, step], &[]);
        assert_eq!(
            names(&placed, 1),
            vec![("pick".to_owned(), LOCAL.to_owned())]
        );
    }

    #[test]
    fn the_services_own_load_keeps_a_ui_entry_off_a_busy_machine() {
        // mitcad#7329: node-a runs its most UI entries at once, which no
        // test's end frees for certain (`cluster::drains_to`): calm here, the
        // UI entry starts here; while this machine compiles it waits for
        // node-a, though the UI step says a load of 0. A UI rerun, which
        // only this machine runs, starts all the same.
        let nodes = vec![node("node-a", 14, 20)];
        let ui = |text: &str| {
            let mut step = ask("bundle-1", 100, "ui", parse_ui(text).unwrap().0);
            step.hosts = vec!["node-a".to_owned()];
            step.rules.ui_max = 1;
            step.running = parse_ui("running\tsketch\tnode-a\t\t0\n").unwrap().1;
            step
        };
        let start = |text: &str, load: f64| {
            let mut service = Service {
                load: Some(load),
                ..Service::default()
            };
            let request = Request::from(ui(text));
            let reply = service.handle(request, &nodes, Instant::now(), &|_| true);
            reply
                .start
                .into_iter()
                .map(|g| (g.name, g.host))
                .collect::<Vec<_>>()
        };
        let pick = "ready\tpick\t30\t\t0\t0\n";
        let here = vec![("pick".to_owned(), LOCAL.to_owned())];
        assert_eq!(start(pick, 0.3), here);
        assert!(start(pick, 0.95).is_empty());
        assert_eq!(start("ready\tpick\t30\t\t1\t1\n", 0.95), here);
    }

    #[test]
    fn the_last_corpus_parts_wait_on_the_nodes_that_free_first() {
        // mitcad#5544: in bundle-dev-1064 and -1068 the corpus step's
        // `f3d.corpus_designs` parts 3, 5 and 8 (5.7 to 7.0 cores, 170 to
        // 250 s) waited past the run's node-only time while the check's
        // ctest step kept every other node busy, and each started only when
        // the part before it ended on the one node it had kept nearly free.
        // Now a node is held for each such heavy part, the one whose tests
        // end first, not the one of the running part with the most memory
        // free.
        let hybrid = |name: &str| {
            let mut n = node(name, 12, 20);
            if let Some(r) = n.reading.as_mut() {
                r.cores = 11.5;
                r.full_cores = 10.0;
                r.whole_core_from = cluster::NODE_WALL;
            }
            n
        };
        let nodes = vec![
            hybrid("node-a"),
            hybrid("node-b"),
            hybrid("node-c"),
            hybrid("node-d"),
        ];
        let hosts: Vec<String> = nodes.iter().map(|n| n.name.clone()).collect();
        let part = |name: &str, cores: f64, wall: f64| Entry {
            cores,
            ..entry(name, 3, wall)
        };
        let running =
            |host: &str, name: &str, cores: f64, memory: u64, wall: f64, ago: f64| Entry {
                host: Some(host.to_owned()),
                cores,
                ago: Some(ago),
                ..entry(name, memory, wall)
            };
        // Past its node-only time: the waiting parts are plain entries, and
        // neither is a long one.
        let mut corpus = ask(
            "bundle-1",
            100,
            "corpus",
            vec![
                part("f3d.corpus_designs.5", 7.0, 176.0),
                part("f3d.corpus_designs.3", 5.7, 170.0),
            ],
        );
        corpus.hosts = hosts.clone();
        nothing_here(&mut corpus);
        // Part 7 runs on node-a, 150 s left, the node with the most memory
        // free; node-b's tests end in 30 s, node-c's in 60 s, node-d's in
        // 270 s.
        corpus.running.push(running(
            "node-a",
            "f3d.corpus_designs.7",
            7.6,
            3,
            160.0,
            10.0,
        ));
        let mut ctest = ask(
            "bundle-1",
            100,
            "ctest",
            (0..6)
                .map(|i| entry(&format!("short.{i}"), 1, 30.0))
                .collect(),
        );
        ctest.hosts = hosts;
        nothing_here(&mut ctest);
        for (host, wall) in [("node-b", 60.0), ("node-c", 90.0), ("node-d", 300.0)] {
            for i in 0..4 {
                ctest.running.push(running(
                    host,
                    &format!("{host}.run.{i}"),
                    1.0,
                    2,
                    wall,
                    30.0,
                ));
            }
        }
        let placed = decide(&[corpus.clone(), ctest.clone()], &nodes);
        // Neither part fits a busy node now: both wait, none here.
        assert!(names(&placed, 0).is_empty(), "{placed:?}");
        // node-b and node-c are held for them: the short tests go to node-a,
        // beside part 7, and to node-d.
        let ctest_hosts: Vec<String> = names(&placed, 1).into_iter().map(|(_, h)| h).collect();
        assert!(
            ctest_hosts.iter().all(|h| h != "node-b" && h != "node-c"),
            "{placed:?}"
        );
        assert!(ctest_hosts.iter().any(|h| h == "node-a"), "{placed:?}");
        // node-b's tests have ended: part 5, the higher rank, starts there,
        // while node-c stays held for part 3.
        ctest
            .running
            .retain(|e| e.host.as_deref() != Some("node-b"));
        let placed = decide(&[corpus, ctest], &nodes);
        assert_eq!(
            names(&placed, 0),
            vec![("f3d.corpus_designs.5".to_owned(), "node-b".to_owned())],
            "{placed:?}"
        );
        assert!(
            names(&placed, 1).iter().all(|(_, h)| h != "node-c"),
            "{placed:?}"
        );
    }

    #[test]
    fn the_last_corpus_parts_hold_nodes_full_of_ui_entries() {
        // mitcad#5631: in bundle-dev-1078 to -1082 the corpus step's
        // `f3d.corpus_designs` parts 3, 5 and 8 started 290 to 630 s after
        // its other tests had ended, all once the check's UI step had no
        // entries left to place: their profiles marked them
        // timing-sensitive, so no node was held for them and none with UI
        // entries took them. Unmarked, each heavy part has a node held, the
        // one whose UI entries end first by the walls the queue placed them
        // with (the check script reports its running UI entries without
        // one).
        let hybrid = |name: &str| {
            let mut n = node(name, 12, 20);
            if let Some(r) = n.reading.as_mut() {
                r.cores = 11.5;
                r.full_cores = 10.0;
                r.whole_core_from = cluster::NODE_WALL;
            }
            n
        };
        // Seconds left of each node's UI entries.
        let left = [
            ("node-a", 200.0),
            ("node-b", 40.0),
            ("node-c", 150.0),
            ("node-d", 20.0),
            ("node-e", 90.0),
            ("node-f", 60.0),
        ];
        let nodes: Vec<NodeView> = left.iter().map(|&(name, _)| hybrid(name)).collect();
        let hosts: Vec<String> = nodes.iter().map(|n| n.name.clone()).collect();
        let part = |name: &str, cores: f64, memory: u64, wall: f64| Entry {
            cores,
            lane: true,
            ..entry(name, memory, wall)
        };
        // Past the run's node-only time: plain entries, none a long one.
        let mut corpus = ask(
            "bundle-1",
            100,
            "corpus",
            vec![
                part("f3d.corpus_designs.8", 6.1, 3, 216.0),
                part("f3d.corpus_designs.5", 6.4, 4, 181.0),
                part("f3d.corpus_designs.3", 5.1, 3, 121.0),
            ],
        );
        corpus.hosts = hosts.clone();
        nothing_here(&mut corpus);
        let mut ui = ask(
            "bundle-1",
            100,
            "ui",
            (0..20)
                .map(|i| Entry {
                    ui: true,
                    ..entry(&format!("ui-ready.{i}"), 1, 60.0)
                })
                .collect(),
        );
        ui.hosts = hosts;
        ui.rules.ui_max = 12;
        nothing_here(&mut ui);
        // Eight UI entries on each node, as the service hands them to the
        // decision: no wall from the script, the one placed with, placed 30 s
        // ago.
        for &(host, seconds) in &left {
            for i in 0..8 {
                ui.running.push(Entry {
                    ui: true,
                    host: Some(host.to_owned()),
                    ago: Some(30.0),
                    placed_wall: Some(seconds + 30.0),
                    ..entry(&format!("{host}.ui.{i}"), 1, 0.0)
                });
            }
        }
        let placed = decide(&[corpus.clone(), ui.clone()], &nodes);
        // No node takes a part now: they wait, none here.
        assert!(names(&placed, 0).is_empty(), "{placed:?}");
        // node-d, node-b and node-f, whose UI entries end first, are held:
        // the new UI entries go to the other three.
        let ui_hosts: Vec<String> = names(&placed, 1).into_iter().map(|(_, h)| h).collect();
        assert!(!ui_hosts.is_empty(), "{placed:?}");
        assert!(
            ui_hosts
                .iter()
                .all(|h| h == "node-a" || h == "node-c" || h == "node-e"),
            "{placed:?}"
        );
        // node-d's UI entries have ended: part 8, the highest rank, starts
        // there; node-b and node-f stay held for parts 5 and 3.
        let mut ended = ui.clone();
        ended
            .running
            .retain(|e| e.host.as_deref() != Some("node-d"));
        let placed = decide(&[corpus.clone(), ended], &nodes);
        assert_eq!(
            names(&placed, 0),
            vec![("f3d.corpus_designs.8".to_owned(), "node-d".to_owned())],
            "{placed:?}"
        );
        assert!(
            names(&placed, 1)
                .iter()
                .all(|(_, h)| h != "node-b" && h != "node-f"),
            "{placed:?}"
        );
        // Marked timing-sensitive, as their profiles had them: no node is
        // held, and the UI entries fill every node, node-d too.
        for e in &mut corpus.ready {
            e.sensitive = true;
        }
        let placed = decide(&[corpus, ui], &nodes);
        assert!(names(&placed, 0).is_empty(), "{placed:?}");
        assert!(
            names(&placed, 1).iter().any(|(_, h)| h == "node-d"),
            "{placed:?}"
        );
    }

    #[test]
    fn the_service_keeps_the_wall_it_placed_an_entry_with() {
        // mitcad#5631: the check script reports its running UI entries
        // without a wall (`parse_ui`); the service keeps the one it placed
        // each with (`Entry::placed_wall`, `World::frees_in`).
        let nodes = vec![node("node-a", 14, 20)];
        let mut service = Service::default();
        let now = Instant::now();
        let alive = |_: u32| true;
        let mut ui = ask(
            "bundle-1",
            100,
            "ui",
            vec![Entry {
                ui: true,
                ..entry("ui-sketch", 1, 120.0)
            }],
        );
        ui.hosts = vec!["node-a".to_owned()];
        ui.rules.ui_max = 12;
        nothing_here(&mut ui);
        let reply = service.handle(Request::from(ui.clone()), &nodes, now, &alive);
        assert_eq!(
            reply.start,
            vec![Grant {
                name: "ui-sketch".to_owned(),
                host: "node-a".to_owned()
            }]
        );
        ui.ready.clear();
        ui.running.push(Entry {
            ui: true,
            host: Some("node-a".to_owned()),
            ..entry("ui-sketch", 1, 0.0)
        });
        let later = now + Duration::from_secs(50);
        service.handle(Request::from(ui), &nodes, later, &alive);
        let (at, wall) = service.clients[0].started["ui-sketch"];
        assert_eq!(at, now);
        assert_eq!(wall, 120.0);
    }

    #[test]
    fn a_rerun_above_what_an_idle_node_gives_starts_here_at_the_first_decision() {
        // mitcad#5656: a check's last test, set to rerun alone after going
        // over its memory limit, was predicted 12.2 GiB: within a 16 GiB
        // node's cap (13.6 GiB) but above the budget an idle one gives
        // (13.3 GiB available less the 2 GiB reserve: 11.3 GiB). It waited
        // for an idle node (`cluster::here_first`) that never admitted it.
        let tenths = |gib: u64| gib * GIB / 10;
        let mut nodes = vec![node("node-a", 13, 20)];
        if let Some(reading) = &mut nodes[0].reading {
            reading.available = tenths(133);
        }
        let rerun = |name: &str, memory: u64| Entry {
            rerun: true,
            memory,
            ..entry(name, 0, 120.0)
        };
        let mut service = Service::default();
        let now = Instant::now();
        let alive = |_: u32| true;
        let mut last = ask(
            "bundle-1",
            100,
            "ctest",
            vec![rerun("big.rerun", tenths(122))],
        );
        last.hosts = vec!["node-a".to_owned()];
        let reply = service.handle(Request::from(last), &nodes, now, &alive);
        assert_eq!(
            reply.start,
            vec![Grant {
                name: "big.rerun".to_owned(),
                host: LOCAL.to_owned()
            }],
            "{reply:?}"
        );
        // A rerun within that budget still goes to the idle node, alone.
        let mut fits = ask(
            "bundle-2",
            200,
            "ctest",
            vec![rerun("fits.rerun", 11 * GIB)],
        );
        fits.hosts = vec!["node-a".to_owned()];
        let reply = service.handle(Request::from(fits), &nodes, now, &alive);
        assert_eq!(
            reply.start,
            vec![Grant {
                name: "fits.rerun".to_owned(),
                host: "node-a".to_owned()
            }],
            "{reply:?}"
        );
        // With the node busy now (its reading shows the rerun's memory in
        // use), its idle reading is kept: another rerun of 12.2 GiB starts
        // here at once rather than holding the node until it is idle.
        if let Some(reading) = &mut nodes[0].reading {
            reading.available = tenths(23);
        }
        let later = now + Duration::from_secs(5);
        let mut next = ask(
            "bundle-3",
            300,
            "ctest",
            vec![rerun("next.rerun", tenths(122))],
        );
        next.hosts = vec!["node-a".to_owned()];
        let reply = service.handle(Request::from(next), &nodes, later, &alive);
        assert_eq!(
            reply.start,
            vec![Grant {
                name: "next.rerun".to_owned(),
                host: LOCAL.to_owned()
            }],
            "{reply:?}"
        );
    }

    #[test]
    fn a_nodes_smallest_idle_reading_is_kept_for_a_while() {
        // mitcad#5656, `IdleMemory`: only readings taken while the node ran
        // no entry, the smallest of them, forgotten after `IDLE_KEPT`.
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut memory = IdleMemory::default();
        memory.note(13 * GIB, 0, at(0), 0, at(0));
        assert_eq!(memory.smallest(at(0)), Some(13 * GIB));
        // A larger idle reading does not replace it, a smaller one does.
        memory.note(14 * GIB, 0, at(10), 0, at(10));
        assert_eq!(memory.smallest(at(10)), Some(13 * GIB));
        memory.note(12 * GIB, 0, at(20), 0, at(20));
        assert_eq!(memory.smallest(at(20)), Some(12 * GIB));
        // A busy node's reading, and an idle one taken before it was last
        // seen busy, are not idle readings.
        memory.note(2 * GIB, 0, at(30), 1, at(30));
        memory.note(3 * GIB, 0, at(29), 0, at(31));
        assert_eq!(memory.smallest(at(31)), Some(12 * GIB));
        // Kept for `IDLE_KEPT` from its reading, then forgotten; the next
        // idle reading takes its place.
        let kept = 20 + IDLE_KEPT.as_secs();
        assert_eq!(memory.smallest(at(kept - 1)), Some(12 * GIB));
        assert_eq!(memory.smallest(at(kept)), None);
        memory.note(14 * GIB, 0, at(kept + 1), 0, at(kept + 1));
        assert_eq!(memory.smallest(at(kept + 1)), Some(14 * GIB));
    }

    #[test]
    fn a_long_corpus_test_past_the_node_only_time_has_a_node_held() {
        // mitcad#4897: in bundle-dev-1129, -1132, -1136 and -1157
        // `iam.corpus` (155 to 216 s, 3.2 to 3.8 cores) started 790 to
        // 1402 s into the corpus step, after every other corpus test had
        // ended. Past the run's node-only time it was a plain entry: it
        // waited for a node (`cluster::for_a_node`), but neither a long nor
        // a heavy one, so no node was held for it, and the check's short
        // tests kept every node too busy for its cores. The runner now
        // offers it as a node-only entry over the whole run
        // (`runner::node_only_long`): a node is held for it, the one whose
        // entries end first, and it starts there once they have.
        let hybrid = |name: &str| {
            let mut n = node(name, 12, 20);
            if let Some(r) = n.reading.as_mut() {
                r.cores = 11.5;
                r.full_cores = 10.0;
                r.whole_core_from = cluster::NODE_WALL;
            }
            n
        };
        let nodes = vec![hybrid("node-a"), hybrid("node-b"), hybrid("node-c")];
        let hosts: Vec<String> = nodes.iter().map(|n| n.name.clone()).collect();
        let iam = Entry {
            cores: 3.8,
            ..entry("iam.corpus", 3, 155.0)
        };
        let mut corpus = ask("bundle-1", 100, "corpus", vec![iam.clone()]);
        corpus.hosts = hosts.clone();
        nothing_here(&mut corpus);
        let mut ctest = ask(
            "bundle-1",
            100,
            "ctest",
            (0..12)
                .map(|i| entry(&format!("short.{i}"), 1, 30.0))
                .collect(),
        );
        ctest.hosts = hosts;
        nothing_here(&mut ctest);
        // Each node runs four tests of 1.5 cores: 6 of the 9 cores the CPU
        // gate lets it book for an entry of `NODE_WALL` or more, too many
        // for 3.8 more, not for a short test. node-b's end in 30 s,
        // node-c's in 90 s, node-a's in 270 s.
        for (host, wall) in [("node-a", 300.0), ("node-b", 60.0), ("node-c", 120.0)] {
            for i in 0..4 {
                ctest.running.push(Entry {
                    host: Some(host.to_owned()),
                    cores: 1.5,
                    ago: Some(30.0),
                    ..entry(&format!("{host}.run.{i}"), 2, wall)
                });
            }
        }
        // As a plain entry (the runner before this change, past its
        // node-only seconds): no node takes it now and none is held for it,
        // so the short tests go to every node, node-b too.
        let placed = decide(&[corpus.clone(), ctest.clone()], &nodes);
        assert!(names(&placed, 0).is_empty(), "{placed:?}");
        assert!(
            names(&placed, 1).iter().any(|(_, h)| h == "node-b"),
            "{placed:?}"
        );
        // As a node-only entry: it still waits, none here, but node-b, the
        // node whose tests end first, is held for it and takes no short
        // test.
        corpus.ready = vec![Entry {
            node_only: true,
            here_if_no_node: true,
            ..iam
        }];
        let placed = decide(&[corpus.clone(), ctest.clone()], &nodes);
        assert!(names(&placed, 0).is_empty(), "{placed:?}");
        let ctest_hosts: Vec<String> = names(&placed, 1).into_iter().map(|(_, h)| h).collect();
        assert!(!ctest_hosts.is_empty(), "{placed:?}");
        assert!(ctest_hosts.iter().all(|h| h != "node-b"), "{placed:?}");
        // node-b's tests have ended: it starts there.
        ctest
            .running
            .retain(|e| e.host.as_deref() != Some("node-b"));
        let placed = decide(&[corpus, ctest], &nodes);
        assert_eq!(
            names(&placed, 0),
            vec![("iam.corpus".to_owned(), "node-b".to_owned())],
            "{placed:?}"
        );
    }

    #[test]
    fn a_reading_while_a_compile_reserves_room_is_no_idle_reading() {
        // mitcad#5631: a node running no entry while the compile gate's
        // remote rustc units or distcc's jobs reserve room there reads
        // little available memory (`Reading::reserved` taken off it), for
        // seconds. Such a reading neither starts nor replaces the idle one.
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut memory = IdleMemory::default();
        memory.note(2 * GIB, 11 * GIB, at(0), 0, at(0));
        assert_eq!(memory.smallest(at(0)), None);
        memory.note(13 * GIB, 0, at(10), 0, at(10));
        assert_eq!(memory.smallest(at(10)), Some(13 * GIB));
        memory.note(GIB, 12 * GIB, at(20), 0, at(20));
        assert_eq!(memory.smallest(at(20)), Some(13 * GIB));
        // With nothing reserved a smaller idle reading still counts
        // (mitcad#5656: what the node keeps for itself).
        memory.note(12 * GIB, 0, at(30), 0, at(30));
        assert_eq!(memory.smallest(at(30)), Some(12 * GIB));
    }

    #[test]
    fn a_node_that_compiled_for_a_moment_takes_the_corpus_parts_again() {
        // mitcad#5631, bundle-dev-1157: node-106 and node-159 ran no entry
        // for 22 and 29 minutes while 1500 to 2700 waited. The compile
        // gate's remote rustc units and the distcc jobs went to them, the
        // nodes with the most memory free, and their reserved room left an
        // idle reading of about nothing; by it (`cluster::idle_cap`) no test
        // fitted the node for `IDLE_KEPT`, so it stayed empty and the next
        // units went there again. The corpus step's last parts waited for
        // the other, full nodes.
        let tenths = |gib: u64| gib * GIB / 10;
        let mut nodes = vec![node("node-a", 13, 20)];
        // A burst of units: 11.3 GiB reserved, 2 GiB left of 13.3.
        if let Some(reading) = &mut nodes[0].reading {
            reading.available = 2 * GIB;
            reading.reserved = tenths(113);
        }
        let mut service = Service::default();
        let now = Instant::now();
        let alive = |_: u32| true;
        let mut quiet = ask("bundle-1157", 100, "corpus", Vec::new());
        quiet.hosts = vec!["node-a".to_owned()];
        let reply = service.handle(Request::from(quiet), &nodes, now, &alive);
        assert!(reply.start.is_empty(), "{reply:?}");
        // A minute later the units have ended: 13.3 GiB available, nothing
        // reserved. A heavy corpus part (3.3 GiB, 6.8 cores, 232 s) and a
        // short test start on the node, not on the machine of the runs.
        if let Some(reading) = &mut nodes[0].reading {
            reading.available = tenths(133);
            reading.reserved = 0;
        }
        let part = Entry {
            memory: tenths(33),
            cores: 6.8,
            ..entry("f3d.corpus_designs.5", 0, 232.0)
        };
        let short = entry("f3d.corpus_import", 1, 3.0);
        let mut corpus = ask("bundle-1157", 100, "corpus", vec![part, short]);
        corpus.hosts = vec!["node-a".to_owned()];
        let later = now + Duration::from_secs(60);
        let reply = service.handle(Request::from(corpus), &nodes, later, &alive);
        let mut started: Vec<(String, String)> = reply
            .start
            .iter()
            .map(|g| (g.name.clone(), g.host.clone()))
            .collect();
        started.sort();
        assert_eq!(
            started,
            vec![
                ("f3d.corpus_designs.5".to_owned(), "node-a".to_owned()),
                ("f3d.corpus_import".to_owned(), "node-a".to_owned()),
            ],
            "{reply:?}"
        );
    }

    #[test]
    fn a_test_without_a_history_books_what_its_node_shows_it_busy() {
        // mitcad#7520, bundle-dev-1336: a test's first run on a node booked
        // its siblings' 4.15 cores and kept 10 busy; in a moment of its
        // serial work a UI entry of 3.8 cores started beside it. By the
        // node's readings the entry waits until the test has ended. A test
        // that books its own runs keeps its booking: the entry starts.
        for known in [false, true] {
            let mut nodes = vec![node("node-a", 14, 20)];
            let read = |nodes: &mut Vec<NodeView>, load: f64| {
                if let Some(reading) = &mut nodes[0].reading {
                    reading.load = load;
                    reading.cores = 11.5;
                    reading.full_cores = 10.0;
                    reading.whole_core_from = 75.0;
                }
            };
            read(&mut nodes, 0.0);
            let mut service = Service::default();
            let start = Instant::now();
            let at = |seconds: u64| start + Duration::from_secs(seconds);
            let alive = |_: u32| true;
            let test = Entry {
                cores: 4.15,
                known,
                ..entry("cli.ring.bent", 3, 100.0)
            };
            let mut tests = ask("bundle-1336", 100, "ctest", vec![test.clone()]);
            tests.hosts = vec!["node-a".to_owned()];
            nothing_here(&mut tests);
            let reply = service.handle(Request::from(tests.clone()), &nodes, at(0), &alive);
            assert_eq!(reply.start.len(), 1, "{reply:?}");
            tests.ready.clear();
            let idle = tests.clone();
            tests.running.push(Entry {
                host: Some("node-a".to_owned()),
                ..test
            });
            // 10 of the node's 20 threads busy, then 4 for a moment.
            for (seconds, load) in [(20, 0.5), (30, 0.5), (40, 0.5), (50, 0.5), (60, 0.2)] {
                read(&mut nodes, load);
                service.handle(Request::from(tests.clone()), &nodes, at(seconds), &alive);
            }
            let ui_entry = Entry {
                ui: true,
                cores: 3.8,
                known: true,
                ..entry("ui-render-image", 1, 53.0)
            };
            let mut ui = ask("bundle-1336", 100, "ui", vec![ui_entry]);
            ui.hosts = vec!["node-a".to_owned()];
            ui.rules.ui_max = 12;
            nothing_here(&mut ui);
            let reply = service.handle(Request::from(ui.clone()), &nodes, at(61), &alive);
            assert_eq!(reply.start.len(), usize::from(known), "{reply:?}");
            if !known {
                service.handle(Request::from(idle), &nodes, at(62), &alive);
                let reply = service.handle(Request::from(ui), &nodes, at(63), &alive);
                assert_eq!(reply.start.len(), 1, "{reply:?}");
            }
        }
    }

    #[test]
    fn the_ui_steps_entries_follow_the_gate_set_for_the_nodes() {
        // W-133: the check script's UI step names no CPU gate, so its
        // entries waited at 0.9 of a node whatever the cluster's folder set.
        // 20 one-core entries, one of them a UI entry, run on a node of 20
        // threads with most of its memory free.
        let mut nodes = vec![node("node-a", 14, 20)];
        let mut tests = ask("bundle-1", 100, "ctest", Vec::new());
        nothing_here(&mut tests);
        for i in 0..20 {
            tests.running.push(Entry {
                memory: GIB / 8,
                ui: i == 0,
                host: Some("node-a".to_owned()),
                ..entry(&format!("running.{i}"), 0, 30.0)
            });
        }
        let ui_entry = Entry {
            ui: true,
            ..entry("ui-pick", 1, 30.0)
        };
        let mut ui = ask("bundle-1", 100, "ui", vec![ui_entry]);
        ui.rules.ui_max = 12;
        nothing_here(&mut ui);
        let asks = [tests, ui];
        assert!(decide(&asks, &nodes).is_empty());
        if let Some(reading) = &mut nodes[0].reading {
            let text = "tests-per-thread 1.5\ncpu-gate 2\n";
            reading.overcommit = crate::processor::parse_shares(text).overcommit;
        }
        assert_eq!(
            names(&decide(&asks, &nodes), 1),
            vec![("ui-pick".to_owned(), "node-a".to_owned())]
        );
    }

    /// A queue on a socket of the test's own that leaves its first `silent`
    /// connections without an answer, as on a machine with no thread free,
    /// and answers from then on.
    #[cfg(unix)]
    fn busy_queue(name: &str, silent: usize) -> PathBuf {
        // Short: a Unix socket's path has a limit.
        let path =
            std::env::temp_dir().join(format!("mitcad-tq-{name}-{}.sock", std::process::id()));
        let _ = fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        std::thread::spawn(move || {
            let mut service = Service::default();
            let mut held = Vec::new();
            for stream in listener.incoming().flatten() {
                if held.len() < silent {
                    held.push(stream);
                } else {
                    answer(&stream, &mut service, &[]);
                }
            }
        });
        path
    }

    /// `PATIENCE` in short, with more tries than a test needs, so that an
    /// answer late on a busy machine only takes another one.
    #[cfg(unix)]
    const SHORT: Patience = Patience {
        connect: Duration::ZERO,
        answer: Duration::from_millis(200),
        pauses: &[Duration::from_millis(20); 20],
    };

    #[cfg(unix)]
    fn link(path: &Path, patience: Patience) -> Link {
        Link {
            path: path.to_owned(),
            check: "bundle-1".to_owned(),
            since: 100,
            client: "ctest".to_owned(),
            pid: 0,
            rules: String::new(),
            kinds: Vec::new(),
            patience,
            busy: 0,
            again: None,
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_queue_that_answers_only_at_the_third_try_is_kept() {
        let here = vec![Grant {
            name: "a".to_owned(),
            host: LOCAL.to_owned(),
        }];
        // The one-shot clients (the ping, the UI step, a step for a node).
        let path = busy_queue("third", 2);
        let ready = vec![entry("a", 1, 10.0)];
        let granted = link(&path, SHORT).ask(Vec::new(), rules(), ready.clone(), Vec::new());
        assert_eq!(granted, Ok(here.clone()));
        // A run: it gets its loop back between the tries.
        let path = busy_queue("run", 2);
        let mut run = link(&path, SHORT);
        let mut later = 0;
        let placed = loop {
            if run.waits() {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            match run.ask_now(Vec::new(), rules(), ready.clone(), Vec::new()) {
                Asked::Placed(start, _) => break start,
                Asked::Later(..) => {
                    later += 1;
                    assert!(run.again.is_some());
                }
                Asked::Gone(e) => panic!("the queue was given up: {e}"),
            }
        };
        assert_eq!(placed, here);
        assert!(later >= 2, "{later}");
        assert_eq!((run.busy, run.again), (0, None), "the next busy spell anew");
    }

    #[cfg(unix)]
    #[test]
    fn a_queue_that_is_gone_or_stays_busy_is_given_up() {
        const TWO: Patience = Patience {
            pauses: &[Duration::from_millis(20); 2],
            ..SHORT
        };
        let ready = vec![entry("a", 1, 10.0)];
        let path = busy_queue("never", usize::MAX);
        let mut run = link(&path, TWO);
        let mut asked = Vec::new();
        for _ in 0..3 {
            asked.push(run.ask_now(Vec::new(), rules(), ready.clone(), Vec::new()));
        }
        assert!(
            matches!(
                asked[..],
                [Asked::Later(..), Asked::Later(..), Asked::Gone(_)]
            ),
            "{asked:?}"
        );
        // A socket no queue listens at: given up at the first try.
        let path = path.with_extension("gone");
        let _ = fs::remove_file(&path);
        drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
        let mut run = link(&path, TWO);
        let gone = run.ask_now(Vec::new(), rules(), ready, Vec::new());
        assert!(matches!(gone, Asked::Gone(_)), "{gone:?}");
        let _ = fs::remove_file(&path);
    }
}
