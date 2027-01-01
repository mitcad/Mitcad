// SPDX-License-Identifier: MIT
//! A cluster node's processor (mitcad#4938, README.md "Cluster nodes"):
//! what it runs at full speed, in threads' worth, so that a node is booked
//! by that and not by its thread count.
//!
//! A node of 20 threads may be 6 performance cores with two threads each
//! and 8 efficiency cores. Up to about 6 busy threads each gets a
//! performance core of its own; past that, threads share a performance
//! core or run on an efficiency core, and every test there slows although
//! a booking of 20 equal cores still shows room (`ui-rvt-import-corpus` ran
//! 38 % longer beside 10.5 busy threads than beside 7). The node's capacity
//! (`Processor::capacity`) counts each core's first thread as one, each
//! further thread of a core as `Shares::second_thread`, and an efficiency
//! core as `Shares::efficiency_core` of a performance core.
//!
//! The processor is read from the node's own `/sys` (`dump` on the node,
//! the shell command `DUMP_COMMAND` over ssh) as lines `path:value`, which
//! `parse_dump` reads: the threads of each core (`core_cpus_list`, or
//! `thread_siblings_list` on older kernels) and which cores are efficiency
//! cores (`/sys/devices/cpu_atom/cpus` where the kernel names them, else
//! the cores whose `cpu_capacity`, or else whose highest clock, is below
//! `EFFICIENCY_BELOW` of the fastest). The shares come from the cluster's
//! folder (`SHARES`, `read_shares`), so that the owner sets the trade-off
//! between tests at once on a node and steady test times without a build.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// The file in the cluster's folder that sets the shares, lines
/// `second-thread 0.25` and `efficiency-core 0.5` (`#` starts a comment).
pub const SHARES: &str = "processor-shares";
/// A core whose capacity (or highest clock) is below this share of the
/// fastest core's is an efficiency core: a performance core's preferred
/// cores differ by a few per cent, an efficiency core by a third or more.
pub const EFFICIENCY_BELOW: f64 = 0.8;
/// The folder of the processor's threads in `/sys`.
const CPU_DIR: &str = "/sys/devices/system/cpu";
/// The kernel's lists of a hybrid processor's efficiency and performance
/// threads (Intel's `cpu_atom` and `cpu_core` PMUs).
const ATOM_CPUS: &str = "/sys/devices/cpu_atom/cpus";
const CORE_CPUS: &str = "/sys/devices/cpu_core/cpus";
/// The files of a thread `dump` reads, below `CPU_DIR/cpuN/`.
const THREAD_FILES: [&str; 4] = [
    "topology/core_cpus_list",
    "topology/thread_siblings_list",
    "cpu_capacity",
    "cpufreq/cpuinfo_max_freq",
];
/// The shell command that prints a node's `dump` over ssh (the queue's
/// service, whose program need not be on the nodes): `grep -H` prints each
/// file's lines as `path:value`; a file that is not there prints nothing.
pub const DUMP_COMMAND: &str = "grep -H . \
    /sys/devices/system/cpu/cpu[0-9]*/topology/core_cpus_list \
    /sys/devices/system/cpu/cpu[0-9]*/topology/thread_siblings_list \
    /sys/devices/system/cpu/cpu[0-9]*/cpu_capacity \
    /sys/devices/system/cpu/cpu[0-9]*/cpufreq/cpuinfo_max_freq \
    /sys/devices/cpu_atom/cpus /sys/devices/cpu_core/cpus 2>/dev/null; true";

/// How much a thread that is not a performance core's first counts
/// (`Processor::capacity`), each 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shares {
    /// Each further thread of a core (the second thread of a core with
    /// two).
    pub second_thread: f64,
    /// An efficiency core against a performance core.
    pub efficiency_core: f64,
    /// From which predicted wall time, in seconds, an entry that is not a
    /// UI entry keeps a whole core on a node (mitcad#4906,
    /// `schedule::whole_cores`, `schedule::Limits::whole_core_from`): the
    /// node's CPU gate then counts its whole cores while such an entry
    /// runs there. The long entries (`schedule::LONG_WALL`) keep one
    /// whatever this says.
    pub whole_core_from: f64,
    /// The tests at once and the CPU gate set for the nodes (W-133).
    pub overcommit: Overcommit,
}

