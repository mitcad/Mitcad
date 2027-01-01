// SPDX-License-Identifier: MIT
//! Why a node takes no more tests while some are ready (W-164), for the
//! queue's state (`Service::state`). It only reads what a decision left
//! behind (`World` after `decide_in`): nothing here places a test, so this
//! file is not among the placement rules' sources (`RULE_SOURCES`).

use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{Closed, Entry, Place, World};
use crate::cluster::{self, Host, Movable};
use crate::schedule::{self, Candidate, Figures, Refusal};

/// How far back the seconds of each reason are counted.
const WINDOW: Duration = Duration::from_secs(600);

/// Why a node takes a waiting test not now. Of reasons that refuse equally
/// many tests the first here is the node's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Reason {
    /// It is kept free for another test (`World::reserve`, the holds in
    /// `World::drains`, or the client's own in `cluster::place`).
    Kept,
    /// A timing-sensitive test runs there, which has the node to itself.
    Beside,
    Processor,
    Memory,
    /// Its tests at once.
    Bound,
    /// Its UI entries at once, or the room of one of them.
    Ui,
    /// The waiting test is timing-sensitive: the node is not calm enough or
    /// has UI entries, or `super::SENSITIVE_NODES` nodes hold such a test.
    Timing,
    /// A test that runs alone runs there, or the waiting one must.
    Alone,
    /// A running test holds a resource lock of the waiting one.
    Lock,
    /// It would take the test but for those that this decision gave to
    /// clients that have not asked since: they are told at their next
    /// question, and nothing starts there until then.
    Promised,
    /// Its agent does not answer.
    Silent,
}

impl Reason {
    fn word(self) -> &'static str {
        match self {
            Reason::Kept => "kept",
            Reason::Beside => "beside",
            Reason::Processor => "processor",
            Reason::Memory => "memory",
            Reason::Bound => "bound",
            Reason::Ui => "ui",
            Reason::Timing => "timing",
            Reason::Alone => "alone",
            Reason::Lock => "lock",
            Reason::Promised => "promised",
            Reason::Silent => "silent",
        }
    }

    fn of(refusal: Refusal) -> Reason {
        match refusal {
            Refusal::Alone => Reason::Alone,
            Refusal::Parallel => Reason::Bound,
            Refusal::Lock => Reason::Lock,
            Refusal::Memory | Refusal::LaneReserve | Refusal::Available => Reason::Memory,
            Refusal::Cpu => Reason::Processor,
            Refusal::Sensitive => Reason::Timing,
            Refusal::Ui => Reason::Ui,
        }
    }
}

/// A node's refusal at a decision: the reason that refuses the most of the
/// waiting tests, and of those tests the one nearest to its start.
#[derive(Clone, Debug)]
pub(super) struct Refused {
    reason: Reason,
    test: String,
    /// The test the node is kept for, that runs there or that it is
    /// promised to.
    by: Option<String>,
    /// How many waiting tests it refuses for this reason.
    tests: usize,
    figures: Option<Figures>,
    /// The cores that the tests running there book.
    booked: Option<f64>,
}

impl Refused {
    pub(super) fn json(&self) -> Value {
        let mut out = json!({
            "reason": self.reason.word(),
            "test": self.test,
            "tests": self.tests,
        });
        if let Some(by) = &self.by {
            out["by"] = json!(by);
        }
        if let Some(figures) = &self.figures {
            // Bytes and counts are whole; cores have a fraction.
            let shown = |x: f64| match self.reason {
                Reason::Processor | Reason::Timing => json!((x * 100.0).round() / 100.0),
                _ => json!(x as u64),
            };
            out["used"] = shown(figures.used);
            out["needs"] = shown(figures.needs);
            out["limit"] = shown(figures.limit);
        }
        if let Some(booked) = self.booked {
            out["booked"] = json!((booked * 100.0).round() / 100.0);
        }
        out
    }
}

/// One waiting test's refusal on one node.
#[derive(Clone, Copy)]
struct Found<'w> {
    reason: Reason,
    test: &'w str,
    by: Option<&'w str>,
    figures: Option<Figures>,
    booked: Option<f64>,
}

impl Found<'_> {
    /// How far beyond the limit the test is; the least is the nearest.
    fn beyond(&self) -> f64 {
        self.figures
            .map_or(f64::MAX, |f| (f.used + f.needs) / f.limit.max(1e-9))
    }
}

/// A node as a client's entries meet it: as the plain ones do, as the one it
/// is held for does, as a UI entry with room 0 does (`World::open_node`).
struct Doors {
    plain: Result<(Host, u64), Closed>,
    held: Result<(Host, u64), Closed>,
    lonely: Result<(Host, u64), Closed>,
}

