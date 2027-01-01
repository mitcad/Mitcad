// SPDX-License-Identifier: MIT
//! The corpus tests' children (mitcad#832). A corpus test imports its files
//! in child processes, several at once (`core/tests/parallel_runs.hpp`,
//! `mitcad_run_parallel`). Each run records every file's time and peak in
//! the table `MITCAD_CORPUS_RECORD` names; the profiles keep them per test
//! (`TestProfile::files`), and the next run hands them back in the table
//! `MITCAD_CORPUS_FILES` names, so that the longest files start first.
//! With `--corpus-children` the runner also gives each corpus test with
//! such a history its children at once (`MITCAD_CORPUS_JOBS`) and their
//! memory limit (`MITCAD_CORPUS_MEMORY`) from it: a long test more, a short
//! one fewer, all of them within the cores and the memory budget
//! (`allocate`). A corpus test without file history, or with fewer files
//! than it declares (`demand_of`), keeps what its caller set
//! (tools/check-all.sh's fixed plan).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The children at once of a corpus test.
pub const JOBS: &str = "MITCAD_CORPUS_JOBS";
/// The memory a child may commit.
pub const MEMORY: &str = "MITCAD_CORPUS_MEMORY";
/// The table of the files' last times the test reads.
pub const FILES: &str = "MITCAD_CORPUS_FILES";
/// The table the test appends each child's time and peak to.
pub const RECORD: &str = "MITCAD_CORPUS_RECORD";
/// With the free budget (mitcad#872): the memory a test's children leave
/// to the rest of the machine; a child beside others starts only while
/// the memory available exceeds it by the child's expected peak.
pub const RESERVE: &str = "MITCAD_CORPUS_RESERVE";
/// The files a corpus test imports, where its ctest ENVIRONMENT gives them
/// (`MITCAD_CORPUS_COUNT=<n>`, the f3d.corpus_designs parts; mitcad#4837).
pub const COUNT: &str = "MITCAD_CORPUS_COUNT";
/// The keys of the files a dealt corpus test imports, comma-separated,
/// where its ctest ENVIRONMENT gives them (`MITCAD_CORPUS_KEYS=<key>,…`,
/// the f3d.corpus_designs parts' design ids; mitcad#4852): the runner
/// plans it by exactly those files (`dealt`).
pub const KEYS: &str = "MITCAD_CORPUS_KEYS";

/// A file not run for this long leaves its test's profile (60 days).
pub const FILE_AGE: u64 = 60 * 86_400;
/// The memory of a corpus test besides its children (its parent process).
pub const PARENT_MEMORY: u64 = 256 << 20;
/// A child's memory limit when the caller sets none.
pub const DEFAULT_CHILD_LIMIT: u64 = 1536 << 20;
/// The least memory predicted for a child.
const CHILD_FLOOR: u64 = 64 << 20;
/// The most cores a child is booked for (`child_cores`): a child's CPU
/// time per second above this is taken for a measuring error.
pub const CHILD_CORES_MAX: f64 = 8.0;

/// A file's last run in its test.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FileRun {
    /// The child's wall time, seconds.
    pub wall: f64,
    /// The child's peak memory, bytes.
    pub peak: u64,
    /// When it was recorded, seconds since the Unix epoch.
    #[serde(default)]
    pub when: u64,
    /// The child failed (a row of a run, never kept in the profiles).
    #[serde(skip)]
    pub failed: bool,
}

/// The rows a run recorded (key, seconds, peak bytes and the result,
/// tab-separated), each as recorded at `when`; malformed lines are left
/// out.
pub fn parse_record(text: &str, when: u64) -> Vec<(String, FileRun)> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.trim_end_matches('\r').split('\t');
            let key = fields.next().filter(|k| !k.is_empty())?;
            let wall: f64 = fields.next()?.trim().parse().ok()?;
            let peak: u64 = fields.next()?.trim().parse().ok()?;
            let failed = fields.next().map(str::trim) == Some("failed");
            let ok = wall.is_finite() && wall >= 0.0;
            ok.then(|| {
                let run = FileRun {
                    wall,
                    peak,
                    when,
                    failed,
                };
                (key.to_owned(), run)
            })
        })
        .collect()
}

/// Adds a run's rows to a test's files (each file's newest run replaces
/// its last) and drops the files not run for `FILE_AGE`. No rows at all
/// (`one_process`) drops every file. A failed child's row only raises a
/// file's time and peak: it may have stopped early (0.35.0-rc1's rvt
/// project check, which then got the least memory limit and left
/// elements out), so it tells nothing of what the file needs less.
pub fn merge(files: &mut BTreeMap<String, FileRun>, rows: &[(String, FileRun)], now: u64) {
    if rows.is_empty() {
        files.clear();
        return;
    }
    for (key, run) in rows {
        let mut kept = FileRun {
            failed: false,
            ..*run
        };
        if run.failed
            && let Some(last) = files.get(key)
        {
            kept.wall = kept.wall.max(last.wall);
            kept.peak = kept.peak.max(last.peak);
        }
        files.insert(key.clone(), kept);
    }
    files.retain(|_, run| now.saturating_sub(run.when) <= FILE_AGE);
}