/// What the cluster's folder sets for its nodes past what their processors
/// give (W-133, `SHARES`): the processor may be booked beyond what it runs
/// at full speed while a node's memory holds more tests. None each: the
/// node's own numbers hold (`cluster::node_limits`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Overcommit {
    /// The tests at once for each of a node's threads, also above 1.
    pub tests_per_thread: Option<f64>,
    /// A node's CPU gate in place of each client's `--cpu-gate`, as a share
    /// of what the node runs at full speed. Above 1 the running tests'
    /// predicted cores may be more than that, and the measured load, which
    /// is 1 at most, holds nothing back.
    pub cpu_gate: Option<f64>,
}

impl Default for Shares {
    /// A second thread adds about a quarter of a core's work, an efficiency
    /// core does about half of a performance core's: a node of 6
    /// performance cores with two threads each and 8 efficiency cores runs
    /// 11.5 threads' worth at full speed, not 20. The entries that wait for
    /// a node (`cluster::NODE_WALL`, 75 s) keep a whole core there: the
    /// fillet and flex tests of mitcad#4906, predicted at 87 to 200 s, took
    /// 1.2 to 1.3 times their calmest run's CPU time at the median beside
    /// 8 to 11 busy threads of such a node.
    fn default() -> Shares {
        Shares {
            second_thread: 0.25,
            efficiency_core: 0.5,
            whole_core_from: crate::cluster::NODE_WALL,
            overcommit: Overcommit::default(),
        }
    }
}

/// The shares the cluster's folder sets (`SHARES`), else the defaults. A
/// line that does not parse, or a share outside 0 to 1, keeps that share's
/// default.
pub fn read_shares(dir: &Path) -> Shares {
    std::fs::read_to_string(dir.join(SHARES))
        .map(|text| parse_shares(&text))
        .unwrap_or_default()
}

/// `read_shares`'s file. Its line `whole-core-from 240` (in seconds, from
/// 1 s on) sets `Shares::whole_core_from`; a value below 1 s or one that
/// does not parse keeps the default. Its lines `tests-per-thread 1.5` and
/// `cpu-gate 2` (each above 0) set `Shares::overcommit`.
pub fn parse_shares(text: &str) -> Shares {
    let mut shares = Shares::default();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or_default();
        let mut words = line.split_whitespace();
        let (Some(key), Some(value)) = (words.next(), words.next()) else {
            continue;
        };
        let Some(value) = value.parse::<f64>().ok().filter(|v| v.is_finite()) else {
            continue;
        };
        let share = (0.0..=1.0).contains(&value);
        match key {
            "second-thread" if share => shares.second_thread = value,
            "efficiency-core" if share => shares.efficiency_core = value,
            "whole-core-from" if value >= 1.0 => shares.whole_core_from = value,
            "tests-per-thread" if value > 0.0 => shares.overcommit.tests_per_thread = Some(value),
            "cpu-gate" if value > 0.0 => shares.overcommit.cpu_gate = Some(value),
            _ => {}
        }
    }
    shares
}

/// A node's processor: its threads by kind of core.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Processor {
    /// All its threads (those online).
    pub threads: usize,
    /// Its performance cores (all cores on a processor of one kind).
    pub performance_cores: usize,
    /// The further threads of its performance cores (a core's second).
    pub performance_seconds: usize,
    pub efficiency_cores: usize,
    pub efficiency_seconds: usize,
}

impl Processor {
    /// What it runs at full speed, in threads' worth: each performance
    /// core 1, each efficiency core `efficiency_core`, each further thread
    /// of a core `second_thread` of its core's.
    pub fn capacity(&self, shares: Shares) -> f64 {
        let performance =
            self.performance_cores as f64 + self.performance_seconds as f64 * shares.second_thread;
        let efficiency = (self.efficiency_cores as f64
            + self.efficiency_seconds as f64 * shares.second_thread)
            * shares.efficiency_core;
        (performance + efficiency).max(1.0)
    }

    /// What it runs with one thread on each core, in threads' worth
    /// (mitcad#4906, `schedule::whole_cores`): its capacity with no core's
    /// further thread counted. A long entry keeps a core of its own while
    /// the busy threads stay within this.
    pub fn whole_cores(&self, shares: Shares) -> f64 {
        self.capacity(Shares {
            second_thread: 0.0,
            ..shares
        })
    }

