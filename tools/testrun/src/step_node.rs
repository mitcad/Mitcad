// SPDX-License-Identifier: MIT
//! A heavy step of the Linux check script on a cluster node (mitcad#2995,
//! README.md "A check's heavy steps on nodes"): `--step-on-node --log FILE
//! -- COMMAND...` runs the command (the build, clippy, the crates' test
//! build, the corpus run) on a free node over ssh, in this folder with this
//! environment, its output into FILE on the shared file system, and exits
//! with its status.
//!
//! A free node: listed in the cluster's `nodes.txt` while its switch is on,
//! its agent answering with at least `--node-least` (13 GiB) available, and
//! no other step on it: each step holds a lock of its node
//! (`<cluster>/locks/<node>.lock`, flock) for as long as it runs, so a node
//! runs one heavy step at a time. Of the free nodes the least loaded one
//! (the agent's CPU load) takes it; of equal loads the one with the most
//! memory available, then the first listed. A `--node-least` above what the
//! largest node may give (`cluster::node_cap`) is capped at that, for the
//! agents' readings and the queue's claim alike (`floor`, mitcad#4818).
//!
//! On the node the command runs in a systemd scope with a memory limit
//! (`--node-memory`, else the node's memory less its reserve,
//! `cluster::node_cap`), through the node's side of a test
//! (`remote::node_exec`). Its environment is the runner's, with what makes
//! the step there as here (`step_env`): distcc's hosts with the node itself
//! as `localhost`, ccache's folder and size as this machine uses them, and
//! cargo's jobs within the limit.
//!
//! Through the cluster's test queue (`--queue`, mitcad#4759): the step is a
//! client of the queue of its own (`<log's name>-step`, in its check), with
//! one entry that only a node runs (`queue::Entry::node_only`), its claim
//! the floor less the node's reserve (`Floor::claim`). The queue holds a node for it
//! (no new entry of its check or a newer one starts there) until that node
//! has the room, gives it that node, and keeps the claim out of the node's
//! budget while the step runs; the step takes the node's lock as above.
//! Without that, the queue filled every node with the check's tests and UI
//! entries before the corpus run asked, and the step found no node with
//! its memory free (bundle-dev-862: 8.4 GiB available on each node, the
//! corpus run on the machine of the check, its longest step). Only a queue
//! whose answers name the node-only entry among the kinds it keeps
//! (`queue::KINDS`) is used; an older one gave nodes without the room and
//! held nothing (bundle-dev-866), so the agents decide then.
//!
//! `--node-wait SECONDS` (default 0): how long the step waits for a node
//! when none takes it now, asking the queue every second (the nodes'
//! agents every 5 s without one); then it runs here, the reason logged.
//!
//! Exit `remote::LOST_EXIT` (75) when the step did not run on a node or must
//! run again: no cluster, its switch off, no free node (within the wait),
//! ssh failing or the node lost (ssh 255, no answer), or the command killed
//! there for memory. The caller then runs it here; the reason is on the
//! standard error.
//!
//! `need` (the runner's `--memory-need`) gives a step's claim from its
//! tests' profiles: what they need on one host to end as early as with all
//! of them at once.
//!
//! One ledger for a node's memory (mitcad_private#396, the node-147 OOM of
//! 21.12.2026: a build step's compiles and the queue's tests on one node,
//! neither counting the other):
//! - The step gives its command `MITCAD_GATE_REFUSED_MARKER`, a file beside
//!   its log (`gate_marker`), emptied before it starts. The node's compile
//!   gate writes a line there when it refuses one of the step's compiles for
//!   want of memory, and the step's command fails; the step then exits 75
//!   (`gate_refusal`), so the check runs it again here.
//! - distcc's hosts on the node leave out the other nodes whose step lock is
//!   held when the step starts (`busy_nodes`), read from `/proc/locks`
//!   (`flock_keys`), never by taking the lock.
//! - A step started with `--queue` that runs on a node the queue did not
//!   give it (the queue did not answer, or is older, or failed while it
//!   waited) writes a line into `state/steps-unbooked.log` beside the
//!   cluster watch's `kept-out` (`unbooked_line`), which the watch raises as
//!   an alarm (STEPUNBOOKED): such a step's memory is nobody's claim.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use crate::cluster::{self, Listed, Reading};
use crate::options::Options;
use crate::queue::{self, Entry, Link, Rules};
use crate::remote::{End, Job, LOST_EXIT, Remote};
use crate::report;
use crate::schedule;
use crate::sys::Spec;

/// The memory a node must have available to take a step.
pub const DEFAULT_LEAST: u64 = 13 << 30;
/// How often a step waiting for a node asks the cluster's test queue again,
/// and the nodes' agents without one (`--node-wait`, mitcad#4759).
const ASK_EVERY: Duration = Duration::from_secs(1);
const READ_EVERY: Duration = Duration::from_secs(5);
/// How often a step running on its node tells the queue that it still runs
/// there (the queue gives up a client silent for 15 minutes).
const TELL_EVERY: Duration = Duration::from_secs(30);
/// The cores the queue counts for a step: its runner keeps its own tests
/// within the node's limits (as a corpus test's default, two).
const STEP_CORES: f64 = 2.0;
/// The memory of the runner of a step's tests (`--memory-need`): as much as
/// a corpus test's parent process is counted (`corpus::PARENT_MEMORY`).
pub const RUNNER_MEMORY: u64 = crate::corpus::PARENT_MEMORY;
/// The steps between the budgets `need` tries.
const NEED_STEP: u64 = 64 << 20;
/// The folder of the nodes' locks in the cluster's folder.
pub const LOCKS: &str = "locks";
/// How long a node's agent may take to answer.
const AGENT_WAIT: Duration = Duration::from_secs(2);
/// How often the step's ssh is polled.
const POLL: Duration = Duration::from_millis(200);
/// The start of every line this mode prints.
const SAID: &str = "mitcad-testrun --step-on-node: ";
/// The memory of a cargo job (`MITCAD_CARGO_JOB_MIB`, as the check
/// script's `cargo_jobs_default`), MiB.
const CARGO_JOB_MIB: u64 = 3072;

/// A node that may take the step, with its agent's reading.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub listed: Listed,
    pub reading: Reading,
}