/// Whether a corpus test's run shows that it no longer imports its files
/// in children: it passed and its children recorded nothing, although it
/// has files from runs before (f3d.corpus_designs, which checks its
/// designs one after another again since 0.32.0). Its files then go from
/// its profile (an empty `merge`), so that the next run plans it by its
/// own history (its whole time in one process) rather than by children it
/// does not start (it was planned at its longest design's 314 s and took
/// 498 s, with two children's memory, 7 GiB, held for it in the budget).
/// A run told to import one file at a time (`jobs`, mitcad#7462) says
/// nothing of it: with `JOBS` at 1 the corpus scripts import in their own
/// process, whatever they do with more, and the next run would be planned
/// without the files' times.
pub fn one_process(passed: bool, recorded: usize, known_files: usize, jobs: Option<usize>) -> bool {
    passed && recorded == 0 && known_files > 0 && jobs != Some(1)
}

/// The seconds a run's own children took together (mitcad#7462), kept with
/// the run (`Run::child_seconds`) for `child_cores`: the sum of the rows
/// they recorded, None when they are fewer than the files the test declares
/// (a run cut short: its CPU time is of more than its rows). A run that
/// recorded none imported one file after another in its own process when it
/// was told to take one at a time (`jobs`): its wall time then.
pub fn child_seconds(
    rows: &[(String, FileRun)],
    declared: Option<usize>,
    jobs: Option<usize>,
    wall: f64,
) -> Option<f64> {
    let seconds = if rows.is_empty() {
        (jobs == Some(1)).then_some(wall)?
    } else if declared.is_some_and(|count| rows.len() < count) {
        return None;
    } else {
        rows.iter().map(|(_, run)| run.wall).sum::<f64>()
    };
    (seconds.is_finite() && seconds > 0.0).then_some(seconds)
}

/// The table handed to the test (`FILES`): key, seconds and peak bytes,
/// tab-separated, a line each.
pub fn table(files: &BTreeMap<String, FileRun>) -> String {
    files
        .iter()
        .map(|(key, run)| format!("{key}\t{:.2}\t{}\n", run.wall, run.peak))
        .collect()
}

/// The files a corpus test declares in its ctest ENVIRONMENT (`COUNT`).
pub fn declared_count(environment: &[String]) -> Option<usize> {
    environment.iter().find_map(|entry| {
        entry
            .strip_prefix(COUNT)?
            .strip_prefix('=')?
            .trim()
            .parse()
            .ok()
    })
}

/// The keys of the files a corpus test names in its ctest ENVIRONMENT
/// (`KEYS`); None without them.
pub fn declared_keys(environment: &[String]) -> Option<Vec<String>> {
    environment.iter().find_map(|entry| {
        let list = entry.strip_prefix(KEYS)?.strip_prefix('=')?;
        let keys: Vec<String> = list
            .split(',')
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .map(str::to_owned)
            .collect();
        (!keys.is_empty()).then_some(keys)
    })
}

/// Each file's newest run over several tests' files (the dealt parts'
/// profiles, `dealt`).
pub fn newest<'a>(
    sets: impl IntoIterator<Item = &'a BTreeMap<String, FileRun>>,
) -> BTreeMap<String, FileRun> {
    let mut pool: BTreeMap<String, FileRun> = BTreeMap::new();
    for files in sets {
        for (key, run) in files {
            if pool.get(key).is_none_or(|kept| kept.when < run.when) {
                pool.insert(key.clone(), *run);
            }
        }
    }
    pool
}

/// A dealt corpus test's files by the keys it names (`KEYS`, mitcad#4852):
/// each key's newest run in `pool` (`newest` over the dealt parts'
/// profiles, so that a design dealt to it from another part brings its
/// run there); None unless every key has one. `current` reads a part's
/// deal from its own newest runs, which still hold its previous deal after
/// the rows have dealt the designs again, and from a run that recorded
/// fewer designs than it has, the run before it, whole: in bundle-dev-992
/// parts 3 and 6 (11 designs each) were so read with 18 and 19 files, and
/// the rows of 16.12.2026 dealt the designs anew in several bundles that
/// day. By its keys a part is planned by its deal of this run.
pub fn dealt(
    keys: &[String],
    pool: &BTreeMap<String, FileRun>,
) -> Option<BTreeMap<String, FileRun>> {
    keys.iter()
        .map(|key| pool.get(key).map(|run| (key.clone(), *run)))
        .collect()
}

/// A corpus test's demand from its files: none without any, nor while
/// they are fewer than the files it declares (mitcad#4837). A part ended
/// by its timeout recorded only the designs that finished; planned by them
/// it got as many children as it had recorded files (one with one), and
/// its other designs ran one after another. Until its history has them
/// all it keeps its caller's settings, as a test without one.
pub fn demand_of(files: &BTreeMap<String, FileRun>, declared: Option<usize>) -> Option<Demand> {
    if declared.is_some_and(|count| files.len() < count) {
        return None;
    }
    Demand::of(files)
}