    /// Its cores, each counted once whatever its kind and threads.
    pub fn cores(&self) -> usize {
        self.performance_cores + self.efficiency_cores
    }

    /// The processor as a line reads it: `6 performance cores (12
    /// threads), 8 efficiency cores`.
    pub fn line(&self) -> String {
        let kind = |cores: usize, seconds: usize, name: &str| {
            let mut text = format!("{cores} {name} cores");
            if seconds > 0 {
                text.push_str(&format!(" ({} threads)", cores + seconds));
            }
            text
        };
        if self.efficiency_cores == 0 {
            return kind(self.performance_cores, self.performance_seconds, "equal");
        }
        format!(
            "{}, {}",
            kind(
                self.performance_cores,
                self.performance_seconds,
                "performance"
            ),
            kind(self.efficiency_cores, self.efficiency_seconds, "efficiency")
        )
    }
}

/// A list of threads as the kernel writes it (`0-5,12,14-15`); None when
/// it does not parse.
pub fn parse_list(text: &str) -> Option<Vec<usize>> {
    let mut ids = Vec::new();
    for part in text.trim().split(',').filter(|p| !p.is_empty()) {
        match part.split_once('-') {
            Some((a, b)) => {
                let (a, b) = (a.trim().parse::<usize>().ok()?, b.trim().parse().ok()?);
                if b < a {
                    return None;
                }
                ids.extend(a..=b);
            }
            None => ids.push(part.trim().parse().ok()?),
        }
    }
    Some(ids)
}

/// What the dump tells of a thread.
#[derive(Clone, Debug, Default)]
struct Thread {
    siblings: Option<Vec<usize>>,
    older_siblings: Option<Vec<usize>>,
    capacity: Option<f64>,
    clock: Option<f64>,
}

/// The thread a path below `CPU_DIR` is of, and the file's name below its
/// folder.
fn thread_file(path: &str) -> Option<(usize, &str)> {
    let rest = path.strip_prefix(CPU_DIR)?.strip_prefix("/cpu")?;
    let (id, file) = rest.split_once('/')?;
    Some((id.parse().ok()?, file))
}