/// The nodes in the order a step tries them: those whose agent answered
/// with at least `least` available, the least loaded first, of equal loads
/// the one with the most memory available, then as listed; and the others
/// with the reason they are left out.
pub fn order(
    nodes: Vec<(Listed, Result<Reading, String>)>,
    least: u64,
) -> (Vec<Candidate>, Vec<(String, String)>) {
    let mut candidates = Vec::new();
    let mut left_out = Vec::new();
    for (listed, reading) in nodes {
        match reading {
            Ok(reading) if reading.available >= least => {
                candidates.push(Candidate { listed, reading })
            }
            Ok(reading) => left_out.push((
                listed.host,
                format!(
                    "{} available, less than {}",
                    report::size(reading.available),
                    report::size(least)
                ),
            )),
            Err(e) => left_out.push((listed.host, format!("its agent does not answer ({e})"))),
        }
    }
    candidates.sort_by(|a, b| {
        a.reading
            .load
            .total_cmp(&b.reading.load)
            .then(b.reading.available.cmp(&a.reading.available))
    });
    (candidates, left_out)
}

/// What a step asks of a node (mitcad#4818): the memory a node must have
/// available to take it (`least`, the agents' floor) and its claim in the
/// cluster's test queue (`claim`: that less the node's reserve), one floor
/// for both. A `--node-least` above what the largest node may give
/// (`cluster::node_cap` of its memory, the node's reserve within it) is
/// capped at that, the claim at that less the reserve: no node ever has
/// more available, so an uncapped floor left every node out (bundle-dev-877:
/// 18.0 GiB asked of nodes of 15.4 GiB). The runner on the node then starts
/// fewer of its tests at once, within the memory it has there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Floor {
    /// The memory a node must have available.
    pub least: u64,
    /// The step's claim in the queue, beside the node's reserve.
    pub claim: u64,
    /// The `--node-least` asked, where it was capped.
    pub asked: Option<u64>,
}

/// The step's floor and claim (`Floor`) for `least` (`--node-least`) with
/// the node's `reserve`, on nodes of the memory `totals` (those whose agent
/// answered; uncapped without any).
pub fn floor(least: u64, reserve: u64, totals: &[u64]) -> Floor {
    let most = totals
        .iter()
        .map(|&total| cluster::node_cap(total, reserve))
        .max();
    match most.filter(|&cap| least > cap) {
        Some(cap) => Floor {
            least: cap,
            claim: cap.saturating_sub(reserve),
            asked: Some(least),
        },
        None => Floor {
            least,
            claim: least.saturating_sub(reserve),
            asked: None,
        },
    }
}

/// The nodes' readings, each agent asked in a thread of its own.
fn readings(listed: &[Listed]) -> Vec<Result<Reading, String>> {
    let port = cluster::agent_port();
    let asked: Vec<_> = listed
        .iter()
        .map(|n| {
            let ip = n.ip.clone();
            thread::spawn(move || cluster::fetch(&ip, port, AGENT_WAIT))
        })
        .collect();
    asked
        .into_iter()
        .map(|t| t.join().unwrap_or_else(|_| Err("no reading".to_owned())))
        .collect()
}

/// The host part of a distcc host entry (`[@][user@]host[:port][/limit][,options]`).
fn distcc_host(entry: &str) -> &str {
    let entry = entry.strip_prefix('@').unwrap_or(entry);
    let entry = entry.rsplit_once('@').map_or(entry, |(_, host)| host);
    let end = entry.find([':', '/', ',']).unwrap_or(entry.len());
    &entry[..end]
}

/// The job limit of a distcc host entry (`/N`), if it gives one.
fn distcc_limit(entry: &str) -> Option<&str> {
    let (_, rest) = entry.split_once('/')?;
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    Some(&rest[..end]).filter(|n| !n.is_empty())
}

/// distcc's hosts (`DISTCC_HOSTS`, a hosts file's text) as the node gets
/// them: the node's own entry (by its address or name) becomes `localhost`
/// with that entry's job limit, so that it compiles its share itself
/// rather than over the network to itself; `localhost` comes first when the
/// node is not listed. A `localhost` of the list meant this machine, which
/// the node cannot name so: it is left out. Comments (`#`) are dropped.
pub fn distcc_hosts_for(hosts: &str, ip: &str, name: &str, busy: &[String]) -> String {
    let mut entries: Vec<String> = Vec::new();
    let mut own = false;
    for line in hosts.lines() {
        let line = line.split_once('#').map_or(line, |(kept, _)| kept);
        for entry in line.split_whitespace() {
            if entry.starts_with("--") {
                entries.push(entry.to_owned());
                continue;
            }
            let host = distcc_host(entry);
            if host == "localhost" {
                continue;
            }
            // Another node that runs a check's step now (mitcad_private#396).
            if host != ip && host != name && busy.iter().any(|b| b == host) {
                continue;
            }
            if host == ip || host == name {
                own = true;
                entries.push(match distcc_limit(entry) {
                    Some(limit) => format!("localhost/{limit}"),
                    None => "localhost".to_owned(),
                });
            } else {
                entries.push(entry.to_owned());
            }
        }
    }
    if !own {
        entries.insert(0, "localhost".to_owned());
    }
    entries.join(" ")
}