impl Doors {
    fn of(world: &World, c: usize, n: usize, lane_waiting: bool) -> Doors {
        Doors {
            plain: world.open_node(c, n, lane_waiting, false, false),
            held: world.open_node(c, n, lane_waiting, false, true),
            lonely: world.open_node(c, n, lane_waiting, true, false),
        }
    }
}

/// How a waiting entry of a client meets the nodes.
struct Waiting {
    k: usize,
    lonely: bool,
    /// The node held for it (`World::drains`).
    held_on: Option<usize>,
}

impl World<'_> {
    /// Why each node takes no more of the waiting entries after this
    /// decision; None where it takes one, or where none waits that may go
    /// there. `asker`: the client that is told its placements now; what the
    /// others got is promised to them until they ask.
    pub(super) fn refusals(&self, asker: usize) -> Vec<Option<Refused>> {
        // `decide_in` puts the entries it places behind those that ran.
        let before: usize = self.asks.iter().map(|ask| ask.running.len()).sum();
        let mut granted: Vec<Vec<bool>> = self
            .asks
            .iter()
            .map(|ask| vec![false; ask.ready.len()])
            .collect();
        let mut promised: Vec<Vec<&str>> = vec![Vec::new(); self.nodes.len()];
        for (c, e, at) in &self.running[before..] {
            let place = (0..granted[*c].len())
                .find(|&k| !granted[*c][k] && self.asks[*c].ready[k].name == e.name);
            if let Some(k) = place {
                granted[*c][k] = true;
            }
            if let Place::Node(n) = at
                && *c != asker
            {
                promised[*n].push(&e.name);
            }
        }
        // The same moment without what is only promised.
        let told = promised.iter().any(|p| !p.is_empty()).then(|| World {
            asks: self.asks,
            nodes: self.nodes,
            running: self
                .running
                .iter()
                .enumerate()
                .filter(|(i, (c, _, _))| *i < before || *c == asker)
                .map(|(_, r)| r.clone())
                .collect(),
            held: self.held,
            reserved: self.reserved.clone(),
            drains: self.drains.clone(),
            stranded: self.stranded.clone(),
        });

        let mut found: Vec<BTreeMap<Reason, (usize, Found)>> =
            vec![BTreeMap::new(); self.nodes.len()];
        let mut takes = vec![false; self.nodes.len()];
        for (c, ask) in self.asks.iter().enumerate() {
            let waiting = self.waiting_for_nodes(c, &granted[c]);
            if waiting.is_empty() {
                continue;
            }
            let lane_waiting = self.lane_waiting(c, &granted[c]);
            let kept = self.kept_by_place(c, &waiting, lane_waiting);
            for n in 0..self.nodes.len() {
                if self.uses(c, n).is_none() {
                    continue;
                }
                let doors = Doors::of(self, c, n, lane_waiting);
                let without = told
                    .as_ref()
                    .filter(|_| !promised[n].is_empty())
                    .map(|world| (world, Doors::of(world, c, n, lane_waiting)));
                for w in &waiting {
                    let keeper = kept
                        .iter()
                        .find(|&&(h, k)| h == n && k != w.k)
                        .map(|&(_, k)| ask.ready[k].name.as_str());
                    let e = &ask.ready[w.k];
                    let Some(mut refused) = self.refusal(e, w, n, &doors, keeper) else {
                        takes[n] = true;
                        continue;
                    };
                    if let Some((world, doors)) = &without
                        && world.refusal(e, w, n, doors, keeper).is_none()
                    {
                        refused = Found {
                            reason: Reason::Promised,
                            by: promised[n].first().copied(),
                            figures: None,
                            booked: None,
                            ..refused
                        };
                    }
                    found[n]
                        .entry(refused.reason)
                        .and_modify(|(count, nearest)| {
                            *count += 1;
                            if refused.beyond() < nearest.beyond() {
                                *nearest = refused;
                            }
                        })
                        .or_insert((1, refused));
                }
            }
        }

        (0..self.nodes.len())
            .map(|n| {
                if takes[n] {
                    return None;
                }
                let mut most: Option<(usize, Found)> = None;
                for &(count, nearest) in found[n].values() {
                    if most.is_none_or(|(m, _)| count > m) {
                        most = Some((count, nearest));
                    }
                }
                match most {
                    Some((tests, f)) => Some(Refused {
                        reason: f.reason,
                        test: f.test.to_owned(),
                        by: f.by.map(str::to_owned),
                        tests,
                        figures: f.figures,
                        booked: f.booked,
                    }),
                    // Nothing else waits: what is promised there has not
                    // started either.
                    None => promised[n].first().map(|name| Refused {
                        reason: Reason::Promised,
                        test: (*name).to_owned(),
                        by: None,
                        tests: promised[n].len(),
                        figures: None,
                        booked: None,
                    }),
                }
            })
            .collect()
    }

    /// The client's entries that still wait and may run on a node at all
    /// (`cluster::may_leave`, but for their memory).
    fn waiting_for_nodes(&self, c: usize, granted: &[bool]) -> Vec<Waiting> {
        let ready = &self.asks[c].ready;
        (0..ready.len())
            .filter(|&k| {
                let m = ready[k].movable();
                !granted[k] && !m.alone && !m.fixture && !m.lost
            })
            .map(|k| Waiting {
                k,
                lonely: self.lonely_on_nodes(c, &ready[k]),
                held_on: self
                    .drains
                    .iter()
                    .find(|&&(owner, j, _)| owner == c && j == k)
                    .map(|&(_, _, n)| n),
            })
            .collect()
    }

    /// The nodes that `cluster::place` keeps for one of the client's own
    /// entries, each with that entry; asked as `place_client` asks it.
    fn kept_by_place(
        &self,
        c: usize,
        waiting: &[Waiting],
        lane_waiting: bool,
    ) -> Vec<(usize, usize)> {
        let ready = &self.asks[c].ready;
        let full = self.sensitive_full();
        let offered: Vec<usize> = waiting
            .iter()
            .filter(|w| !w.lonely && w.held_on.is_none() && !(full && ready[w.k].sensitive))
            .map(|w| w.k)
            .collect();
        let candidates: Vec<Candidate> =
            offered.iter().map(|&k| ready[k].node_candidate()).collect();
        let movable: Vec<Movable> = offered.iter().map(|&k| ready[k].movable()).collect();
        let (hosts, caps) = self.node_hosts(c, lane_waiting, false);
        cluster::place_or_keep(&candidates, &movable, &hosts, &caps)
            .err()
            .unwrap_or_default()
            .into_iter()
            .map(|(h, i)| (h, offered[i]))
            .collect()
    }

    /// Why node `n` does not take the waiting entry `e`; None when it does.
    /// `keeper`: another entry of its client that `cluster::place` keeps the
    /// node for.
    fn refusal<'w>(
        &'w self,
        e: &'w Entry,
        w: &Waiting,
        n: usize,
        doors: &Doors,
        keeper: Option<&'w str>,
    ) -> Option<Found<'w>> {
        let found = |reason, by, figures| Found {
            reason,
            test: &e.name,
            by,
            figures,
            booked: None,
        };
        let door = if w.held_on == Some(n) {
            &doors.held
        } else if w.lonely {
            &doors.lonely
        } else {
            &doors.plain
        };
        let (host, cap) = match door {
            Ok((host, cap)) => (host, *cap),
            Err(Closed::Reserved(owner)) => {
                return Some(found(Reason::Kept, self.reserved_for(*owner, n), None));
            }
            Err(Closed::Held(owner, k)) => {
                let by = self.asks[*owner].ready[*k].name.as_str();
                return Some(found(Reason::Kept, Some(by), None));
            }
            Err(Closed::Timing) => {
                let by = self
                    .running
                    .iter()
                    .find(|(_, r, at)| *at == Place::Node(n) && r.sensitive)
                    .map(|(_, r, _)| r.name.as_str());
                return Some(found(Reason::Beside, by, None));
            }
            Err(Closed::Silent | Closed::Unknown) => {
                return Some(found(Reason::Silent, None, None));
            }
        };
        if keeper.is_some() {
            return Some(found(Reason::Kept, keeper, None));
        }
        if e.sensitive && self.sensitive_full() {
            return Some(found(Reason::Timing, None, None));
        }
        if e.memory > cap {
            let figures = Figures {
                used: 0.0,
                needs: e.memory as f64,
                limit: cap as f64,
            };
            return Some(found(Reason::Memory, None, Some(figures)));
        }
        let candidate = e.node_candidate();
        let refused =
            schedule::admit_node_figures(&candidate, &host.running, &host.now, &host.limits)
                .err()?;
        let reason = Reason::of(refused.why);
        Some(Found {
            booked: (reason == Reason::Processor).then_some(host.running.cores),
            ..found(reason, None, refused.figures)
        })
    }

    /// The UI entry with room 0 of client `owner` that node `n` is reserved
    /// for: the one just placed there, else the first that waits.
    fn reserved_for(&self, owner: usize, n: usize) -> Option<&str> {
        self.running
            .iter()
            .filter(|(c, e, at)| *c == owner && *at == Place::Node(n) && e.lonely())
            .map(|(_, e, _)| e)
            .next_back()
            .or_else(|| {
                self.asks[owner]
                    .ready
                    .iter()
                    .find(|e| self.lonely_on_nodes(owner, e))
            })
            .map(|e| e.name.as_str())
    }
}

