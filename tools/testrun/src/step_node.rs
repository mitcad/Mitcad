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
//! memory available, then the first listed.
//!
//! On the node the command runs in a systemd scope with a memory limit
//! (`--node-memory`, else the node's memory less its reserve,
//! `cluster::node_cap`), through the node's side of a test
//! (`remote::node_exec`). Its environment is the runner's, with what makes
//! the step there as here (`step_env`): distcc's hosts with the node itself
//! as `localhost`, ccache's folder and size as this machine uses them, and
//! cargo's jobs within the limit.
//!
//! Exit `remote::LOST_EXIT` (75) when the step did not run on a node or must
//! run again: no cluster, its switch off, no free node, ssh failing or the
//! node lost (ssh 255, no answer), or the command killed there for memory.
//! The caller then runs it here; the reason is on the standard error.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

use crate::cluster::{self, Listed, Reading};
use crate::options::Options;
use crate::remote::{End, Job, LOST_EXIT, Remote};
use crate::report;
use crate::sys::Spec;

/// The memory a node must have available to take a step.
pub const DEFAULT_LEAST: u64 = 13 << 30;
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
pub fn distcc_hosts_for(hosts: &str, ip: &str, name: &str) -> String {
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
/// jobs within the memory limit (`cargo_jobs_within`).
fn step_env(node: &Candidate, limit: u64) -> Vec<(String, String)> {
    let mut env = Vec::new();
    if let Some(hosts) = distcc_hosts_here() {
        env.push((
            "DISTCC_HOSTS".to_owned(),
            distcc_hosts_for(&hosts, &node.listed.ip, &node.listed.host),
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

/// A node's lock, held while the step runs on it; released when the
/// process ends.
pub struct NodeLock {
    _file: File,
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
    taken.then_some(NodeLock { _file: file })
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
    let Some(listed) = cluster::switched_on(&dir) else {
        return here("the cluster's switch is off");
    };
    let (listed, mut left_out) = cluster::keep_out(listed, &o.no_nodes);
    if listed.is_empty() {
        return here("no node listed");
    }
    let asked = readings(&listed);
    let (candidates, skipped) = order(listed.into_iter().zip(asked).collect(), o.node_least);
    left_out.extend(skipped);
    let locks = dir.join(LOCKS);
    let _ = fs::create_dir_all(&locks);
    let mut taken = None;
    for candidate in candidates {
        let path = locks.join(format!(
            "{}.lock",
            cluster::file_name(&candidate.listed.host)
        ));
        match try_lock(&path) {
            Some(lock) => {
                taken = Some((candidate, lock));
                break;
            }
            None => left_out.push((candidate.listed.host, "runs another step".to_owned())),
        }
    }
    let Some((node, _lock)) = taken else {
        let reasons: Vec<String> = left_out.iter().map(|(h, r)| format!("{h}: {r}")).collect();
        return here(&format!("no free node ({})", reasons.join("; ")));
    };
    let limit = o
        .node_memory
        .unwrap_or_else(|| cluster::node_cap(node.reading.total, o.node_reserve));
    let host = node.listed.host.clone();
    eprintln!(
        "{SAID}on {host} ({}): {} threads, {} of {} available, CPU {:.0} %, memory limit {}",
        node.listed.ip,
        node.reading.threads,
        report::size(node.reading.available),
        report::size(node.reading.total),
        node.reading.load * 100.0,
        report::size(limit)
    );
    let spec = Spec {
        program: program.clone(),
        args: args.to_vec(),
        log: log.clone(),
        limit: Some(limit),
        seq: u64::from(std::process::id()),
        cgroup: o.cgroups,
        env: step_env(&node, limit),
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
            distcc_hosts_for(hosts, "10.0.0.3", "node-3"),
            "10.0.0.2/16,lzo localhost/16 10.0.0.4,lzo"
        );
        // By its name, with a user and a port.
        assert_eq!(
            distcc_hosts_for("@me@node-3:3632/8 other/4", "10.0.0.3", "node-3"),
            "localhost/8 other/4"
        );
        // Not listed: localhost first; this machine's localhost and the
        // options kept apart.
        assert_eq!(
            distcc_hosts_for(
                "--randomize localhost/4 10.0.0.2/16,lzo",
                "10.0.0.9",
                "node-9"
            ),
            "localhost --randomize 10.0.0.2/16,lzo"
        );
        assert_eq!(distcc_hosts_for("", "10.0.0.9", "node-9"), "localhost");
    }

    #[test]
    fn cargo_jobs_stay_within_the_limit() {
        assert_eq!(cargo_jobs_within(8, 54 << 30, 3072), 8);
        assert_eq!(cargo_jobs_within(8, 12 << 30, 3072), 4);
        assert_eq!(cargo_jobs_within(8, 1 << 30, 3072), 1);
        assert_eq!(cargo_jobs_within(0, 54 << 30, 3072), 1);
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
        drop(first);
        assert!(try_lock(&path).is_some(), "the node is free again");
    }
}