/// A dealt corpus test's files now (mitcad#4852): with the files it
/// declares (`COUNT`), those of its newest runs, a whole run at a time (a
/// run's rows share their `when`), newest first, until they are at least
/// that many; without a count all of them. The f3d.corpus_designs parts
/// are dealt their designs by the rows' known-good times, which change with
/// the bundles, while a part's profile keeps every file it ever ran for
/// `FILE_AGE`: in the bundle checks of 15.12.2026 part 7 (10 designs) had
/// 54 files, nearly the whole corpus, and was planned by them at 9.9 GiB
/// and 886 s against a measured 2.7 to 3.0 GiB and 120 to 205 s. No node
/// could take that claim, so it started on the machine of the runs at about
/// 1100 s, once the check's other steps left it the memory, and ended the
/// corpus step; the other parts' walls so raised ranked them above part 1,
/// the longest. The files stay in the profile and in the table handed to
/// the test (`table`), which orders its own designs by them.
pub fn current(
    files: &BTreeMap<String, FileRun>,
    declared: Option<usize>,
) -> BTreeMap<String, FileRun> {
    let Some(count) = declared else {
        return files.clone();
    };
    let mut whens: Vec<u64> = files.values().map(|r| r.when).collect();
    whens.sort_unstable_by(|a, b| b.cmp(a));
    whens.dedup();
    let mut kept = 0;
    let mut oldest = None;
    for when in whens {
        if kept >= count {
            break;
        }
        kept += files.values().filter(|r| r.when == when).count();
        oldest = Some(when);
    }
    match oldest {
        Some(oldest) => files
            .iter()
            .filter(|(_, r)| r.when >= oldest)
            .map(|(key, r)| (key.clone(), *r))
            .collect(),
        None => BTreeMap::new(),
    }
}

/// What a corpus test with recorded files asks of the machine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Demand {
    /// The child-seconds of all its files.
    pub work: f64,
    /// Its longest file, seconds.
    pub longest: f64,
    /// Its files.
    pub files: usize,
    /// Its largest file's peak, bytes (without a margin).
    pub peak: u64,
    /// The cores one of its children keeps busy (`child_cores`, at least
    /// one; mitcad#4839).
    pub child_cores: f64,
}

impl Demand {
    /// From a test's files; None without any. Its children count one core
    /// each until `with_child_cores` says more.
    pub fn of(files: &BTreeMap<String, FileRun>) -> Option<Demand> {
        if files.is_empty() {
            return None;
        }
        Some(Demand {
            work: files.values().map(|r| r.wall).sum(),
            longest: files.values().map(|r| r.wall).fold(0.0, f64::max),
            files: files.len(),
            peak: files.values().map(|r| r.peak).max().unwrap_or(0),
            child_cores: 1.0,
        })
    }

    /// The same demand with its children's cores (`child_cores`), never
    /// below one nor above `CHILD_CORES_MAX`.
    pub fn with_child_cores(self, cores: f64) -> Demand {
        Demand {
            child_cores: clamp_child_cores(cores),
            ..self
        }
    }

    /// Its wall time with `children` at once: its work shared out, never
    /// below its longest file.
    pub fn wall(&self, children: usize) -> f64 {
        self.longest.max(self.work / children.max(1) as f64)
    }

    /// A child's predicted memory: the largest peak times the margin.
    pub fn child_memory(&self, margin: f64) -> u64 {
        ((self.peak as f64 * margin) as u64).max(CHILD_FLOOR)
    }

    /// A child's memory limit: the largest peak times the factor, never
    /// below the caller's limit (`MEMORY`, else `DEFAULT_CHILD_LIMIT`),
    /// which held the children before they had a history, nor above the
    /// ceiling. The limit is on committed memory (RLIMIT_DATA), which
    /// exceeds the resident peak by the threads' stacks and the
    /// allocators' reserves, hence the factor.
    pub fn child_limit(&self, factor: f64, floor: u64, ceiling: u64) -> u64 {
        let measured = (self.peak as f64 * factor.max(1.0)) as u64;
        measured.max(floor).min(ceiling.max(floor))
    }
}

/// The cores and the memory the planned corpus tests share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    pub cores: usize,
    pub memory: u64,
}

/// The cores one child of a corpus test keeps busy, from its history
/// (mitcad#4839): the p90 over its measured runs of the run's CPU time
/// (its whole process tree) over its files' child-seconds (`Demand::work`,
/// each file's last wall time), at least one core and at most
/// `CHILD_CORES_MAX`; one core without files or measured runs. The plan
/// counted one core a child, but an import child runs several threads: in
/// the bundle checks of 14.12.2026 the f3d designs' children kept 3.5 cores
/// busy, the dwg corpus's 3.1 and the iam and ipt corpora's 1.5 to 1.7, so
/// those tests booked a third to two thirds of what they took, and four of
/// them filled the node of `cli.taper_many_edges_reported` (one core,
/// 500 s alone) with 12 to 14 busy threads: it took 575 to 659 s.
///
/// Each run by its own children's seconds (`child_seconds`, mitcad#7462);
/// the files' last times stand in for them only while no run has its own.
/// They are the newest run's files, and a dealt part's older runs had
/// others: with bundles of two deals of the designs in turn,
/// f3d.corpus_designs.10's runs of one deal (140 to 180 s of CPU time) were
/// divided by the seconds of the other's light designs, and read as 7 to 8
/// cores a child. No node had room for two such children, so its designs
/// ran one after another, 38 to 46 s instead of 25 s.
pub fn child_cores(runs: &[crate::profile::Run], files: &BTreeMap<String, FileRun>) -> f64 {
    let measured = || {
        runs.iter()
            .filter(|r| r.result.measured() && r.cpu > 0.0 && r.wall > 0.0)
    };
    let own: Vec<f64> = measured()
        .filter_map(|r| r.child_seconds.filter(|&s| s > 0.0).map(|s| r.cpu / s))
        .collect();
    if let Some(cores) = crate::profile::p90(&own) {
        return clamp_child_cores(cores);
    }
    let work: f64 = files.values().map(|r| r.wall).sum();
    if !work.is_finite() || work <= 0.0 {
        return 1.0;
    }
    let per_child: Vec<f64> = measured().map(|r| r.cpu / work).collect();
    crate::profile::p90(&per_child).map_or(1.0, clamp_child_cores)
}