/// The processor of a dump (lines `path:value`, `dump` or `DUMP_COMMAND`);
/// None when it names no thread with its core's threads.
pub fn parse_dump(text: &str) -> Option<Processor> {
    let mut threads: BTreeMap<usize, Thread> = BTreeMap::new();
    let mut atom: Option<Vec<usize>> = None;
    let mut core: Option<Vec<usize>> = None;
    for line in text.lines() {
        let Some((path, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match path {
            ATOM_CPUS => atom = parse_list(value),
            CORE_CPUS => core = parse_list(value),
            _ => {
                let Some((id, file)) = thread_file(path) else {
                    continue;
                };
                let thread = threads.entry(id).or_default();
                match file {
                    "topology/core_cpus_list" => thread.siblings = parse_list(value),
                    "topology/thread_siblings_list" => thread.older_siblings = parse_list(value),
                    "cpu_capacity" => thread.capacity = value.parse().ok(),
                    "cpufreq/cpuinfo_max_freq" => thread.clock = value.parse().ok(),
                    _ => {}
                }
            }
        }
    }
    let siblings = |t: &Thread| t.siblings.clone().or_else(|| t.older_siblings.clone());
    threads.retain(|_, t| siblings(t).is_some_and(|s| !s.is_empty()));
    if threads.is_empty() {
        return None;
    }
    let efficiency = efficiency_threads(&threads, atom.as_deref(), core.as_deref());
    // Each core once, by its lowest thread; its threads those of the dump.
    let mut cores: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (&id, thread) in &threads {
        let group = siblings(thread).unwrap_or_default();
        let first = group.iter().copied().min().unwrap_or(id);
        cores.entry(first).or_default().push(id);
    }
    let mut processor = Processor {
        threads: threads.len(),
        ..Processor::default()
    };
    for ids in cores.values() {
        let seconds = ids.len().saturating_sub(1);
        if ids.iter().any(|id| efficiency.contains(id)) {
            processor.efficiency_cores += 1;
            processor.efficiency_seconds += seconds;
        } else {
            processor.performance_cores += 1;
            processor.performance_seconds += seconds;
        }
    }
    Some(processor)
}

/// The efficiency threads: the kernel's list of them (`atom`) where it
/// names a hybrid processor (with the performance threads' list `core`
/// beside it), else those whose capacity, or else whose highest clock, is
/// below `EFFICIENCY_BELOW` of the highest (only when every thread tells
/// it).
fn efficiency_threads(
    threads: &BTreeMap<usize, Thread>,
    atom: Option<&[usize]>,
    core: Option<&[usize]>,
) -> Vec<usize> {
    if let (Some(atom), Some(_)) = (atom, core) {
        return atom.to_vec();
    }
    let below = |value: &dyn Fn(&Thread) -> Option<f64>| -> Option<Vec<usize>> {
        let values: Vec<(usize, f64)> = threads
            .iter()
            .map(|(&id, t)| value(t).filter(|v| *v > 0.0).map(|v| (id, v)))
            .collect::<Option<_>>()?;
        let highest = values.iter().map(|&(_, v)| v).fold(0.0, f64::max);
        Some(
            values
                .into_iter()
                .filter(|&(_, v)| v < highest * EFFICIENCY_BELOW)
                .map(|(id, _)| id)
                .collect(),
        )
    };
    below(&|t| t.capacity)
        .or_else(|| below(&|t| t.clock))
        .unwrap_or_default()
}

/// This machine's dump (on a node: the probe's answer, `remote::node_exec`),
/// the lines `DUMP_COMMAND` prints. Empty where `/sys` has no threads.
pub fn dump() -> String {
    let mut out = String::new();
    let Ok(entries) = std::fs::read_dir(CPU_DIR) else {
        return out;
    };
    let mut ids: Vec<usize> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            e.file_name()
                .to_str()
                .and_then(|name| name.strip_prefix("cpu"))
                .and_then(|id| id.parse().ok())
        })
        .collect();
    ids.sort_unstable();
    let mut add = |path: String| {
        if let Ok(text) = std::fs::read_to_string(&path) {
            for line in text.lines().filter(|l| !l.is_empty()) {
                out.push_str(&format!("{path}:{line}\n"));
            }
        }
    };
    for id in ids {
        for file in THREAD_FILES {
            add(format!("{CPU_DIR}/cpu{id}/{file}"));
        }
    }
    add(ATOM_CPUS.to_owned());
    add(CORE_CPUS.to_owned());
    out
}

/// This machine's processor (`dump`), None where it cannot be read.
pub fn here() -> Option<Processor> {
    parse_dump(&dump())
}

/// The machine of the run's whole cores (mitcad#4906,
/// `schedule::Limits::full_cores`) where it counts `threads` threads, each
/// as one (`whole_cores_of`).
pub fn whole_cores_here(threads: usize) -> f64 {
    whole_cores_of(here().as_ref(), threads)
}