/// distcc's hosts as this machine reads them: `DISTCC_HOSTS`, else the
/// hosts file of `DISTCC_DIR` (default `~/.distcc`), else
/// `/etc/distcc/hosts`; None without any.
fn distcc_hosts_here() -> Option<String> {
    if let Some(hosts) = std::env::var("DISTCC_HOSTS")
        .ok()
        .filter(|h| !h.trim().is_empty())
    {
        return Some(hosts);
    }
    let dir = std::env::var_os("DISTCC_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".distcc")));
    let files = dir
        .map(|d| d.join("hosts"))
        .into_iter()
        .chain([PathBuf::from("/etc/distcc/hosts")]);
    files
        .filter_map(|f| fs::read_to_string(f).ok())
        .find(|text| !text.trim().is_empty())
}

/// A setting of ccache as it applies here (`ccache -k KEY`).
fn ccache_value(key: &str) -> Option<String> {
    let output = Command::new("ccache").args(["-k", key]).output().ok()?;
    let value = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (output.status.success() && !value.is_empty()).then_some(value)
}

/// cargo's jobs on the node: those given here, at most one per
/// `MITCAD_CARGO_JOB_MIB` (3 GiB) of its memory limit, at least one.
pub fn cargo_jobs_within(given: u64, limit: u64, job_mib: u64) -> u64 {
    let most = (limit / (job_mib.max(1) << 20)).max(1);
    given.clamp(1, most)
}

/// The variables the step gets on top of the runner's environment, so that
/// it runs there as here: distcc's hosts with the node as `localhost`
/// (`distcc_hosts_for`); ccache's folder and size as this machine uses them
/// when not set (a node's home folder is its own, and its ccache's default
/// size would trim the shared cache), the folder with its links resolved
/// (a link of this machine's home folder is not on the node); and cargo's
/// jobs within the memory limit (`cargo_jobs_within`). distcc's hosts leave
/// out the other nodes in `busy` (`busy_nodes`), and the node's compile gate
/// gets the step's refusal marker (`GATE_REFUSED_MARKER`, mitcad_private#396).
fn step_env(node: &Candidate, limit: u64, marker: &Path, busy: &[String]) -> Vec<(String, String)> {
    let mut env = vec![(
        GATE_REFUSED_MARKER.to_owned(),
        marker.to_string_lossy().into_owned(),
    )];
    if let Some(hosts) = distcc_hosts_here() {
        env.push((
            "DISTCC_HOSTS".to_owned(),
            distcc_hosts_for(&hosts, &node.listed.ip, &node.listed.host, busy),
        ));
    }
    if std::env::var_os("CCACHE_DIR").is_none()
        && let Some(dir) = ccache_value("cache_dir")
    {
        let dir = fs::canonicalize(&dir).unwrap_or_else(|_| PathBuf::from(dir));
        env.push(("CCACHE_DIR".to_owned(), dir.to_string_lossy().into_owned()));
    }
    if std::env::var_os("CCACHE_MAXSIZE").is_none()
        && let Some(size) = ccache_value("max_size")
    {
        env.push(("CCACHE_MAXSIZE".to_owned(), size));
    }
    if let Some(given) = std::env::var("CARGO_BUILD_JOBS")
        .ok()
        .and_then(|j| j.trim().parse::<u64>().ok())
    {
        let per = std::env::var("MITCAD_CARGO_JOB_MIB")
            .ok()
            .and_then(|m| m.trim().parse::<u64>().ok())
            .filter(|m| *m > 0)
            .unwrap_or(CARGO_JOB_MIB);
        let jobs = cargo_jobs_within(given, limit, per);
        if jobs != given {
            eprintln!("{SAID}cargo jobs {jobs} instead of {given}, within the memory limit");
            env.push(("CARGO_BUILD_JOBS".to_owned(), jobs.to_string()));
        }
    }
    env
}

/// The variable that gives a node's compile gate the step's refusal marker
/// (gate/orch/compile-gate.py, "One ledger"; mitcad_private#396).
pub const GATE_REFUSED_MARKER: &str = "MITCAD_GATE_REFUSED_MARKER";

/// The step's refusal marker: its log's path with `.gate-refused`.
pub fn gate_marker(log: &Path) -> PathBuf {
    let mut marker = log.as_os_str().to_owned();
    marker.push(".gate-refused");
    PathBuf::from(marker)
}

/// What the node's compile gate wrote into the step's `marker` when it
/// refused one of its compiles (its first line); None when it refused none.
pub fn gate_refusal(marker: &Path) -> Option<String> {
    let text = fs::read_to_string(marker).ok()?;
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_owned)
}

/// The (major, minor, inode) of every file a flock lock is held on, from the
/// text of `/proc/locks` (`1: FLOCK  ADVISORY  WRITE 2897085 00:2f:1234 0
/// EOF`; a waiter's line, `1: -> FLOCK ...`, holds nothing and is left out).
pub fn flock_keys(text: &str) -> HashSet<(u64, u64, u64)> {
    let mut keys = HashSet::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 6 || fields[1] != "FLOCK" {
            continue;
        }
        let dev: Vec<&str> = fields[5].split(':').collect();
        if let [major, minor, inode] = dev[..]
            && let (Ok(major), Ok(minor), Ok(inode)) = (
                u64::from_str_radix(major, 16),
                u64::from_str_radix(minor, 16),
                inode.parse::<u64>(),
            )
        {
            keys.insert((major, minor, inode));
        }
    }
    keys
}

/// The major and minor numbers of a file's device (`st_dev`), as the C
/// library's `major` and `minor` read them.
pub fn dev_numbers(dev: u64) -> (u64, u64) {
    let major = ((dev >> 32) & 0xffff_f000) | ((dev >> 8) & 0x0fff);
    let minor = ((dev >> 12) & 0xffff_ff00) | (dev & 0x00ff);
    (major, minor)
}

/// The addresses and names of the listed nodes other than `own` whose step
/// lock is held now, by the locks in `locks_text` (`/proc/locks`); never by
/// taking a lock, which would turn another step away for that moment.
#[cfg(unix)]
pub fn busy_nodes(listed: &[Listed], locks: &Path, own: &str, locks_text: &str) -> Vec<String> {
    use std::os::unix::fs::MetadataExt;
    let keys = flock_keys(locks_text);
    if keys.is_empty() {
        return Vec::new();
    }
    listed
        .iter()
        .filter(|n| n.host != own)
        .filter(|n| {
            fs::metadata(lock_path(locks, &n.host)).is_ok_and(|m| {
                let (major, minor) = dev_numbers(m.dev());
                keys.contains(&(major, minor, m.ino()))
            })
        })
        .flat_map(|n| [n.ip.clone(), n.host.clone()])
        .collect()
}

/// No nodes' steps on this platform (the cluster is the Linux check's).
#[cfg(not(unix))]
pub fn busy_nodes(_listed: &[Listed], _locks: &Path, _own: &str, _locks_text: &str) -> Vec<String> {
    Vec::new()
}

/// The file of the steps that ran on a node the queue did not give them,
/// beside the cluster watch's `kept-out` (`cluster::kept_out_file`).
pub fn unbooked_file(dir: &Path) -> PathBuf {
    cluster::kept_out_file(dir).with_file_name("steps-unbooked.log")
}

/// A line of `unbooked_file`: when (seconds since 1970), which step of which
/// check, on which node, and why the queue did not give it the node.
pub fn unbooked_line(secs: u64, step: &str, check: &str, host: &str, why: &str) -> String {
    format!(
        "{secs} step {step} of {check} ran on {host} without the test queue's claim (started with --queue): {why}"
    )
}

/// Appends `line` to the cluster's `unbooked_file`, which the watch reads.
fn note_unbooked(dir: &Path, line: &str) {
    let path = unbooked_file(dir);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(file, "{line}");
    }
}

/// A node's lock, held while the step runs on it; released when it is
/// dropped or the process ends. It is unlocked, not only closed: a program
/// another thread starts has a copy of every open file until its exec, and
/// the lock would last as long as the last copy.
pub struct NodeLock {
    file: File,
}

impl Drop for NodeLock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

/// Takes the lock at `path` without waiting; None while another step
/// holds it (or it cannot be opened).
#[cfg(unix)]
pub fn try_lock(path: &Path) -> Option<NodeLock> {
    use std::os::unix::io::AsRawFd;
    let file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .ok()?;
    // SAFETY: flock on a descriptor this function owns.
    let taken = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
    taken.then_some(NodeLock { file })
}