fn clamp_child_cores(cores: f64) -> f64 {
    if cores.is_finite() {
        cores.clamp(1.0, CHILD_CORES_MAX)
    } else {
        1.0
    }
}

/// Each test's children at once. Every test starts with two (one with a
/// single file); then a child at a time goes to the test that would end
/// last (its predicted wall time), as long as one more shortens it (it has
/// more files than children and its work shared out is longer than its
/// longest file), the children together stay within the cores (each child
/// its test's `child_cores`, mitcad#4839) and the tests' predicted memory
/// (`PARENT_MEMORY` and `child_memory` for each child) within the memory.
/// So a long test gets more children, a short one fewer, and they end at
/// about the same time.
pub fn allocate(demands: &[Demand], child_memory: &[u64], room: Room) -> Vec<usize> {
    let mut children: Vec<usize> = demands.iter().map(|d| d.files.clamp(1, 2)).collect();
    let mut cores: f64 = demands
        .iter()
        .zip(&children)
        .map(|(d, &n)| n as f64 * d.child_cores)
        .sum();
    let mut memory: u64 = child_memory
        .iter()
        .zip(&children)
        .map(|(m, n)| PARENT_MEMORY + *n as u64 * *m)
        .sum();
    let room_cores = room.cores as f64 + 1e-9;
    while cores < room_cores {
        // The test that would end last among those one more child shortens.
        let mut next: Option<usize> = None;
        for (i, d) in demands.iter().enumerate() {
            let n = children[i];
            let helps = n < d.files && d.wall(n + 1) < d.wall(n);
            if !helps
                || memory + child_memory[i] > room.memory
                || cores + d.child_cores > room_cores
            {
                continue;
            }
            if next.is_none_or(|j| d.wall(n) >= demands[j].wall(children[j])) {
                next = Some(i);
            }
        }
        let Some(i) = next else {
            break;
        };
        children[i] += 1;
        cores += demands[i].child_cores;
        memory += child_memory[i];
    }
    children
}

/// A test's files' peaks, the largest first (`children_memory`).
pub fn peaks(files: &BTreeMap<String, FileRun>) -> Vec<u64> {
    let mut peaks: Vec<u64> = files.values().map(|r| r.peak).collect();
    peaks.sort_unstable_by(|a, b| b.cmp(a));
    peaks
}

/// A test's predicted memory with `children` at once (mitcad#4852): its
/// parent (`PARENT_MEMORY`) and the `children` largest of its files' peaks
/// (`peaks`, the largest first), each times the margin and at least
/// `CHILD_FLOOR`. Its children at once import different files, so they
/// never all take its largest file's peak: f3d.corpus_designs.1, a file of
/// 3.2 GiB and one of 0.2 GiB in two children, was predicted at two times
/// the largest, 8.3 GiB, against a measured 3.0 to 3.3 GiB, and no node
/// gave that room in a check (`--node-only`). At least one child.
pub fn children_memory(peaks: &[u64], children: usize, margin: f64) -> u64 {
    peaks
        .iter()
        .take(children.max(1))
        .fold(PARENT_MEMORY, |sum, &peak| {
            sum.saturating_add(((peak as f64 * margin) as u64).max(CHILD_FLOOR))
        })
}