/// A node's refusals over the last `WINDOW`: from when on each reason (None:
/// it refused nothing) stood, and the last one with its figures.
#[derive(Default)]
pub(super) struct Stood {
    spans: VecDeque<(Instant, Option<Reason>)>,
    last: Option<Refused>,
}

impl Stood {
    pub(super) fn note(&mut self, now: Instant, refused: Option<Refused>) {
        let reason = refused.as_ref().map(|r| r.reason);
        if self.spans.back().is_none_or(|&(_, last)| last != reason) {
            self.spans.push_back((now, reason));
        }
        // The span that reaches into the window stays.
        while self.spans.len() > 1 && now.saturating_duration_since(self.spans[1].0) >= WINDOW {
            self.spans.pop_front();
        }
        self.last = refused;
    }

    pub(super) fn last(&self) -> Option<Value> {
        self.last.as_ref().map(Refused::json)
    }

    /// The seconds of the last `WINDOW` that each reason stood, by its word.
    pub(super) fn seconds(&self, now: Instant) -> BTreeMap<&'static str, f64> {
        let mut sums: BTreeMap<&'static str, Duration> = BTreeMap::new();
        for (i, &(from, reason)) in self.spans.iter().enumerate() {
            let Some(reason) = reason else {
                continue;
            };
            let to = self.spans.get(i + 1).map_or(now, |&(at, _)| at);
            // Counted back from now, so that a start before the window is cut.
            let ago = |at: Instant| now.saturating_duration_since(at).min(WINDOW);
            *sums.entry(reason.word()).or_default() += ago(from).saturating_sub(ago(to));
        }
        sums.into_iter()
            .filter(|(_, sum)| !sum.is_zero())
            .map(|(word, sum)| (word, (sum.as_secs_f64() * 10.0).round() / 10.0))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{ask, entry, node, nothing_here};
    use super::super::{Ask, NodeView, Reading, Request, Service};
    use super::*;