/// No nodes' steps on this platform (the cluster is the Linux check's).
#[cfg(not(unix))]
pub fn try_lock(_path: &Path) -> Option<NodeLock> {
    None
}

/// The step stays here, for the reason given.
fn here(reason: &str) -> u8 {
    eprintln!("{SAID}{reason}: it runs here");
    LOST_EXIT
}

/// When `tests` (predicted memory in bytes, wall time in seconds) end on a
/// host with `budget`, seconds from their start: the longest first, each
/// as soon as it fits beside those running (one larger than the budget
/// alone), as the runner starts them by its memory budget.
pub fn makespan(tests: &[(u64, f64)], budget: u64) -> f64 {
    let mut waiting: Vec<(u64, f64)> = tests.to_vec();
    waiting.sort_by(|a, b| b.1.total_cmp(&a.1));
    // (memory, end) of those running.
    let mut running: Vec<(u64, f64)> = Vec::new();
    let mut now = 0.0_f64;
    let mut end = 0.0_f64;
    while !waiting.is_empty() {
        let used: u64 = running.iter().map(|r| r.0).sum();
        let fits = waiting
            .iter()
            .position(|t| running.is_empty() || used.saturating_add(t.0) <= budget);
        match fits {
            Some(i) => {
                let (memory, wall) = waiting.remove(i);
                running.push((memory, now + wall));
                end = end.max(now + wall);
            }
            None => {
                let Some(first) =
                    (0..running.len()).min_by(|&a, &b| running[a].1.total_cmp(&running[b].1))
                else {
                    break;
                };
                now = running[first].1;
                running.remove(first);
            }
        }
    }
    end
}

/// The memory a step's tests need on one host to end as early as with all
/// of them at once (mitcad#4759, the runner's `--memory-need`): of `tests`
/// (predicted memory in bytes, wall time in seconds), the smallest budget,
/// in steps of 64 MiB from the largest test's, at which they end within
/// their longest test's time (`makespan`); all of them at once at the most.
/// The corpus step's 15 tests together predict about 10 GiB on a node, but
/// its longest tests set its time: the shorter ones fit one after another
/// beside them in a fraction of that.
pub fn need(tests: &[(u64, f64)]) -> u64 {
    let largest = tests.iter().map(|t| t.0).max().unwrap_or(0);
    let all = tests.iter().fold(0_u64, |sum, t| sum.saturating_add(t.0));
    let longest = tests.iter().map(|t| t.1).fold(0.0_f64, f64::max);
    let mut budget = largest;
    while budget < all {
        if makespan(tests, budget) <= longest + 1e-6 {
            return budget;
        }
        budget = budget.saturating_add(NEED_STEP).min(all);
    }
    all
}

/// The step as an entry of the cluster's test queue (mitcad#4759): only a
/// node runs it (`Entry::node_only`), its claim the memory it needs there
/// beside the node's reserve, and at least as long as a long entry
/// (`schedule::LONG_WALL`), so that the lane's reserve does not hold it
/// back and the queue holds a node for it until one has the room.
pub fn entry(name: &str, claim: u64) -> Entry {
    Entry {
        name: name.to_owned(),
        memory: claim,
        cores: STEP_CORES,
        wall: schedule::LONG_WALL,
        rank: schedule::LONG_WALL,
        node_only: true,
        ..Entry::default()
    }
}

/// The step's place in the cluster's test queue (mitcad#4759): its link, its
/// entry and its rules there; the queue forgets it when this goes.
struct Queued {
    link: Link,
    entry: Entry,
    rules: Rules,
}

impl Drop for Queued {
    fn drop(&mut self) {
        self.link.done();
    }
}

impl Queued {
    /// The node the queue gives the step now among `hosts` (the nodes as
    /// listed by name); None while it holds none with the room yet. An
    /// error when it does not answer, or gives the machine of the runs (a
    /// queue built before mitcad#4759 does not keep a step to the nodes).
    fn ask(&self, hosts: Vec<String>) -> Result<Option<String>, String> {
        let grants = self.link.ask(
            hosts,
            self.rules.clone(),
            vec![self.entry.clone()],
            Vec::new(),
        )?;
        match grants.into_iter().find(|g| g.name == self.entry.name) {
            None => Ok(None),
            Some(g) if g.host == queue::LOCAL => Err(
                "it gave the machine of the check (a queue built before mitcad#4759 does not keep a step to the nodes)"
                    .to_owned(),
            ),
            Some(g) => Ok(Some(g.host)),
        }
    }

    /// Tells the queue that the step runs on `host`.
    fn tell(&self, host: &str) {
        let running = Entry {
            host: Some(host.to_owned()),
            ..self.entry.clone()
        };
        self.link.tell(self.rules.clone(), vec![running]);
    }
}

/// The lock file of a node.
fn lock_path(locks: &Path, host: &str) -> PathBuf {
    locks.join(format!("{}.lock", cluster::file_name(host)))
}

/// The step's client of the cluster's test queue, with `--queue` when the
/// queue answers (its lines on the standard error): its claim the floor's
/// (`Floor::claim`: `--node-least` less the node's reserve, at most what the
/// largest node may give less that reserve), so that some node can take it.
/// Ok(None) without `--queue`; Err(why) when it was asked for but the queue
/// is no use, so that a node the agents give it is told (`unbooked_line`).
fn open_queue(
    o: &Options,
    name: &str,
    cwd: &Path,
    floor: &Floor,
) -> Result<Option<Queued>, String> {
    if !o.queue || o.no_queue {
        return Ok(None);
    }
    let client = format!("{name}-step");
    let link = match Link::open(o, &client, &cwd.to_string_lossy()) {
        Ok(link) => link,
        Err(e) => {
            eprintln!(
                "{SAID}the cluster's test queue does not answer ({e}): the nodes' agents decide"
            );
            return Err(format!("the queue did not answer ({e})"));
        }
    };
    for line in link.line().lines() {
        eprintln!("{SAID}{line}");
    }
    // A queue that does not keep a node-only entry (its program built before
    // mitcad#4759) reads the step as a plain entry: it gives any node its
    // own rules let take one, without the room for the claim, and holds
    // nothing for the step there while it runs (bundle-dev-866 and the
    // checks after it: nodes with 7.3, 4.6 and 0 GiB available). The agents'
    // readings decide then, as without a queue.
    if !link.keeps(queue::NODE_ONLY) {
        eprintln!(
            "{SAID}the cluster's test queue holds no node for a step (its program is older than mitcad#4759; `mitcad-testrun --queue-install` of this runner installs this one): the nodes' agents decide by the memory each has available"
        );
        return Err("the queue holds no node for a step (its program is older)".to_owned());
    }
    let claim = floor.claim;
    eprintln!(
        "{SAID}the queue holds a node for it until one has {} for it beside its reserve of {}",
        report::size(claim),
        report::size(o.node_reserve)
    );
    let rules = Rules {
        budget: 0,
        available: Some(0),
        max_parallel: 1,
        node_reserve: o.node_reserve,
        ..Rules::default()
    };
    Ok(Some(Queued {
        link,
        entry: entry(name, claim),
        rules,
    }))
}