/// The whole cores of a machine that counts each of its `threads` as one:
/// its cores, each once; 0 (its threads count) where the processor is not
/// known or was read with another thread count (a run limited to some of
/// the threads).
pub fn whole_cores_of(processor: Option<&Processor>, threads: usize) -> f64 {
    match processor {
        Some(p) if p.threads == threads && p.cores() > 0 => p.cores() as f64,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dump of `threads` threads, a line per file: each thread's core's
    /// threads (`siblings`), and its capacity and highest clock where given.
    fn dump_of(
        threads: usize,
        siblings: &dyn Fn(usize) -> String,
        capacity: &dyn Fn(usize) -> Option<u32>,
        clock: &dyn Fn(usize) -> Option<u32>,
    ) -> String {
        let mut out = String::new();
        for id in 0..threads {
            out.push_str(&format!(
                "{CPU_DIR}/cpu{id}/topology/core_cpus_list:{}\n",
                siblings(id)
            ));
            if let Some(c) = capacity(id) {
                out.push_str(&format!("{CPU_DIR}/cpu{id}/cpu_capacity:{c}\n"));
            }
            if let Some(f) = clock(id) {
                out.push_str(&format!("{CPU_DIR}/cpu{id}/cpufreq/cpuinfo_max_freq:{f}\n"));
            }
        }
        out
    }

    /// A node's processor of the cluster: 6 performance cores with two
    /// threads each (threads 0-11, a core's threads side by side) and 8
    /// efficiency cores (threads 12-19).
    fn hybrid(lists: bool) -> String {
        let siblings = |id: usize| {
            if id < 12 {
                format!("{}-{}", id / 2 * 2, id / 2 * 2 + 1)
            } else {
                id.to_string()
            }
        };
        let clock = |id: usize| Some(if id < 12 { 4_800_000 } else { 3_500_000 });
        let mut text = dump_of(20, &siblings, &|_| None, &clock);
        if lists {
            text.push_str(&format!("{ATOM_CPUS}:12-19\n{CORE_CPUS}:0-11\n"));
        }
        text
    }

    #[test]
    fn the_kernels_lists_parse() {
        assert_eq!(
            parse_list("0-3,8,10-11\n"),
            Some(vec![0, 1, 2, 3, 8, 10, 11])
        );
        assert_eq!(parse_list("5"), Some(vec![5]));
        assert_eq!(parse_list("3-1"), None);
        assert_eq!(parse_list("a"), None);
    }

    #[test]
    fn a_hybrid_node_runs_eleven_and_a_half_threads_worth() {
        // mitcad#4938: the cluster's nodes, `lscpu`: 14 cores, 2 threads a
        // core, 20 threads: 6 performance cores and 8 efficiency cores.
        let expected = Processor {
            threads: 20,
            performance_cores: 6,
            performance_seconds: 6,
            efficiency_cores: 8,
            efficiency_seconds: 0,
        };
        for lists in [true, false] {
            let p = parse_dump(&hybrid(lists)).unwrap();
            assert_eq!(p, expected, "with the kernel's lists: {lists}");
            assert!((p.capacity(Shares::default()) - 11.5).abs() < 1e-9);
        }
        // With every share 1 a node counts its threads, as before.
        let all = Shares {
            second_thread: 1.0,
            efficiency_core: 1.0,
            ..Shares::default()
        };
        assert!((expected.capacity(all) - 20.0).abs() < 1e-9);
        assert_eq!(
            expected.line(),
            "6 performance cores (12 threads), 8 efficiency cores"
        );
    }

    #[test]
    fn preferred_cores_of_one_kind_are_no_efficiency_cores() {
        // 16 cores with two threads each (thread n and n + 16 on one core);
        // the preferred cores' capacity and clock a few per cent higher.
        let siblings = |id: usize| format!("{},{}", id % 16, id % 16 + 16);
        let capacity = |id: usize| Some(if id % 16 < 2 { 1024 } else { 980 });
        let clock = |id: usize| Some(if id % 16 < 2 { 5_086_181 } else { 4_900_000 });
        let p = parse_dump(&dump_of(32, &siblings, &capacity, &clock)).unwrap();
        assert_eq!(p.performance_cores, 16);
        assert_eq!(p.performance_seconds, 16);
        assert_eq!(p.efficiency_cores, 0);
        assert!((p.capacity(Shares::default()) - 20.0).abs() < 1e-9);
        assert_eq!(p.line(), "16 equal cores (32 threads)");
    }

    #[test]
    fn efficiency_cores_by_their_capacity_where_the_kernel_tells_it() {
        // 4 big cores (capacity 1024) and 4 small ones (capacity 430), one
        // thread each, the older siblings' file only.
        let mut text = String::new();
        for id in 0..8 {
            text.push_str(&format!(
                "{CPU_DIR}/cpu{id}/topology/thread_siblings_list:{id}\n{CPU_DIR}/cpu{id}/cpu_capacity:{}\n",
                if id < 4 { 1024 } else { 430 }
            ));
        }
        let p = parse_dump(&text).unwrap();
        assert_eq!((p.performance_cores, p.efficiency_cores), (4, 4));
        assert!((p.capacity(Shares::default()) - 6.0).abs() < 1e-9);
    }

    #[test]
    fn a_dump_without_threads_tells_no_processor() {
        assert_eq!(parse_dump(""), None);
        assert_eq!(parse_dump("grep: no such file\n"), None);
        assert_eq!(
            parse_dump(&format!("{CPU_DIR}/cpu0/cpu_capacity:1024\n")),
            None
        );
    }

    #[test]
    fn the_shares_file_sets_the_trade_off() {
        let shares = parse_shares(
            "# fewer tests at once, steadier times\nsecond-thread 0.1\nefficiency-core 0.4 # small cores\n",
        );
        assert_eq!(
            shares,
            Shares {
                second_thread: 0.1,
                efficiency_core: 0.4,
                ..Shares::default()
            }
        );
        // A share outside 0 to 1 or a line that does not parse keeps the
        // default.
        assert_eq!(
            parse_shares("second-thread 2\nefficiency-core x\nother 0.3\n"),
            Shares::default()
        );
        // mitcad#4906: by default the entries that wait for a node keep a
        // whole core there; `whole-core-from 240` keeps the long entries'
        // rule only (more tests at once on a node), in seconds from 1 s.
        assert_eq!(Shares::default().whole_core_from, crate::cluster::NODE_WALL);
        assert_eq!(
            parse_shares("whole-core-from 240 # long entries only\n").whole_core_from,
            240.0
        );
        assert_eq!(
            parse_shares("whole-core-from 0.5\nwhole-core-from inf\n"),
            Shares::default()
        );
        // A share's bound does not hold for the seconds, nor theirs for a
        // share.
        let both = parse_shares("whole-core-from 120\nsecond-thread 0.5\n");
        assert_eq!((both.whole_core_from, both.second_thread), (120.0, 0.5));
        // W-133: the tests at once for each thread and the nodes' CPU gate,
        // both also above 1; without a line, or with one that is no number
        // above 0, the node's own numbers hold.
        let set = parse_shares("tests-per-thread 1.5\ncpu-gate 2 # booked twice\n").overcommit;
        assert_eq!((set.tests_per_thread, set.cpu_gate), (Some(1.5), Some(2.0)));
        assert_eq!(
            parse_shares("tests-per-thread 0\ncpu-gate -1\ncpu-gate x\n"),
            Shares::default()
        );
    }

    #[test]
    fn this_machines_dump_parses_as_the_shell_commands_would() {
        // Where `/sys` tells this machine's threads, the dump names each of
        // them once with its core.
        let text = dump();
        if let Some(p) = parse_dump(&text) {
            assert!(p.threads >= 1);
            assert_eq!(
                p.threads,
                p.performance_cores
                    + p.performance_seconds
                    + p.efficiency_cores
                    + p.efficiency_seconds
            );
        }
    }

    #[test]
    fn the_whole_cores_leave_out_the_further_threads() {
        // mitcad#4906: 16 equal cores with two threads each run 20 threads'
        // worth with every thread busy (a second thread at a quarter) and
        // 16 with one thread on each core.
        let two_threads = Processor {
            threads: 32,
            performance_cores: 16,
            performance_seconds: 16,
            ..Processor::default()
        };
        let shares = Shares::default();
        assert!((two_threads.capacity(shares) - 20.0).abs() < 1e-9);
        assert!((two_threads.whole_cores(shares) - 16.0).abs() < 1e-9);
        assert_eq!(two_threads.cores(), 16);
        // 6 performance cores with two threads each and 8 efficiency
        // cores: 11.5 and 6 + 8 x 0.5 = 10.
        let hybrid = Processor {
            threads: 20,
            performance_cores: 6,
            performance_seconds: 6,
            efficiency_cores: 8,
            efficiency_seconds: 0,
        };
        assert!((hybrid.capacity(shares) - 11.5).abs() < 1e-9);
        assert!((hybrid.whole_cores(shares) - 10.0).abs() < 1e-9);
        assert_eq!(hybrid.cores(), 14);
        // The machine of the run counts each thread as one: its whole
        // cores are its cores, where the processor was read with its
        // threads; else 0 (its threads count).
        assert_eq!(whole_cores_of(Some(&two_threads), 32), 16.0);
        assert_eq!(whole_cores_of(Some(&hybrid), 20), 14.0);
        assert_eq!(whole_cores_of(Some(&two_threads), 8), 0.0);
        assert_eq!(whole_cores_of(None, 32), 0.0);
    }
}
