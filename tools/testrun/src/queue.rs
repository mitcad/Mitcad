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
//! what is left. UI entries and timing-sensitive tests never share a node,
//! and a UI entry sensitive to load runs only on the machine of the runs
//! (mitcad#2886's rules, here as rules of the queue).
//!
//! Each client runs what it is given itself (its logs, timeouts, memory
//! limits and fixtures stay its own), so a check writes the same files as
//! without the queue. A client that gets no answer schedules its own run
//! as before.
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

/// The format of the requests and answers; a client of another format
/// gets an error and schedules its own run.
pub const FORMAT: u32 = 1;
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
#[cfg(unix)]
const ASK_TIMEOUT: Duration = Duration::from_secs(5);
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
    /// cleans up a fixture, it lost its node twice, it is a rerun.
    pub fixture: bool,
    pub lost: bool,
    pub rerun: bool,
    /// Only the machine of the runs: a UI entry sensitive to load (its
    /// room below the cap, or a rerun; mitcad#2886).
    pub here: bool,
    /// A running entry's host (`LOCAL`, or a node as the client names it)
    /// and its working set now, where the client knows it.
    pub host: Option<String>,
    pub current: Option<u64>,
    /// Seconds since the queue placed it (the service's own; a node's
    /// reading does not show an entry started just before it).
    #[serde(skip)]
    pub ago: Option<f64>,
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

    pub fn movable(&self) -> Movable {
        Movable {
            alone: self.serial,
            fixture: self.fixture || self.here,
            lost: self.lost,
            rerun: self.rerun,
            memory: self.memory,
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
}

/// Which ready entries of all the clients start now, and where: the
/// clients in the order of their checks' age (the oldest first; of one
/// check its clients by name), each placed as its own run would place it
/// (`Runner::start_ready`) with every client's entries counted on each
/// host. So the older check takes what it can, and a newer one what is
/// left.
pub fn decide(asks: &[Ask], nodes: &[NodeView]) -> Vec<Placed> {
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
    };
    for (c, ask) in asks.iter().enumerate() {
        for e in &ask.running {
            let place = world.place_of(e.host.as_deref());
            world.running.push((c, e.clone(), place));
        }
    }
    let mut placed = Vec::new();
    for c in order {
        world.place_client(c, &mut placed);
    }
    placed
}