    /// A client of the check whose entries wait for node-a, where `running`
    /// run; the machine of the runs takes nothing.
    fn client(check: &str, since: u64, ready: Vec<Entry>, running: Vec<Entry>) -> Ask {
        let mut a = ask(check, since, "ctest", ready);
        nothing_here(&mut a);
        a.running.extend(running.into_iter().map(|e| Entry {
            host: Some("node-a".to_owned()),
            ..e
        }));
        a
    }

    fn told(service: &mut Service, a: Ask, node: &NodeView, now: Instant) -> Value {
        let nodes = std::slice::from_ref(node);
        let reply = service.handle(Request::from(a), nodes, now, &|_| true);
        assert!(reply.start.is_empty(), "{:?}", reply.start);
        service.state(nodes, now)["nodes"][0].clone()
    }

    fn loaded(load: f64) -> NodeView {
        let mut n = node("node-a", 14, 20);
        n.reading = n.reading.map(|r| Reading { load, ..r });
        n
    }

    #[test]
    fn the_state_says_why_a_node_takes_no_more_tests() {
        let plain = || entry("waits", 1, 10.0);
        let runs = || entry("runs", 1, 10.0);
        let cores = |cores: f64, e: Entry| Entry { cores, ..e };
        let calm = loaded(0.0);
        let mut silent = calm.clone();
        silent.reading = None;
        let ui = |room: Option<usize>, e: Entry| Entry {
            ui: true,
            ui_room: room,
            ..e
        };
        let timed = |e: Entry| Entry {
            sensitive: true,
            ..e
        };
        let locked = |e: Entry| Entry {
            locks: vec!["display".to_owned()],
            ..e
        };
        let alone = Entry {
            alone: true,
            ..runs()
        };
        // (the reason, the node, what waits, what runs there, the figures or
        // the other test that the state must name)
        type Case = (&'static str, NodeView, Vec<Entry>, Vec<Entry>, Value);
        let cases: Vec<Case> = vec![
            (
                "processor",
                calm.clone(),
                // The one that needs the least is the nearest.
                vec![cores(4.0, entry("larger", 1, 10.0)), cores(2.0, plain())],
                vec![cores(17.0, runs())],
                json!({"used": 17.0, "needs": 2.0, "limit": 18.0, "booked": 17.0, "tests": 2}),
            ),
            (
                "memory",
                calm.clone(),
                vec![entry("waits", 6, 10.0)],
                vec![entry("runs", 8, 10.0)],
                json!({"used": 8_u64 << 30, "needs": 6_u64 << 30}),
            ),
            (
                // The long test finds too little memory; the short one would
                // fit, but the node is held for the long one.
                "kept",
                node("node-a", 5, 20),
                vec![entry("cli.long", 4, 650.0), plain()],
                vec![entry("runs", 4, 60.0)],
                json!({"by": "cli.long"}),
            ),
            (
                "beside",
                calm.clone(),
                vec![plain()],
                vec![timed(runs())],
                json!({"by": "runs"}),
            ),
            (
                "bound",
                node("node-a", 14, 2),
                vec![cores(0.1, plain())],
                vec![cores(0.1, runs()), cores(0.1, entry("runs.2", 1, 10.0))],
                json!({"used": 2, "needs": 1, "limit": 2}),
            ),
            (
                "ui",
                calm.clone(),
                vec![ui(None, plain())],
                vec![ui(Some(0), runs())],
                json!({"used": 1, "needs": 1, "limit": 1}),
            ),
            (
                "timing",
                loaded(0.8),
                vec![timed(plain())],
                vec![],
                json!({"used": 16.0, "limit": 14.0}),
            ),
            ("alone", calm.clone(), vec![plain()], vec![alone], json!({})),
            (
                "lock",
                calm.clone(),
                vec![locked(plain())],
                vec![locked(runs())],
                json!({}),
            ),
            ("silent", silent, vec![plain()], vec![], json!({})),
        ];
        for (reason, node, ready, running, figures) in cases {
            let a = client("bundle-1", 100, ready, running);
            let got = told(&mut Service::default(), a, &node, Instant::now());
            let refusal = &got["refusal"];
            assert_eq!(refusal["reason"], reason, "{got}");
            assert_eq!(refusal["test"], "waits", "{got}");
            for (key, value) in figures.as_object().unwrap() {
                assert_eq!(&refusal[key], value, "{reason}, {key}: {got}");
            }
        }

        // The older check's test gets the node in the newer one's decision,
        // and starts only once its own client asks.
        let mut service = Service::default();
        let now = Instant::now();
        let older = client(
            "bundle-0",
            50,
            vec![cores(17.0, entry("older", 1, 10.0))],
            vec![],
        );
        let got = told(&mut service, older, &loaded(1.0), now);
        assert_eq!(got["refusal"]["reason"], "processor", "{got}");
        let newer = client("bundle-1", 100, vec![cores(2.0, plain())], vec![]);
        let got = told(&mut service, newer, &calm, now);
        assert_eq!(got["refusal"]["reason"], "promised", "{got}");
        assert_eq!(got["refusal"]["by"], "older", "{got}");
    }

    #[test]
    fn the_seconds_of_each_reason_are_those_of_the_last_ten_minutes() {
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut service = Service::default();
        let calm = loaded(0.0);
        let wide = Entry {
            cores: 17.0,
            ..entry("runs", 1, 10.0)
        };
        let waits = |running: Entry| {
            let ready = Entry {
                cores: 2.0,
                ..entry("waits", 1, 10.0)
            };
            client("bundle-1", 100, vec![ready], vec![running])
        };
        told(&mut service, waits(wide.clone()), &calm, at(0));
        // The same reason again goes on, it does not start anew.
        told(&mut service, waits(wide), &calm, at(40));
        let timed = Entry {
            sensitive: true,
            ..entry("timed", 1, 10.0)
        };
        told(&mut service, waits(timed), &calm, at(100));
        let nodes = std::slice::from_ref(&calm);
        let seconds = |service: &Service, now: u64| {
            service.state(nodes, at(now))["nodes"][0]["refused_seconds"].clone()
        };
        assert_eq!(
            seconds(&service, 160),
            json!({"processor": 100.0, "beside": 60.0})
        );
        assert_eq!(
            seconds(&service, 650),
            json!({"processor": 50.0, "beside": 550.0})
        );
        // No test waits any more: nothing is refused, and no time is added.
        let done = Request::Done {
            check: "bundle-1".to_owned(),
            client: "ctest".to_owned(),
        };
        service.handle(done, nodes, at(660), &|_| true);
        let state = service.state(nodes, at(800));
        assert_eq!(state["nodes"][0]["refusal"], Value::Null, "{state}");
        assert_eq!(seconds(&service, 800), json!({"beside": 460.0}));
    }
}