/// A free node by the nodes' agents: the first in `order` whose lock it
/// takes; else why each node was left out.
fn by_agents(
    listed: &[Listed],
    least: u64,
    locks: &Path,
) -> Result<(Candidate, NodeLock), Vec<(String, String)>> {
    let asked = readings(listed);
    let (candidates, mut left_out) = order(listed.iter().cloned().zip(asked).collect(), least);
    for candidate in candidates {
        match try_lock(&lock_path(locks, &candidate.listed.host)) {
            Some(lock) => return Ok((candidate, lock)),
            None => left_out.push((candidate.listed.host, "runs another step".to_owned())),
        }
    }
    Err(left_out)
}

/// The node the queue gives the step now, with its lock and its agent's
/// reading: of the listed nodes those whose lock no other step holds now
/// (taken and let go at once to tell). Ok(None) while it gives none, or
/// gives one whose lock or reading the step does not get now (it asks again
/// with that node left out); an error when the queue is no use (`Queued::ask`).
fn by_queue(
    queued: &Queued,
    listed: &[Listed],
    locks: &Path,
) -> Result<Option<(Candidate, NodeLock)>, String> {
    let hosts: Vec<String> = listed
        .iter()
        .filter(|n| try_lock(&lock_path(locks, &n.host)).is_some())
        .map(|n| n.host.clone())
        .collect();
    let Some(host) = queued.ask(hosts)? else {
        return Ok(None);
    };
    let Some(node) = listed.iter().find(|n| n.host == host || n.ip == host) else {
        return Ok(None);
    };
    let Some(lock) = try_lock(&lock_path(locks, &node.host)) else {
        return Ok(None);
    };
    match cluster::fetch(&node.ip, cluster::agent_port(), AGENT_WAIT) {
        Ok(reading) => Ok(Some((
            Candidate {
                listed: node.clone(),
                reading,
            },
            lock,
        ))),
        Err(_) => Ok(None),
    }
}

/// The reasons as the step's line gives them.
fn reasons_line(reasons: &[(String, String)]) -> String {
    let each: Vec<String> = reasons.iter().map(|(h, r)| format!("{h}: {r}")).collect();
    each.join("; ")
}