/// A planned test's children within one host's room (mitcad#4802): a run
/// whose corpus tests wait for nodes (`--node-only`) plans them on the
/// machine of the runs, whose room is larger than a node's; a test planned
/// past the smallest node's threads (each child `child_cores` of them,
/// mitcad#4839) or memory (`children_memory` of its files' `peaks` with the
/// `margin`, mitcad#4852) would fit no node and wait in vain. At least one
/// child.
pub fn fit_children(
    children: usize,
    peaks: &[u64],
    margin: f64,
    child_cores: f64,
    room: Room,
) -> usize {
    let per_child = clamp_child_cores(child_cores);
    let by_cores = ((room.cores as f64 + 1e-9) / per_child).floor() as usize;
    let mut n = children.min(by_cores).max(1);
    while n > 1 && children_memory(peaks, n, margin) > room.memory {
        n -= 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1 << 20;
    const GIB: u64 = 1 << 30;

    #[test]
    fn children_fit_one_node() {
        // A node of 20 threads and 12 GiB for tests: 8 children of 2 GiB
        // are cut to what its memory takes beside the parent, 5.
        let node = Room {
            cores: 20,
            memory: 12 * GIB,
        };
        assert_eq!(fit_children(8, &[2 * GIB; 8], 1.0, 1.0, node), 5);
        // Within it: unchanged; past its threads: its threads.
        assert_eq!(fit_children(3, &[2 * GIB; 3], 1.0, 1.0, node), 3);
        let small = Room {
            cores: 4,
            memory: 64 * GIB,
        };
        assert_eq!(fit_children(12, &[512 * MIB; 12], 1.0, 1.0, small), 4);
        // Never below one child, even when one does not fit.
        assert_eq!(fit_children(4, &[20 * GIB; 4], 1.0, 1.0, node), 1);
        // Children of one large and several small files: the large one
        // counts once (mitcad#4852), so all 4 fit where 4 times the
        // largest would leave 2.
        let mixed = [5 * GIB, GIB / 2, GIB / 2, GIB / 2];
        assert_eq!(fit_children(4, &mixed, 1.0, 1.0, node), 4);
    }

    #[test]
    fn children_take_their_largest_files_peaks_not_the_largest_each_time() {
        // mitcad#4852: f3d.corpus_designs.1's two files, peaks of 3281 and
        // 182 MiB, in two children with the margin of 1.25: its parent and
        // 4101 + 227 MiB, 4585 MiB, where two times the largest gave the
        // 8458 MiB no node had room for.
        let mut files = BTreeMap::new();
        for (key, peak) in [("small", 182 * MIB), ("large", 3281 * MIB)] {
            files.insert(
                key.to_owned(),
                FileRun {
                    wall: 1.0,
                    peak,
                    ..FileRun::default()
                },
            );
        }
        let peaks = peaks(&files);
        assert_eq!(peaks, [3281 * MIB, 182 * MIB]);
        let two = children_memory(&peaks, 2, 1.25);
        assert_eq!(two.div_ceil(MIB), 256 + 4101 + 228);
        assert!(two < 4600 * MIB);
        // One child: the largest only; more children than files count
        // each file once; a tiny file at least the floor.
        assert_eq!(children_memory(&peaks, 1, 1.0), PARENT_MEMORY + 3281 * MIB);
        assert_eq!(children_memory(&peaks, 5, 1.0), PARENT_MEMORY + 3463 * MIB);
        assert_eq!(children_memory(&[MIB], 1, 1.0), PARENT_MEMORY + CHILD_FLOOR);
        // No files: the parent alone.
        assert_eq!(children_memory(&[], 3, 1.25), PARENT_MEMORY);
    }

    #[test]
    fn children_of_several_cores_fit_one_node_by_their_cores() {
        // mitcad#4839: children of 3.5 cores each on a node of 20 threads:
        // five of them (17.5 cores), not twelve.
        let node = Room {
            cores: 20,
            memory: 64 * GIB,
        };
        assert_eq!(fit_children(12, &[MIB; 12], 1.0, 3.5, node), 5);
        // Exactly the threads: 4 children of 5 cores.
        assert_eq!(fit_children(12, &[MIB; 12], 1.0, 5.0, node), 4);
        // Less than a core counts as one; more than the node still one.
        assert_eq!(fit_children(30, &[MIB; 30], 1.0, 0.4, node), 20);
        assert_eq!(fit_children(3, &[MIB; 3], 1.0, 40.0, node), 2);
        let tiny = Room {
            cores: 4,
            memory: 64 * GIB,
        };
        assert_eq!(fit_children(3, &[MIB; 3], 1.0, CHILD_CORES_MAX, tiny), 1);
    }

    fn run(result: crate::profile::ResultKind, wall: f64, cpu: f64) -> crate::profile::Run {
        crate::profile::Run {
            when: 0,
            result,
            wall,
            cpu,
            peak: 0,
            load: 0.0,
            limit: None,
            beside: None,
            child_seconds: None,
            rerun_of: None,
            waited: None,
        }
    }

    #[test]
    fn a_parts_runs_of_another_deal_do_not_raise_its_childs_cores() {
        use crate::profile::ResultKind::Passed;
        // mitcad#7462: f3d.corpus_designs.10's runs in checks of two deals
        // in turn, about 3 cores a child in each; its newest run is of the
        // light deal, 15 s of designs.
        let of = |cpu: f64, seconds: f64| crate::profile::Run {
            child_seconds: Some(seconds),
            ..run(Passed, 30.0, cpu)
        };
        let mut runs = vec![of(155.6, 52.0), of(183.0, 60.0), of(45.7, 15.0)];
        let row = |key: &str, wall: f64| {
            let file = FileRun {
                wall,
                peak: MIB,
                ..FileRun::default()
            };
            (key.to_owned(), file)
        };
        let light = [row("a", 10.0), row("b", 5.0)];
        let files: BTreeMap<String, FileRun> = light.iter().cloned().collect();
        let cores = child_cores(&runs, &files);
        assert!((cores - 3.05).abs() < 0.05, "{cores}");
        // Two children fit a node of 8 threads; by the light deal's seconds
        // they were 8 cores each, one at a time.
        let node = Room {
            cores: 8,
            memory: 64 * GIB,
        };
        assert_eq!(fit_children(2, &[MIB; 5], 1.0, cores, node), 2);
        // A run without its own seconds beside them does not count.
        runs.push(run(Passed, 30.0, 183.0));
        assert!(child_cores(&runs, &files) < 3.1);

        // What a run keeps: its rows' seconds, none when it was cut short;
        // told to take one file at a time and without rows, its wall time.
        assert_eq!(child_seconds(&light, Some(2), Some(2), 11.0), Some(15.0));
        assert_eq!(child_seconds(&light, Some(5), Some(2), 11.0), None);
        assert_eq!(child_seconds(&[], Some(5), Some(1), 38.3), Some(38.3));
        assert_eq!(child_seconds(&[], Some(5), Some(2), 38.3), None);
        assert_eq!(child_seconds(&[], None, None, 38.3), None);
    }

    #[test]
    fn a_childs_cores_come_from_the_runs_cpu_over_the_files_seconds() {
        use crate::profile::ResultKind::{NotRun, Passed, Timeout};
        let mut files = BTreeMap::new();
        for (key, wall) in [("a", 120.0), ("b", 80.0)] {
            files.insert(
                key.to_owned(),
                FileRun {
                    wall,
                    peak: MIB,
                    ..FileRun::default()
                },
            );
        }
        // 200 child-seconds: 700 s of CPU is 3.5 cores a child (the f3d
        // designs' children on 14.12.2026), 300 s is 1.5.
        let runs = [run(Passed, 230.0, 700.0), run(Passed, 240.0, 690.0)];
        assert!((child_cores(&runs, &files) - 3.5).abs() < 0.01);
        let runs = [run(Passed, 150.0, 300.0)];
        assert!((child_cores(&runs, &files) - 1.5).abs() < 1e-9);
        // The p90: one light run (a timeout whose children were not
        // measured) does not lower it; a run that did not start counts
        // nothing.
        let runs = [
            run(Passed, 230.0, 700.0),
            run(Timeout, 302.0, 1.0),
            run(NotRun, 0.0, 0.0),
        ];
        assert!(child_cores(&runs, &files) > 3.0);
        // Children of less than a core count one; no history, no files or
        // an absurd measurement count one or at most CHILD_CORES_MAX.
        assert_eq!(child_cores(&[run(Passed, 300.0, 60.0)], &files), 1.0);
        assert_eq!(child_cores(&[], &files), 1.0);
        assert_eq!(child_cores(&runs, &BTreeMap::new()), 1.0);
        assert_eq!(
            child_cores(&[run(Passed, 10.0, 1.0e6)], &files),
            CHILD_CORES_MAX
        );
        // A demand takes them within the same bounds.
        let d = Demand::of(&files).unwrap();
        assert_eq!(d.child_cores, 1.0);
        assert_eq!(d.with_child_cores(3.5).child_cores, 3.5);
        assert_eq!(d.with_child_cores(0.2).child_cores, 1.0);
        assert_eq!(d.with_child_cores(f64::NAN).child_cores, 1.0);
        assert_eq!(d.with_child_cores(100.0).child_cores, CHILD_CORES_MAX);
    }

    #[test]
    fn children_of_several_cores_share_the_cores_by_their_cores() {
        // mitcad#4839: a test whose children keep 3.5 cores busy gets
        // fewer of them in 16 cores than one of a core a child.
        let heavy = demand(1000.0, 1.0, 100, MIB).with_child_cores(3.5);
        let room = Room {
            cores: 16,
            memory: 64 * GIB,
        };
        // 4 children are 14 cores; a fifth would be 17.5.
        assert_eq!(allocate(&[heavy], &[MIB], room), [4]);
        // Beside a test of one core a child, both get children and
        // together they stay within the 16 cores (3 heavy and 5 light).
        let light = demand(1000.0, 1.0, 100, MIB);
        let n = allocate(&[heavy, light], &[MIB, MIB], room);
        assert_eq!(n, [3, 5]);
        assert!(n[0] as f64 * 3.5 + n[1] as f64 <= 16.0, "{n:?}");
        // The first two children each test starts with are kept, even
        // past the cores.
        let tight = Room {
            cores: 4,
            memory: 64 * GIB,
        };
        assert_eq!(allocate(&[heavy], &[MIB], tight), [2]);
    }

    fn demand(work: f64, longest: f64, files: usize, peak: u64) -> Demand {
        Demand {
            work,
            longest,
            files,
            peak,
            child_cores: 1.0,
        }
    }

    #[test]
    fn records_parse_merge_and_go_back_as_a_table() {
        let text =
            "a.f3d\t12.50\t1048576\tok\nmalformed\nb\tsoon\t1\tok\nc/d e.ipt\t3\t2\tfailed\r\n";
        let rows = parse_record(text, 1000);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].0, "a.f3d");
        assert_eq!(
            rows[0].1,
            FileRun {
                wall: 12.5,
                peak: MIB,
                when: 1000,
                ..FileRun::default()
            }
        );
        assert_eq!(rows[1].0, "c/d e.ipt");
        let mut files = BTreeMap::new();
        files.insert(
            "old".to_owned(),
            FileRun {
                wall: 1.0,
                peak: 1,
                when: 1,
                ..FileRun::default()
            },
        );
        files.insert(
            "a.f3d".to_owned(),
            FileRun {
                wall: 99.0,
                peak: 1,
                when: 900,
                ..FileRun::default()
            },
        );
        merge(&mut files, &rows, 1000 + FILE_AGE);
        // The newest run replaces the last; a file not run for 60 days goes.
        assert_eq!(files.len(), 2);
        assert_eq!(files["a.f3d"].wall, 12.5);
        assert!(!files.contains_key("old"));
        assert_eq!(table(&files), "a.f3d\t12.50\t1048576\nc/d e.ipt\t3.00\t2\n");
        // A failed child of a known file only raises its time and peak
        // (0.35.0-rc1: a child that stopped at once lowered the next
        // limit); a failed row of a new file is kept as it is.
        let failed = parse_record("a.f3d\t1.00\t5\tfailed\nc/d e.ipt\t4\t9\tfailed\n", 1500);
        assert!(failed.iter().all(|(_, run)| run.failed));
        merge(&mut files, &failed, 1500 + FILE_AGE);
        assert_eq!((files["a.f3d"].wall, files["a.f3d"].peak), (12.5, MIB));
        assert_eq!((files["c/d e.ipt"].wall, files["c/d e.ipt"].peak), (4.0, 9));
        assert!(files.values().all(|run| !run.failed && run.when == 1500));
        // A test that passed without its children recording anything runs
        // in one process now: its files go.
        assert!(one_process(true, 0, 2, Some(2)));
        assert!(one_process(true, 0, 2, None));
        assert!(!one_process(false, 0, 2, None));
        assert!(!one_process(true, 1, 2, None));
        assert!(!one_process(true, 0, 0, None));
        // Told to take one file at a time, it says nothing (mitcad#7462).
        assert!(!one_process(true, 0, 2, Some(1)));
        merge(&mut files, &[], 2000);
        assert!(files.is_empty());
    }

    #[test]
    fn a_declared_count_waits_for_every_file() {
        let environment = vec![
            "OTHER=1".to_owned(),
            "MITCAD_CORPUS_COUNTS=7".to_owned(),
            "MITCAD_CORPUS_COUNT=3".to_owned(),
        ];
        assert_eq!(declared_count(&environment), Some(3));
        assert_eq!(declared_count(&[]), None);
        assert_eq!(declared_count(&["MITCAD_CORPUS_COUNT=x".to_owned()]), None);
        let mut files = BTreeMap::new();
        for key in ["a", "b"] {
            files.insert(
                key.to_owned(),
                FileRun {
                    wall: 30.0,
                    peak: GIB,
                    when: 0,
                    ..FileRun::default()
                },
            );
        }
        // Two of three designs recorded (a part cut short): not planned.
        assert_eq!(demand_of(&files, Some(3)), None);
        assert_eq!(demand_of(&files, Some(2)), Demand::of(&files));
        assert_eq!(demand_of(&files, None), Demand::of(&files));
        assert_eq!(demand_of(&BTreeMap::new(), Some(0)), None);
    }

    #[test]
    fn a_dealt_part_is_planned_by_its_newest_runs_files_not_its_old_deals() {
        let run = |wall: f64, peak_mib: u64, when: u64| FileRun {
            wall,
            peak: peak_mib * MIB,
            when,
            ..FileRun::default()
        };
        // A part of 3 designs: its last run (when 300) ran "a", "b" and
        // "c"; older deals gave it "x" (5 GiB, 180 s) and "y" at 100 and
        // 200, which other parts run now.
        let mut files = BTreeMap::new();
        files.insert("x".to_owned(), run(180.0, 5111, 100));
        files.insert("y".to_owned(), run(150.0, 1410, 200));
        files.insert("a".to_owned(), run(95.0, 2612, 300));
        files.insert("b".to_owned(), run(57.0, 2418, 300));
        files.insert("c".to_owned(), run(10.0, 1103, 300));
        let now = current(&files, Some(3));
        assert_eq!(now.keys().collect::<Vec<_>>(), ["a", "b", "c"]);
        // Planned by them: 162 s of work, its largest peak 2.6 GiB, two
        // children 256 MiB + 1.25 x (2612 + 2418) MiB, not 1.25 x (5111 +
        // 2612) MiB, which no node's budget held.
        let demand = demand_of(&now, Some(3)).unwrap();
        assert_eq!(
            (demand.work, demand.longest, demand.files),
            (162.0, 95.0, 3)
        );
        assert_eq!(demand.peak, 2612 * MIB);
        assert_eq!(
            children_memory(&peaks(&now), 2, 1.25),
            PARENT_MEMORY + ((2612 + 2418) * MIB) * 5 / 4
        );
        // A newest run cut short (one design, when 400) takes the run
        // before it too, whole: the count is reached by runs, not files.
        files.insert("a".to_owned(), run(97.0, 2600, 400));
        let now = current(&files, Some(3));
        assert_eq!(now.keys().collect::<Vec<_>>(), ["a", "b", "c"]);
        // A run with more rows than designs (a design's second key) is
        // still one run; fewer files than the count keep every run, and
        // demand_of then waits for the rest as before.
        assert_eq!(current(&files, Some(1)).len(), 1);
        assert_eq!(current(&files, Some(2)).len(), 3);
        assert_eq!(current(&files, Some(9)).len(), 5);
        assert_eq!(demand_of(&current(&files, Some(9)), Some(9)), None);
        // Without a declared count (a corpus not dealt) every file counts;
        // a count of none takes none.
        assert_eq!(current(&files, None), files);
        assert!(current(&files, Some(0)).is_empty());
    }

    #[test]
    fn a_dealt_part_is_planned_by_the_designs_it_names() {
        let run = |wall: f64, peak_mib: u64, when: u64| FileRun {
            wall,
            peak: peak_mib * MIB,
            when,
            ..FileRun::default()
        };
        let environment =
            |entries: &[&str]| -> Vec<String> { entries.iter().map(|e| (*e).to_owned()).collect() };
        assert_eq!(
            declared_keys(&environment(&[
                "MITCAD_CORPUS_COUNT=2",
                "MITCAD_CORPUS_KEYS=0e1d, bd35,"
            ])),
            Some(vec!["0e1d".to_owned(), "bd35".to_owned()])
        );
        assert_eq!(
            declared_keys(&environment(&["MITCAD_CORPUS_COUNT=2"])),
            None
        );
        assert_eq!(declared_keys(&environment(&["MITCAD_CORPUS_KEYS="])), None);
        // Part 1 ran "long" with "a" and "b" (when 300); the rows then
        // dealt it "long" and "short", which part 2 ran last (when 310) and
        // part 2 "a" and "b". Part 1's own newest run still names "a" and
        // "b"; by its keys it is "long" and "short", "short" from part 2.
        let mut one = BTreeMap::new();
        one.insert("long".to_owned(), run(380.0, 3200, 300));
        one.insert("a".to_owned(), run(120.0, 1400, 300));
        one.insert("b".to_owned(), run(110.0, 1300, 300));
        let mut two = BTreeMap::new();
        two.insert("short".to_owned(), run(1.0, 180, 310));
        two.insert("a".to_owned(), run(118.0, 1500, 310));
        let pool = newest([&one, &two]);
        assert_eq!(pool["a"].when, 310);
        assert_eq!(pool["long"].when, 300);
        let keys = vec!["long".to_owned(), "short".to_owned()];
        let files = dealt(&keys, &pool).unwrap();
        assert_eq!(files.keys().collect::<Vec<_>>(), ["long", "short"]);
        // Planned at its long design, 380 s, not at the 610 s of work of
        // its own newest run.
        let demand = demand_of(&files, Some(2)).unwrap();
        assert_eq!((demand.work, demand.longest), (381.0, 380.0));
        assert_eq!(demand.wall(2), 380.0);
        assert_eq!(current(&one, Some(2)).len(), 3);
        // A key no part has run yet: no plan by the keys (the caller reads
        // its newest runs instead).
        let keys = vec!["long".to_owned(), "new".to_owned()];
        assert_eq!(dealt(&keys, &pool), None);
    }

    #[test]
    fn a_demand_comes_from_the_files() {
        assert_eq!(Demand::of(&BTreeMap::new()), None);
        let mut files = BTreeMap::new();
        files.insert(
            "a".to_owned(),
            FileRun {
                wall: 30.0,
                peak: GIB,
                when: 0,
                ..FileRun::default()
            },
        );
        files.insert(
            "b".to_owned(),
            FileRun {
                wall: 10.0,
                peak: 2 * GIB,
                when: 0,
                ..FileRun::default()
            },
        );
        let d = Demand::of(&files).unwrap();
        assert_eq!(d, demand(40.0, 30.0, 2, 2 * GIB));
        assert_eq!(d.wall(1), 40.0);
        assert_eq!(d.wall(2), 30.0);
        assert_eq!(d.child_memory(1.25), 5 * GIB / 2);
        // Twice the peak, never below the caller's limit or above the ceiling.
        assert_eq!(d.child_limit(2.0, 1536 * MIB, 64 * GIB), 4 * GIB);
        assert_eq!(
            demand(1.0, 1.0, 1, 100 * MIB).child_limit(2.0, 1536 * MIB, 64 * GIB),
            1536 * MIB
        );
        assert_eq!(d.child_limit(2.0, 1536 * MIB, 3 * GIB), 3 * GIB);
    }

    #[test]
    fn a_long_test_gets_more_children_than_a_short_one() {
        // 353 s of work in 5 files against 60 s in 30 files, 16 cores.
        let long = demand(353.0, 120.0, 5, GIB);
        let wide = demand(600.0, 5.0, 30, GIB / 2);
        let short = demand(60.0, 6.0, 30, GIB / 2);
        let room = Room {
            cores: 16,
            memory: 64 * GIB,
        };
        let n = allocate(&[long, wide, short], &[GIB, GIB / 2, GIB / 2], room);
        assert_eq!(n.iter().sum::<usize>(), 16);
        assert!(n[1] > n[2], "{n:?}");
        // The long test's children stop where its longest file decides.
        assert_eq!(n[0], 3, "{n:?}");
        let walls: Vec<f64> = [long, wide, short]
            .iter()
            .zip(&n)
            .map(|(d, &k)| d.wall(k))
            .collect();
        assert!(walls[1] <= 120.0 && walls[2] <= 120.0, "{walls:?}");
    }

    #[test]
    fn the_memory_bounds_the_children() {
        let a = demand(1000.0, 1.0, 100, GIB);
        let room = Room {
            cores: 32,
            memory: PARENT_MEMORY + 5 * GIB,
        };
        assert_eq!(allocate(&[a], &[GIB], room), [5]);
        // Too little for even the first two: they are kept.
        let tight = Room {
            cores: 32,
            memory: GIB,
        };
        assert_eq!(allocate(&[a], &[GIB], tight), [2]);
    }

    #[test]
    fn the_cores_bound_the_children_and_one_file_needs_one() {
        let a = demand(1000.0, 1.0, 100, MIB);
        let one = demand(50.0, 50.0, 1, MIB);
        let room = Room {
            cores: 10,
            memory: 64 * GIB,
        };
        assert_eq!(allocate(&[a, one], &[MIB, MIB], room), [9, 1]);
        // No more children than files, and none past the longest file.
        let few = demand(100.0, 40.0, 4, MIB);
        assert_eq!(allocate(&[few], &[MIB], room), [3]);
    }
}