/// UI entries and timing-sensitive tests never share a node (mitcad#2886:
/// `geometry.port.0007`, a test with a time limit, got 8.5 s of CPU in
/// 12.3 s beside a dozen UI tests on a node): on a node with UI entries a
/// timing-sensitive test is refused as at its most at once, on a node with
/// a timing-sensitive test a UI entry as at the UI cap.
fn keep_apart(running: &mut Running) {
    if running.ui > 0 {
        running.sensitive = usize::MAX;
    } else if running.sensitive > 0 {
        running.ui = usize::MAX;
    }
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
    /// it or its agent tells nothing.
    fn node_host(&self, c: usize, n: usize, lane_waiting: bool) -> Option<(Host, u64)> {
        self.uses(c, n)?;
        let node = &self.nodes[n];
        let reading = node.reading?;
        let rules = &self.asks[c].rules;
        let mut running = self.running_on(c, Place::Node(n));
        keep_apart(&mut running);
        // The entries placed there since shortly before the reading are not
        // in its available memory yet.
        let fresh = (node.age + cluster::AGENT_LAG).as_secs_f64();
        let unseen: u64 = self
            .running
            .iter()
            .filter(|(_, e, at)| *at == Place::Node(n) && e.ago.is_some_and(|ago| ago < fresh))
            .map(|(_, e, _)| e.memory)
            .sum();
        let budget = cluster::node_budget(&reading, rules.node_reserve, running.memory, unseen);
        let now = Now {
            load: reading.load,
            available: Some(reading.available),
            lane_waiting,
        };
        let limits = cluster::node_limits(&rules.limits(budget, 1), budget, reading.threads);
        let cap = cluster::node_cap(reading.total, rules.node_reserve);
        Some((
            Host {
                running,
                now,
                limits,
            },
            cap,
        ))
    }

    fn node_hosts(&self, c: usize, lane_waiting: bool) -> (Vec<Option<Host>>, Vec<u64>) {
        (0..self.nodes.len())
            .map(|n| match self.node_host(c, n, lane_waiting) {
                Some((host, cap)) => (Some(host), cap),
                None => (None, 0),
            })
            .unzip()
    }

    /// The client's ready entry a node takes now (`cluster::place`).
    fn on_node(
        &self,
        c: usize,
        ready: &[usize],
        hosts: &[Option<Host>],
        caps: &[u64],
    ) -> Option<(usize, usize)> {
        let ask = &self.asks[c];
        let candidates: Vec<Candidate> = ready.iter().map(|&k| ask.ready[k].candidate()).collect();
        let movable: Vec<Movable> = ready.iter().map(|&k| ask.ready[k].movable()).collect();
        cluster::place(&candidates, &movable, hosts, caps).map(|(k, n)| (ready[k], n))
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

    /// The client's ready entry that starts on the machine of the runs, as
    /// its own run would choose it there (admission, the first claim on
    /// memory, the entries only this machine can run first, the pick); and
    /// the memory of its claimant when that waits for memory. Its own
    /// tests at once are its `max_parallel`, the other clients' entries
    /// there besides.
    fn here(
        &self,
        c: usize,
        ready: &[usize],
        lane_waiting: bool,
        nodes_first: bool,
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
        let admissible: Vec<usize> = if nodes_first {
            let movable: Vec<Movable> = admissible
                .iter()
                .map(|&k| ask.ready[ready[k]].movable())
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
    /// unless it keeps the old order), until none starts.
    fn place_client(&mut self, c: usize, placed: &mut Vec<Placed>) {
        let asks: &'a [Ask] = self.asks;
        let ask = &asks[c];
        let mut granted = vec![false; ask.ready.len()];
        let mut claim = None;
        loop {
            let ready: Vec<usize> = (0..ask.ready.len()).filter(|&k| !granted[k]).collect();
            if ready.is_empty() {
                break;
            }
            let lane_waiting = self.lane_waiting(c, &granted);
            let (hosts, caps) = self.node_hosts(c, lane_waiting);
            let usable: Vec<u64> = hosts
                .iter()
                .zip(&caps)
                .filter(|(host, _)| host.is_some())
                .map(|(_, &cap)| cap)
                .collect();
            let nodes_first = !ask.rules.local_first && !usable.is_empty();
            if nodes_first && let Some((k, n)) = self.on_node(c, &ready, &hosts, &caps) {
                self.grant(c, k, Place::Node(n), &mut granted, placed);
                continue;
            }
            let (here, waiting) = self.here(c, &ready, lane_waiting, nodes_first, &usable);
            claim = waiting;
            if let Some(k) = here {
                self.grant(c, k, Place::Local, &mut granted, placed);
                continue;
            }
            if !nodes_first
                && !usable.is_empty()
                && let Some((k, n)) = self.on_node(c, &ready, &hosts, &caps)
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

/// A client the service knows: its last question, when it asked, and when
/// each of its running entries was placed.
struct Client {
    ask: Ask,
    seen: Instant,
    started: HashMap<String, Instant>,
}

/// The queue's state between requests.
#[derive(Default)]
pub struct Service {
    clients: Vec<Client>,
}

impl Service {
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
            ..Reply::default()
        };
        match request {
            Request::Ping => reply.note = self.line(),
            Request::State => reply.state = Some(self.state(nodes)),
            Request::Done { check, client } => {
                self.clients
                    .retain(|k| !(k.ask.check == check && k.ask.client == client));
            }
            Request::Ask(ask) if ask.format != FORMAT => {
                reply.error = Some(format!(
                    "the queue speaks format {FORMAT}, the client {}",
                    ask.format
                ));
            }
            Request::Ask(ask) => reply.start = self.ask(*ask, nodes, now, alive),
        }
        reply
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
                k.ask = ask;
                k.seen = now;
                i
            }
            None => {
                self.clients.push(Client {
                    ask,
                    seen: now,
                    started: HashMap::new(),
                });
                self.clients.len() - 1
            }
        };
        let asks: Vec<Ask> = self
            .clients
            .iter()
            .map(|k| {
                let mut ask = k.ask.clone();
                for e in &mut ask.running {
                    let ago = k.started.get(&e.name).map_or(f64::MAX, |at| {
                        now.saturating_duration_since(*at).as_secs_f64()
                    });
                    e.ago = Some(ago);
                }
                ask
            })
            .collect();
        let placed = decide(&asks, nodes);
        let k = &mut self.clients[index];
        let mut grants = Vec::new();
        for p in placed.into_iter().filter(|p| p.client == index) {
            if let Some(at) = k.ask.ready.iter().position(|e| e.name == p.name) {
                let mut entry = k.ask.ready.remove(at);
                entry.host = Some(p.host.clone());
                entry.current = None;
                k.ask.running.push(entry);
            }
            k.started.insert(p.name.clone(), now);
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
    }

    /// The ping's line.
    pub fn line(&self) -> String {
        let mut checks: Vec<&str> = self.clients.iter().map(|k| k.ask.check.as_str()).collect();
        checks.sort_unstable();
        checks.dedup();
        let ready: usize = self.clients.iter().map(|k| k.ask.ready.len()).sum();
        let running: usize = self.clients.iter().map(|k| k.ask.running.len()).sum();
        format!(
            "the test queue (format {FORMAT}): {} checks, {} clients, {ready} entries waiting, {running} running",
            checks.len(),
            self.clients.len()
        )
    }

    /// The state for the dashboard (the state file): each check by age,
    /// its clients, its entries waiting (ready, not yet placed) and running,
    /// those per host, the first names waiting; each node with its entries.
    pub fn state(&self, nodes: &[NodeView]) -> Value {
        let host_name = |host: Option<&str>| -> String {
            match host {
                None | Some(LOCAL) => LOCAL.to_owned(),
                Some(host) => nodes
                    .iter()
                    .find(|n| n.name == host || n.ip == host)
                    .map_or_else(|| host.to_owned(), |n| n.name.clone()),
            }
        };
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
                json!({
                    "name": n.name,
                    "ip": n.ip,
                    "entries": entries,
                    "threads": n.reading.map(|r| r.threads),
                    "available": n.reading.map(|r| r.available),
                    "load": n.reading.map(|r| r.load),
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

/// One request and its answer; an answer with an error is an error.
#[cfg(unix)]
pub fn exchange(path: &Path, request: &Request) -> Result<Reply, String> {
    use std::os::unix::net::UnixStream;
    let stream = UnixStream::connect(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let _ = stream.set_read_timeout(Some(ASK_TIMEOUT));
    let _ = stream.set_write_timeout(Some(ASK_TIMEOUT));
    let text = serde_json::to_string(request).map_err(|e| e.to_string())?;
    (&stream)
        .write_all(format!("{text}\n").as_bytes())
        .map_err(|e| format!("cannot ask the queue: {e}"))?;
    let mut line = String::new();
    BufReader::new(&stream)
        .read_line(&mut line)
        .map_err(|e| format!("no answer from the queue: {e}"))?;
    if line.trim().is_empty() {
        return Err("the queue closed without an answer".to_owned());
    }
    let reply: Reply = serde_json::from_str(line.trim())
        .map_err(|e| format!("the queue's answer does not parse: {e}"))?;
    match reply.error.clone() {
        Some(error) => Err(error),
        None => Ok(reply),
    }
}

#[cfg(not(unix))]
pub fn exchange(_path: &Path, _request: &Request) -> Result<Reply, String> {
    Err("the test queue is not available on this platform".to_owned())
}

/// Whether the queue answers in this format; its line.
pub fn ping(path: &Path) -> Result<String, String> {
    let reply = exchange(path, &Request::Ping)?;
    if reply.format != FORMAT {
        return Err(format!(
            "the queue speaks format {}, this runner {FORMAT}",
            reply.format
        ));
    }
    Ok(reply.note)
}

/// `--queue-ping`: the queue's line, or why it does not answer.
pub fn ping_command(o: &Options) -> u8 {
    let path = socket_path(o.queue_socket.as_deref());
    match ping(&path) {
        Ok(line) => {
            println!("{line} ({})", path.display());
            0
        }
        Err(e) => {
            eprintln!("mitcad-testrun: no test queue at {}: {e}", path.display());
            NOT_ANSWERING
        }
    }
}

/// A run's side (`--queue`): its check, its client and its process.
pub struct Link {
    path: PathBuf,
    pub check: String,
    pub since: u64,
    pub client: String,
    pid: u32,
}

impl Link {
    /// The queue when it answers; `client`: the run's name within its check
    /// (the name of its output folder), `default_check` its check when the
    /// caller names none (the build tree).
    pub fn open(o: &Options, client: &str, default_check: &str) -> Result<Link, String> {
        let path = socket_path(o.queue_socket.as_deref());
        ping(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let (check, since) = identity(o, default_check);
        Ok(Link {
            path,
            check,
            since,
            client: client.to_owned(),
            pid: o.queue_pid.unwrap_or_else(std::process::id),
        })
    }

    /// The run's line on its placement.
    pub fn line(&self) -> String {
        format!(
            "Placement: through the cluster's test queue ({}), as {} of the check {} (mitcad#2906)",
            self.path.display(),
            self.client,
            self.check
        )
    }

    /// The entries to start now, and where.
    pub fn ask(
        &self,
        hosts: Vec<String>,
        rules: Rules,
        ready: Vec<Entry>,
        running: Vec<Entry>,
    ) -> Result<Vec<Grant>, String> {
        let ask = Ask {
            format: FORMAT,
            check: self.check.clone(),
            since: self.since,
            client: self.client.clone(),
            pid: self.pid,
            hosts,
            rules,
            ready,
            running,
        };
        exchange(&self.path, &Request::from(ask)).map(|reply| reply.start)
    }

    /// The run has ended.
    pub fn done(&self) {
        let _ = exchange(
            &self.path,
            &Request::Done {
                check: self.check.clone(),
                client: self.client.clone(),
            },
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

/// The check script's UI entries (`--queue-ui FILE`), a line each,
/// tab-separated: `ready NAME SECONDS ROOM HERE RERUN` (its last time, its
/// room or empty, 1 when it runs only on this machine, 1 for a rerun) and
/// `running NAME HOST ROOM RERUN` (the host as the script names it).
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
                let wall = field(2)
                    .parse::<f64>()
                    .ok()
                    .filter(|w| w.is_finite() && *w > 0.0)
                    .unwrap_or(UI_UNKNOWN_WALL);
                let mut entry = ui_entry(name, wall, room(3), flag(5));
                entry.here = flag(4);
                ready.push(entry);
            }
            "running" => {
                let mut entry = ui_entry(name, 0.0, room(3), flag(4));
                let host = field(2);
                entry.host = Some(if host.is_empty() { LOCAL } else { host }.to_owned());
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
    }
}

/// `--queue-ui FILE`: asks the queue for the check script's UI entries
/// (`parse_ui`) and prints those to start now, `NAME<TAB>HOST` a line each
/// (`local`, or the node as `--queue-host` named it); with `--queue-done`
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
        let (ready, running) = match parsed {
            Ok(entries) => entries,
            Err(e) => {
                eprintln!("mitcad-testrun: {e}");
                return 2;
            }
        };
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
            0
        }
        Err(e) => {
            eprintln!("mitcad-testrun: the test queue at {}: {e}", path.display());
            NOT_ANSWERING
        }
    }
}

/// The nodes' agents the service asks (the cluster's list read again every
/// `NODES_EVERY`; none while its switch is off).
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
        for node in listed {
            if !self.nodes.iter().any(|(n, _)| n.ip == node.ip) {
                let agent = cluster::Agent::start(node.ip.clone());
                self.nodes.push((node, agent));
            }
        }
    }

    fn views(&self, now: Instant) -> Vec<NodeView> {
        self.nodes
            .iter()
            .map(|(node, agent)| {
                let (reading, age) = match agent.reading() {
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
        if ping(&path).is_ok() {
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
    let mut service = Service::default();
    println!(
        "testrun: the test queue answers at {}; its state in {}",
        path.display(),
        state.display()
    );
    let mut written: Option<Instant> = None;
    loop {
        let now = Instant::now();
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
            write_state(&state, &service.state(&agents.views(now)));
            written = Some(now);
        }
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

    fn entry(name: &str, memory_gib: u64, wall: f64) -> Entry {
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

    fn ask(check: &str, since: u64, client: &str, ready: Vec<Entry>) -> Ask {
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
    fn node(name: &str, available: u64, threads: usize) -> NodeView {
        NodeView {
            name: name.to_owned(),
            ip: format!("10.0.0.{}", name.len()),
            reading: Some(Reading {
                total: 16 * GIB,
                available: available * GIB,
                threads,
                load: 0.0,
            }),
            age: Duration::ZERO,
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

    #[test]
    fn a_ui_entry_sensitive_to_load_runs_only_here() {
        let nodes = vec![node("node-a", 14, 20)];
        let ready = vec![
            Entry {
                ui: true,
                here: true,
                ..entry("ui-orbit", 1, 300.0)
            },
            Entry {
                ui: true,
                ..entry("ui-pick", 1, 100.0)
            },
        ];
        let placed = decide(&[ask("bundle-1", 100, "ui", ready)], &nodes);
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
        assert!(ready[1].here);
        assert_eq!(ready[1].ui_room, None);
        assert_eq!(running[0].host.as_deref(), Some("10.0.0.5"));
        assert!(parse_ui("started\tx\n").is_err());
        assert!(parse_ui("ready\t\t1\n").is_err());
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
        let state = service.state(&nodes);
        let check = &state["checks"][0];
        assert_eq!(check["check"], "bundle-1");
        assert_eq!(check["ready"], 1);
        assert_eq!(check["running"], 2);
        assert_eq!(check["hosts"]["node-a"], 1);
        assert_eq!(check["hosts"][LOCAL], 1);
        assert_eq!(check["waiting"][0], "waits");
        assert_eq!(state["nodes"][0]["entries"], 1);
    }
}