/// `--step-on-node --log FILE -- COMMAND...` (above).
pub fn command(o: &Options) -> u8 {
    let Some((program, args)) = o.command.split_first() else {
        eprintln!("{SAID}no command");
        return 2;
    };
    let Some(log) = &o.log else {
        eprintln!("{SAID}no --log");
        return 2;
    };
    let cwd = match std::env::current_dir() {
        Ok(cwd) => cwd,
        Err(e) => return here(&format!("no working folder ({e})")),
    };
    let log = cwd.join(log);
    let Some(dir) = cluster::folder(o.cluster.as_deref()).filter(|_| !o.no_cluster) else {
        return here("no cluster folder (--cluster, MITCAD_CLUSTER)");
    };
    // Every listed node: those the cluster's watch keeps out are left out
    // at each try below (`cluster::KEPT_OUT`, read again each time).
    let Some(listed) = cluster::listed_when_on(&dir) else {
        return here("the cluster's switch is off");
    };
    let (listed, kept_out) = cluster::keep_out(listed, &o.no_nodes);
    if listed.is_empty() {
        return here("no node listed");
    }
    let locks = dir.join(LOCKS);
    let _ = fs::create_dir_all(&locks);
    let name = log
        .file_stem()
        .map_or_else(|| "step".to_owned(), |s| s.to_string_lossy().into_owned());
    // One floor for the queue's claim and the agents' readings, at most what
    // the largest node may give (mitcad#4818).
    let totals: Vec<u64> = readings(&listed)
        .into_iter()
        .filter_map(Result::ok)
        .map(|r| r.total)
        .collect();
    let floor = floor(o.node_least, o.node_reserve, &totals);
    if let Some(asked) = floor.asked {
        eprintln!(
            "{SAID}its need of {} available is more than a node may give ({}): it asks for that, its runner there starting fewer of its tests at once",
            report::size(asked),
            report::size(floor.least)
        );
    }
    // Through the queue when it answers (mitcad#4759), else by the agents;
    // within `--node-wait` when no node takes it now.
    // Why a step started with --queue goes without it (mitcad_private#396).
    let (mut queued, mut unbooked) = match open_queue(o, &name, &cwd, &floor) {
        Ok(queued) => (queued, None),
        Err(why) => (None, Some(why)),
    };
    let wait = Duration::from_secs(o.node_wait);
    let since = Instant::now();
    let mut waiting = false;
    let (node, _lock) = loop {
        // The nodes the cluster's watch keeps out now get nothing new
        // (mitcad_private#374).
        let (taking, watch_kept) =
            cluster::without_kept_out(listed.clone(), &cluster::read_kept_out(&dir));
        let found = match &queued {
            Some(q) => match by_queue(q, &taking, &locks) {
                Ok(Some(taken)) => Ok(taken),
                Ok(None) => Err(vec![(
                    "the test queue".to_owned(),
                    "no node with the room for it yet".to_owned(),
                )]),
                Err(e) => {
                    eprintln!("{SAID}the cluster's test queue: {e}; the nodes' agents decide");
                    queued = None;
                    unbooked = Some(format!("the queue failed while it waited ({e})"));
                    continue;
                }
            },
            None => by_agents(&taking, floor.least, &locks),
        };
        let mut reasons = match found {
            Ok(taken) => break taken,
            Err(reasons) => reasons,
        };
        reasons.extend(watch_kept);
        let waited = since.elapsed();
        if waited >= wait {
            // The nodes' readings beside the queue's answer, so that the
            // line says why.
            if queued.is_some() {
                let asked = readings(&taking);
                let (_, skipped) = order(taking.iter().cloned().zip(asked).collect(), floor.least);
                reasons.extend(skipped);
            }
            let mut all = kept_out.clone();
            // A capped floor that no node met (mitcad#4818): the line says
            // so beside each node's reading.
            if let Some(asked) = floor.asked {
                all.push((
                    "its need".to_owned(),
                    format!(
                        "{} available, capped at {}, what a node may give",
                        report::size(asked),
                        report::size(floor.least)
                    ),
                ));
            }
            all.extend(reasons);
            let within = if wait.is_zero() {
                String::new()
            } else {
                format!(" within {} s", wait.as_secs())
            };
            return here(&format!("no free node{within} ({})", reasons_line(&all)));
        }
        if !waiting {
            waiting = true;
            eprintln!(
                "{SAID}no free node now ({}): it waits for one up to {} s",
                reasons_line(&reasons),
                wait.as_secs()
            );
        }
        let every = if queued.is_some() {
            ASK_EVERY
        } else {
            READ_EVERY
        };
        thread::sleep(every.min(wait.saturating_sub(waited)));
    };
    let limit = o
        .node_memory
        .unwrap_or_else(|| cluster::node_cap(node.reading.total, o.node_reserve));
    let host = node.listed.host.clone();
    let waited = if waiting {
        format!(", after {} s waiting", since.elapsed().as_secs())
    } else {
        String::new()
    };
    let through = if queued.is_some() {
        ", given by the test queue"
    } else {
        ""
    };
    eprintln!(
        "{SAID}on {host} ({}): {} threads, {} of {} available, CPU {:.0} %, memory limit {}{through}{waited}",
        node.listed.ip,
        node.reading.threads,
        report::size(node.reading.available),
        report::size(node.reading.total),
        node.reading.load * 100.0,
        report::size(limit)
    );
    // The queue counts the step on its node while it runs.
    if let Some(q) = &queued {
        q.tell(&host);
    }
    // Started with --queue, placed without it: the watch's alarm
    // (mitcad_private#396).
    if let Some(why) = &unbooked {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let check = o
            .queue_check
            .clone()
            .or_else(|| std::env::var("MITCAD_QUEUE_CHECK").ok())
            .unwrap_or_else(|| "-".to_owned());
        let line = unbooked_line(secs, &name, &check, &host, why);
        eprintln!("{SAID}{line} ({})", unbooked_file(&dir).display());
        note_unbooked(&dir, &line);
    }
    let mut told = Instant::now();
    // The node's compile gate tells a refusal through this marker, emptied
    // first so that no earlier run's line counts (mitcad_private#396).
    let marker = gate_marker(&log);
    let _ = File::create(&marker);
    let locks_text = fs::read_to_string("/proc/locks").unwrap_or_default();
    let busy = busy_nodes(&listed, &locks, &host, &locks_text);
    let spec = Spec {
        program: program.clone(),
        args: args.to_vec(),
        log: log.clone(),
        limit: Some(limit),
        seq: u64::from(std::process::id()),
        cgroup: o.cgroups,
        env: step_env(&node, limit, &marker, &busy),
        cwd: None,
    };
    let job = Job::of(&spec, cwd);
    let mut reply = log.into_os_string();
    reply.push(".node");
    let mut remote = match Remote::spawn(&node.listed.ip, &job, Path::new(&reply)) {
        Ok(remote) => remote,
        Err(e) => return here(&format!("cannot start ssh to {host} ({e})")),
    };
    loop {
        if let Some(end) = remote.poll().cloned() {
            return match end {
                End::Done { exit, usage } if !exit.success && usage.over_memory => here(&format!(
                    "killed on {host} for memory (its limit {}, peak {})",
                    report::size(limit),
                    report::size(usage.peak)
                )),
                // The node's compile gate refused one of its compiles for
                // want of memory there (mitcad_private#396): again here.
                End::Done { exit, .. } if !exit.success && gate_refusal(&marker).is_some() => {
                    here(&format!(
                        "its compile refused by {host}'s compile gate ({})",
                        gate_refusal(&marker).unwrap_or_default()
                    ))
                }
                End::Done { exit, .. } => match exit.code {
                    Some(code) => u8::try_from(code).unwrap_or(1),
                    // Killed by a signal, as a shell reports SIGKILL.
                    None => 137,
                },
                End::Lost(reason) => here(&format!("{host} was lost ({reason})")),
                // ssh signalled on this machine (mitcad#3451): no result came
                // back either, so the step runs here as for a lost node (when
                // the check itself is being stopped, it ends with it).
                End::Cut(reason) => here(&format!("its ssh to {host} was cut ({reason})")),
            };
        }
        if let Some(q) = &queued
            && told.elapsed() >= TELL_EVERY
        {
            q.tell(&host);
            told = Instant::now();
        }
        thread::sleep(POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(ip: &str, host: &str) -> Listed {
        Listed {
            ip: ip.to_owned(),
            mac: String::new(),
            host: host.to_owned(),
            seen: String::new(),
        }
    }

    fn reading(available_gib: u64, load: f64) -> Result<Reading, String> {
        Ok(Reading {
            total: 64 << 30,
            available: available_gib << 30,
            threads: 20,
            load,
            cores: 20.0,
            full_cores: 20.0,
            whole_core_from: 0.0,
            overcommit: crate::processor::Overcommit::default(),
            reserved: 0,
        })
    }

    #[test]
    fn the_least_loaded_node_with_the_memory_first() {
        let nodes = vec![
            (node("10.0.0.2", "a"), reading(40, 0.50)),
            (node("10.0.0.3", "b"), reading(12, 0.01)),
            (node("10.0.0.4", "c"), reading(20, 0.10)),
            (node("10.0.0.5", "d"), Err("connection refused".to_owned())),
            (node("10.0.0.6", "e"), reading(30, 0.10)),
        ];
        let (candidates, left_out) = order(nodes, DEFAULT_LEAST);
        let hosts: Vec<&str> = candidates.iter().map(|c| c.listed.host.as_str()).collect();
        // Of the equal loads the one with more memory available first; the
        // one with too little memory and the silent one left out.
        assert_eq!(hosts, ["e", "c", "a"]);
        assert_eq!(left_out.len(), 2);
        assert_eq!(left_out[0].0, "b");
        assert!(left_out[0].1.contains("less than 13.0 GiB"), "{left_out:?}");
        assert_eq!(left_out[1].0, "d");
        assert!(left_out[1].1.contains("connection refused"), "{left_out:?}");
    }

    #[test]
    fn distcc_names_the_node_itself_localhost() {
        let hosts = "# the nodes\n10.0.0.2/16,lzo\n10.0.0.3/16,lzo  # this one\n10.0.0.4,lzo\n";
        assert_eq!(
            distcc_hosts_for(hosts, "10.0.0.3", "node-3", &[]),
            "10.0.0.2/16,lzo localhost/16 10.0.0.4,lzo"
        );
        // By its name, with a user and a port.
        assert_eq!(
            distcc_hosts_for("@me@node-3:3632/8 other/4", "10.0.0.3", "node-3", &[]),
            "localhost/8 other/4"
        );
        // Not listed: localhost first; this machine's localhost and the
        // options kept apart.
        assert_eq!(
            distcc_hosts_for(
                "--randomize localhost/4 10.0.0.2/16,lzo",
                "10.0.0.9",
                "node-9",
                &[]
            ),
            "localhost --randomize 10.0.0.2/16,lzo"
        );
        assert_eq!(distcc_hosts_for("", "10.0.0.9", "node-9", &[]), "localhost");
    }

    #[test]
    fn distcc_leaves_out_the_other_nodes_that_run_a_step() {
        // mitcad_private#396: node-2 runs another check's step; the node
        // itself (busy with this step) stays as localhost.
        let hosts = "10.0.0.2/16,lzo\n10.0.0.3/16,lzo\nnode-4/8\n";
        let busy: Vec<String> = ["10.0.0.2", "node-2", "10.0.0.3", "node-3", "node-4"]
            .map(str::to_owned)
            .to_vec();
        assert_eq!(
            distcc_hosts_for(hosts, "10.0.0.3", "node-3", &busy),
            "localhost/16"
        );
        assert_eq!(
            distcc_hosts_for(hosts, "10.0.0.3", "node-3", &busy[..2]),
            "localhost/16 node-4/8"
        );
    }

    #[test]
    fn a_refused_compile_is_read_from_the_steps_marker() {
        let dir =
            std::env::temp_dir().join(format!("mitcad-testrun-gate-marker-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let marker = gate_marker(&dir.join("build.log"));
        assert_eq!(marker, dir.join("build.log.gate-refused"));
        // Missing or emptied (the step empties it before it starts): none.
        assert_eq!(gate_refusal(&marker), None);
        File::create(&marker).unwrap();
        assert_eq!(gate_refusal(&marker), None);
        fs::write(
            &marker,
            "\n2026-12-21T01:38:27 compile-gate on node-147 refused rustc mitcad_ffi_bridges (11630 MiB): no room\nanother\n",
        )
        .unwrap();
        let said = gate_refusal(&marker).expect("a refusal");
        assert!(said.starts_with("2026-12-21T01:38:27 compile-gate on node-147 refused"));
        // The node's gate finds the marker through the step's environment.
        let node = Candidate {
            listed: node("10.0.0.3", "node-3"),
            reading: reading(13, 0.0).unwrap(),
        };
        let env = step_env(&node, 13 << 30, &marker, &[]);
        assert!(env.contains(&(
            GATE_REFUSED_MARKER.to_owned(),
            marker.to_string_lossy().into_owned()
        )));
    }

    #[test]
    fn held_flock_locks_are_read_from_proc_locks_text() {
        let text = "1: FLOCK  ADVISORY  WRITE 2897085 00:2f:1234 0 EOF\n\
                    1: -> FLOCK  ADVISORY  WRITE 2897090 00:2f:1234 0 EOF\n\
                    2: POSIX  ADVISORY  WRITE 77 fd:01:99 0 EOF\n\
                    3: FLOCK  ADVISORY  WRITE 78 103:0a:5 0 EOF\n";
        let keys = flock_keys(text);
        assert_eq!(keys.len(), 2, "{keys:?}");
        assert!(keys.contains(&(0, 0x2f, 1234)));
        assert!(keys.contains(&(0x103, 0x0a, 5)));
        // st_dev as Linux encodes it: minor's low byte, major, minor's rest.
        assert_eq!(dev_numbers(0x2f), (0, 0x2f));
        assert_eq!(dev_numbers((8 << 8) | 1), (8, 1));
        assert_eq!(dev_numbers((0x103 << 8) | 0x0a), (0x103, 0x0a));
        assert_eq!(dev_numbers(0x0010_0000), (0, 0x100));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_node_with_a_held_step_lock_is_busy() {
        let dir =
            std::env::temp_dir().join(format!("mitcad-testrun-busy-nodes-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let listed = vec![
            node("10.0.0.2", "node-2"),
            node("10.0.0.3", "node-3"),
            node("10.0.0.4", "node-4"),
        ];
        let _two = try_lock(&lock_path(&dir, "node-2")).expect("node-2's lock");
        let _three = try_lock(&lock_path(&dir, "node-3")).expect("node-3's lock");
        File::create(lock_path(&dir, "node-4")).unwrap();
        let text = fs::read_to_string("/proc/locks").unwrap();
        // node-3 is the step's own node: not busy for its own distcc.
        assert_eq!(
            busy_nodes(&listed, &dir, "node-3", &text),
            ["10.0.0.2", "node-2"]
        );
        // Read only: node-4's lock is still free for a step.
        assert!(try_lock(&lock_path(&dir, "node-4")).is_some());
        assert!(busy_nodes(&listed, &dir, "node-3", "").is_empty());
    }

    #[test]
    fn a_step_placed_without_the_queue_is_noted_for_the_watch() {
        let dir =
            std::env::temp_dir().join(format!("mitcad-testrun-unbooked-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            unbooked_file(&dir),
            dir.join("state").join("steps-unbooked.log")
        );
        let line = unbooked_line(
            1_766_280_204,
            "build",
            "bundle-dev-1161@681286",
            "node-147",
            "the queue did not answer (connection refused)",
        );
        assert_eq!(
            line,
            "1766280204 step build of bundle-dev-1161@681286 ran on node-147 without the test queue's claim (started with --queue): the queue did not answer (connection refused)"
        );
        note_unbooked(&dir, &line);
        let text = fs::read_to_string(unbooked_file(&dir)).unwrap();
        assert!(text.ends_with(&format!("{line}\n")), "{text}");
    }

    #[test]
    fn cargo_jobs_stay_within_the_limit() {
        assert_eq!(cargo_jobs_within(8, 54 << 30, 3072), 8);
        assert_eq!(cargo_jobs_within(8, 12 << 30, 3072), 4);
        assert_eq!(cargo_jobs_within(8, 1 << 30, 3072), 1);
        assert_eq!(cargo_jobs_within(0, 54 << 30, 3072), 1);
    }

    const GIB: u64 = 1 << 30;
    const MIB: u64 = 1 << 20;

    #[test]
    fn tests_end_longest_first_within_the_budget() {
        let tests = [(2 * GIB, 100.0), (2 * GIB, 60.0), (2 * GIB, 30.0)];
        // All at once: the longest one's time.
        assert_eq!(makespan(&tests, 6 * GIB), 100.0);
        // Two at once: the third starts when the 60 s one ends.
        assert_eq!(makespan(&tests, 4 * GIB), 100.0);
        // One at a time.
        assert_eq!(makespan(&tests, 2 * GIB), 190.0);
        // One larger than the budget still runs, alone.
        assert_eq!(makespan(&[(8 * GIB, 10.0), (GIB, 5.0)], 4 * GIB), 15.0);
        assert_eq!(makespan(&[], GIB), 0.0);
    }

    #[test]
    fn a_steps_need_is_what_ends_it_as_early_as_all_at_once() {
        // The corpus step's tests as the nodes' profiles of 2.12.2026 predict
        // them (the peaks times the margin 1.25, rounded to 0.05 GiB; walls
        // in s): about 10 GiB all at once, but the longest tests set the
        // step's time and the shorter ones fit one after another beside them.
        let gib = |g: f64| (g * GIB as f64) as u64;
        let corpus = [
            (gib(2.35), 444.0), // the largest
            (gib(0.30), 947.0), // the longest
            (gib(1.40), 476.0),
            (gib(0.70), 365.0),
            (gib(0.70), 115.0),
            (gib(1.05), 101.0),
            (gib(0.95), 95.0),
            (gib(0.35), 117.0),
            (gib(0.25), 155.0),
            (gib(0.55), 34.0),
            (gib(0.55), 77.0),
            (gib(0.30), 37.0),
            (gib(0.30), 60.0),
            (gib(0.15), 8.0),
            (gib(0.15), 7.0),
        ];
        let all: u64 = corpus.iter().map(|t| t.0).sum();
        let claim = need(&corpus);
        assert!(claim < all, "{claim} of {all}");
        // More than the largest test, in steps of 64 MiB from it.
        assert!(claim > gib(2.35));
        assert_eq!((claim - gib(2.35)) % (64 * MIB), 0);
        // Its budget ends the step within the longest test's time, and 64
        // MiB less does not.
        assert!(makespan(&corpus, claim) <= 947.0);
        assert!(makespan(&corpus, claim - 64 * MIB) > 947.0);
        // So it asks a node for well under the 10 GiB of all at once: the
        // nodes had 8.4 GiB available beside the check's tests, 6.4 GiB
        // beside their reserve of 2 GiB (bundle-dev-862).
        assert!(claim <= gib(6.4), "{}", report::size(claim));
        // One test: its own memory; none: nothing.
        assert_eq!(need(&[(3 * GIB, 50.0)]), 3 * GIB);
        assert_eq!(need(&[]), 0);
    }

    /// A node of the cluster of 14.12.2026: 15.35 GiB.
    const NODE_TOTAL: u64 = 16_480_854_016;

    fn node_reading(total: u64, available: u64, load: f64) -> Result<Reading, String> {
        Ok(Reading {
            total,
            available,
            threads: 20,
            load,
            cores: 20.0,
            full_cores: 20.0,
            whole_core_from: 0.0,
            overcommit: crate::processor::Overcommit::default(),
            reserved: 0,
        })
    }

    #[test]
    fn a_need_above_every_nodes_cap_is_capped_at_what_a_node_may_give() {
        // bundle-dev-877: the corpus step's need 16.0 GiB beside the node's
        // reserve of 2.0 GiB, 18.0 GiB, on nodes of 15.35 GiB, which may give
        // 13.1 GiB at the most (`cluster::node_cap`).
        let cap = cluster::node_cap(NODE_TOTAL, 2 * GIB);
        assert!(cap < 18 * GIB && cap + 2 * GIB > NODE_TOTAL - GIB, "{cap}");
        let f = floor(18 * GIB, 2 * GIB, &[NODE_TOTAL, NODE_TOTAL - GIB]);
        assert_eq!(
            f,
            Floor {
                least: cap,
                claim: cap - 2 * GIB,
                asked: Some(18 * GIB),
            }
        );
        // The queue's claim and the agents' floor are one: the claim beside
        // the reserve is the floor, within what the node may give.
        assert_eq!(f.claim + 2 * GIB, f.least);
        // A need within a node's cap stays as it is (the build's 13 GiB,
        // the corpus step's 5.6 GiB of 2.12.2026).
        for least in [13 * GIB, 5 * GIB + 600 * MIB] {
            let f = floor(least, 2 * GIB, &[NODE_TOTAL]);
            assert_eq!(f.least, least);
            assert_eq!(f.claim, least - 2 * GIB);
            assert_eq!(f.asked, None);
        }
        // No agent answered: nothing to cap by.
        assert_eq!(floor(18 * GIB, 2 * GIB, &[]).least, 18 * GIB);
    }

    #[test]
    fn a_need_above_every_nodes_cap_still_selects_a_node() {
        let f = floor(18 * GIB, 2 * GIB, &[NODE_TOTAL]);
        let quiet = f.least + 200 * MIB;
        let nodes = || {
            vec![
                (
                    node("10.0.0.2", "busy"),
                    node_reading(NODE_TOTAL, 8 * GIB, 0.30),
                ),
                (
                    node("10.0.0.3", "quiet"),
                    node_reading(NODE_TOTAL, quiet, 0.05),
                ),
            ]
        };
        // By the uncapped floor no node could ever take it.
        let (none, _) = order(nodes(), 18 * GIB);
        assert!(none.is_empty());
        // By the capped one the quiet node takes it, and the busy one is
        // left out with the capped floor as its reason.
        let (candidates, left_out) = order(nodes(), f.least);
        let hosts: Vec<&str> = candidates.iter().map(|c| c.listed.host.as_str()).collect();
        assert_eq!(hosts, ["quiet"]);
        assert_eq!(left_out.len(), 1);
        assert_eq!(left_out[0].0, "busy");
        let said = format!("less than {}", report::size(f.least));
        assert!(left_out[0].1.contains(&said), "{left_out:?}");
        assert!(!left_out[0].1.contains("18.0 GiB"), "{left_out:?}");
    }

    #[test]
    fn a_step_is_an_entry_only_a_node_runs() {
        let e = entry("corpus", 6 * GIB);
        assert_eq!(e.name, "corpus");
        assert_eq!(e.memory, 6 * GIB);
        assert!(e.node_only && !e.here && !e.ui && !e.sensitive && !e.alone);
        // As long as a long entry, so that the queue holds a node for it.
        assert!(e.wall >= schedule::LONG_WALL);
    }

    #[cfg(unix)]
    #[test]
    fn a_node_runs_one_step_at_a_time() {
        let dir =
            std::env::temp_dir().join(format!("mitcad-testrun-step-lock-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("node-a.lock");
        let first = try_lock(&path).expect("a free node's lock");
        assert!(try_lock(&path).is_none(), "a second step on the same node");
        // Also while a program another thread is starting still has its copy
        // of the file (as this one, of the same open file).
        let copy = first.file.try_clone().unwrap();
        drop(first);
        assert!(try_lock(&path).is_some(), "the node is free again");
        drop(copy);
    }
}
