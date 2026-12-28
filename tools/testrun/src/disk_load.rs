// SPDX-License-Identifier: MIT
//! What loads the shared file server's disks during a pause (mitcad#7575,
//! README.md "What loads the file server's disks"). The cluster's activity
//! log has one pressure reading per host and minute: enough to see that
//! every test waited for the file server, not what kept its disks busy.
//! The test queue's service (`queue::serve`) runs all the time on the
//! machine that serves the nodes' files, so a thread of it looks at that
//! machine's I/O pressure (`/proc/pressure/io`, one small file every
//! `LOOK_EVERY`), and only while it is high (`Pressure::high`) appends one
//! line per `WINDOW` to `state/activity.log` in the cluster's folder: what
//! the disks, the ZFS pools and datasets, the nodes (their NFS
//! connections) and the processes moved in that time.
//!
//! Everything is read without root. The kernel tells a process's bytes to
//! its own user only: the other users' processes are counted (`unread`),
//! and the kernel's NFS threads show in the bytes of the nodes' connections.
//! The kinds of bytes rank the loads among their own kind and do not add
//! up: ZFS tells a process's before compression, a pool's and a disk's are
//! as stored, and a connection's come from the cache too.
//!
//! A process that ends hands its bytes to the parent that waits for it, so
//! short-lived compilers show in their build tool; what such a child had
//! moved before the window is taken off again (`moved`).

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::cluster;
use crate::options::Options;

/// The activity log in the cluster's folder: one JSON object a line.
pub const LOG: &str = "state/activity.log";
/// How often the pressure is looked at (the kernel's own step).
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// The time one record covers while the pressure stays high.
const WINDOW: Duration = Duration::from_secs(10);
/// High pressure: this share (%) of the last 10 s some task waited for its
/// I/O, or all of them did. Over two weeks of minute samples the file
/// server was above either in 83 % of the 144 minutes in which three nodes
/// or more stood still, and in 16 % of all minutes (with `some` at 30 %: 57
/// and 11 %). `full` alone is not enough: it needs an idle processor, and in
/// one of the known pauses builds kept every thread busy (`some` 34 %,
/// `full` 0.1 %).
const HIGH_SOME: f64 = 20.0;
const HIGH_FULL: f64 = 15.0;
/// The most entries of each list in a record, and characters of a command:
/// a record is about 2 kB, so that the log's readers, which read its last
/// megabytes, still reach as far back.
const LISTED: usize = 6;
const COMMAND: usize = 100;
/// `PF_KTHREAD` of a process's flags: a thread of the kernel.
const KERNEL_THREAD: u64 = 0x0020_0000;
/// How far up a process's parents are followed.
const PARENTS: usize = 64;

/// The kernel's I/O pressure (%), means over the last 10 s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
struct Pressure {
    io_some: f64,
    io_full: f64,
}

impl Pressure {
    /// `some avg10=1.84 avg60=...` and `full avg10=...`.
    fn parse(text: &str) -> Option<Pressure> {
        let mean = |kind: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(kind)?.split_whitespace().next())?
                .strip_prefix("avg10=")?
                .parse::<f64>()
                .ok()
        };
        Some(Pressure {
            io_some: mean("some")?,
            io_full: mean("full").unwrap_or(0.0),
        })
    }

    fn high(self) -> bool {
        self.io_some >= HIGH_SOME || self.io_full >= HIGH_FULL
    }

    fn max(self, other: Pressure) -> Pressure {
        Pressure {
            io_some: self.io_some.max(other.io_some),
            io_full: self.io_full.max(other.io_full),
        }
    }
}

/// One process for good: its number and its start time.
type Id = (u32, u64);
/// Bytes read and written.
type Bytes = [u64; 2];

#[derive(Clone, Debug)]
struct Process {
    parent: u32,
    name: String,
    bytes: Bytes,
}

/// The counters at one moment; all of them only grow.
#[derive(Debug, Default)]
struct Snapshot {
    processes: BTreeMap<Id, Process>,
    /// The processes of other users, whose bytes are not told.
    unread: usize,
    /// Processes waiting for the disks at that moment, by name (the
    /// kernel's own too: `nfsd` is the nodes' work).
    waiting: BTreeMap<String, usize>,
    datasets: BTreeMap<String, Bytes>,
    pools: BTreeMap<String, Bytes>,
    /// Bytes read and written, operations, their milliseconds, and the
    /// milliseconds the disk was busy.
    disks: BTreeMap<String, [u64; 5]>,
    /// The NFS connections by the client's address and port: what the
    /// client read and wrote.
    connections: BTreeMap<String, Bytes>,
}

/// A process's name, parent, start time, state and flags of
/// `/proc/<pid>/stat` (the name in brackets may hold spaces and brackets).
fn parse_stat(text: &str) -> Option<(&str, u32, u64, &str, u64)> {
    let name = text.get(text.find('(')? + 1..text.rfind(')')?)?;
    let rest: Vec<&str> = text[text.rfind(')')? + 1..].split_whitespace().collect();
    Some((
        name,
        rest.get(1)?.parse().ok()?,
        rest.get(19)?.parse().ok()?,
        *rest.first()?,
        rest.get(6)?.parse().ok()?,
    ))
}

/// What a process had the disks read and write (`/proc/<pid>/io`; ZFS
/// counts what its cache does not hold, before compression).
fn parse_io(text: &str) -> Option<Bytes> {
    let value = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key))?
            .trim()
            .parse()
            .ok()
    };
    Some([value("read_bytes:")?, value("write_bytes:")?])
}

/// A counter of a ZFS table (`name type data`).
fn counter<'t>(text: &'t str, name: &str) -> Option<&'t str> {
    text.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        (words.next() == Some(name)).then(|| words.nth(1))?
    })
}

fn counters(text: &str, read: &str, written: &str) -> Option<Bytes> {
    let value = |name| counter(text, name)?.parse().ok();
    Some([value(read)?, value(written)?])
}

/// The whole disks of `/proc/diskstats` (partitions and loop devices say
/// the same again).
fn parse_disks(text: &str) -> BTreeMap<String, [u64; 5]> {
    text.lines()
        .filter_map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            let name = *words.get(2)?;
            let digit_last = name.ends_with(|c: char| c.is_ascii_digit());
            let whole = if name.starts_with("nvme") {
                !name.contains('p')
            } else {
                (name.starts_with("sd") || name.starts_with("vd")) && !digit_last
            };
            if !whole {
                return None;
            }
            let n = |at: usize| words.get(at)?.parse::<u64>().ok();
            // Sectors of 512 bytes.
            let values = [
                n(5)? * 512,
                n(9)? * 512,
                n(3)? + n(7)?,
                n(6)? + n(10)?,
                n(12)?,
            ];
            Some((name.to_owned(), values))
        })
        .collect()
}

/// The clients of `ss -Htni`: a line that ends in the client's address and
/// port, then an indented one with the connection's counters.
fn parse_connections(text: &str) -> BTreeMap<String, Bytes> {
    let mut found = BTreeMap::new();
    let mut client = None;
    for line in text.lines() {
        if !line.starts_with(char::is_whitespace) {
            client = line.split_whitespace().last();
            continue;
        }
        let value = |key: &str| {
            line.split_whitespace()
                .find_map(|word| word.strip_prefix(key))
                .and_then(|v| v.parse().ok())
                .unwrap_or(0)
        };
        if let Some(client) = client.take() {
            let bytes = [value("bytes_acked:"), value("bytes_received:")];
            found.insert(client.to_owned(), bytes);
        }
    }
    found
}

/// What each counter grew by, of those both snapshots have.
fn grown<const N: usize>(
    before: &BTreeMap<String, [u64; N]>,
    after: &BTreeMap<String, [u64; N]>,
) -> Vec<(String, [u64; N])> {
    after
        .iter()
        .filter_map(|(name, now)| {
            let was = before.get(name)?;
            let grown = std::array::from_fn(|i| now[i].saturating_sub(was[i]));
            Some((name.clone(), grown))
        })
        .collect()
}

/// What the processes of `after` moved since `before`. One that started in
/// between counts whole. One that ended gave all it ever moved to the
/// parent that waited for it, the nearest one still running at last: what
/// it had moved by `before` is taken off that one again.
fn moved(before: &BTreeMap<Id, Process>, after: &BTreeMap<Id, Process>) -> BTreeMap<Id, Bytes> {
    let was: HashMap<u32, Id> = before.keys().map(|id| (id.0, *id)).collect();
    let mut handed: HashMap<Id, Bytes> = HashMap::new();
    for (_, ended) in before.iter().filter(|(id, _)| !after.contains_key(*id)) {
        let mut parent = ended.parent;
        for _ in 0..PARENTS {
            let Some(id) = was.get(&parent) else { break };
            if after.contains_key(id) {
                let sum = handed.entry(*id).or_default();
                sum[0] += ended.bytes[0];
                sum[1] += ended.bytes[1];
                break;
            }
            parent = before[id].parent;
        }
    }
    after
        .iter()
        .map(|(id, process)| {
            let old = before.get(id).map_or([0; 2], |p| p.bytes);
            let more = handed.get(id).copied().unwrap_or_default();
            let bytes = std::array::from_fn(|i| process.bytes[i].saturating_sub(old[i] + more[i]));
            (*id, bytes)
        })
        .collect()
}

/// Megabytes (10^6) to one decimal: the records stay short.
fn mb(bytes: u64) -> f64 {
    (bytes as f64 / 1e5).round() / 10.0
}

/// A dataset, a pool or a node, with the megabytes it read and wrote.
#[derive(Debug, PartialEq, Serialize)]
struct Share {
    name: String,
    read: f64,
    write: f64,
}

/// The largest of them, without those that moved less than 0.1 MB.
fn shares(mut all: Vec<(String, Bytes)>) -> Vec<Share> {
    all.sort_by_key(|(_, [read, write])| std::cmp::Reverse(read + write));
    all.into_iter()
        .filter(|(_, [read, write])| read + write >= 100_000)
        .take(LISTED)
        .map(|(name, [read, write])| Share {
            name,
            read: mb(read),
            write: mb(write),
        })
        .collect()
}

#[derive(Debug, Serialize)]
struct Disk {
    name: String,
    read: f64,
    write: f64,
    ops: u64,
    /// The mean time an operation took, milliseconds.
    ms: f64,
    /// The share of the time the disk had work, %.
    busy: f64,
}

/// The processes of one name in one folder (a build's compilers).
#[derive(Debug, Serialize)]
struct Group {
    name: String,
    count: usize,
    read: f64,
    write: f64,
    folder: String,
    /// The command line of the one that moved most.
    command: String,
}

/// A line of the activity log; `t`, `src`, `ev` and `d` as in the other
/// events there.
#[derive(Debug, Serialize)]
struct Record {
    t: String,
    src: &'static str,
    ev: &'static str,
    d: String,
    host: String,
    /// The seconds the bytes below were moved in.
    secs: f64,
    /// The highest pressure seen in them.
    psi: Pressure,
    disks: Vec<Disk>,
    pools: Vec<Share>,
    datasets: Vec<Share>,
    nodes: Vec<Share>,
    /// What all the processes whose bytes are told moved.
    seen: Total,
    unread: usize,
    processes: Vec<Group>,
    waiting: BTreeMap<String, usize>,
}

/// Megabytes read and written.
#[derive(Debug, Serialize)]
struct Total {
    read: f64,
    write: f64,
}

/// JSON with a space after `:` and `,`, as the log's other writers write
/// it: its readers look for `"t": "` in the text.
struct Spaced;

impl serde_json::ser::Formatter for Spaced {
    fn begin_array_value<W: ?Sized + io::Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> io::Result<()> {
        if first {
            Ok(())
        } else {
            writer.write_all(b", ")
        }
    }

    fn begin_object_key<W: ?Sized + io::Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> io::Result<()> {
        if first {
            Ok(())
        } else {
            writer.write_all(b", ")
        }
    }

    fn begin_object_value<W: ?Sized + io::Write>(&mut self, writer: &mut W) -> io::Result<()> {
        writer.write_all(b": ")
    }
}

/// The time the pressure is high, from a snapshot on.
struct Window {
    since: Instant,
    before: Snapshot,
    peak: Pressure,
}

/// Looks at the pressure and tells the log's lines.
struct Recorder {
    /// `/proc`.
    proc: PathBuf,
    /// The server's NFS connections as `ss -Htni` prints them.
    connections: Box<dyn Fn() -> String + Send>,
    /// The cluster's node list, for the nodes' names.
    nodes: PathBuf,
    host: String,
    open: Option<Window>,
}

impl Recorder {
    /// One look: the line to write, when a window of high pressure is full
    /// or the pressure has fallen. While the pressure is low it reads
    /// nothing but the pressure.
    fn look(&mut self, now: Instant, time: &str) -> Option<String> {
        let text = fs::read_to_string(self.proc.join("pressure/io")).ok()?;
        let pressure = Pressure::parse(&text)?;
        let Some(mut window) = self.open.take() else {
            if pressure.high() {
                self.open = Some(Window {
                    since: now,
                    before: self.snapshot(),
                    peak: pressure,
                });
            }
            return None;
        };
        window.peak = window.peak.max(pressure);
        if pressure.high() && now.saturating_duration_since(window.since) < WINDOW {
            self.open = Some(window);
            return None;
        }
        let after = self.snapshot();
        let line = self.line(&window, &after, now, time);
        if pressure.high() {
            self.open = Some(Window {
                since: now,
                before: after,
                peak: pressure,
            });
        }
        line
    }

    fn read(&self, path: &str) -> Option<String> {
        let bytes = fs::read(self.proc.join(path)).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// The names in a folder of `/proc` (none when it is not there).
    fn names(&self, path: &str) -> Vec<String> {
        fs::read_dir(self.proc.join(path))
            .into_iter()
            .flatten()
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .collect()
    }

    fn snapshot(&self) -> Snapshot {
        let mut shot = Snapshot {
            disks: parse_disks(&self.read("diskstats").unwrap_or_default()),
            connections: parse_connections(&(self.connections)()),
            ..Snapshot::default()
        };
        for pid in self.names("") {
            let Ok(number) = pid.parse::<u32>() else {
                continue;
            };
            let Some(stat) = self.read(&format!("{pid}/stat")) else {
                continue;
            };
            let Some((name, parent, start, state, flags)) = parse_stat(&stat) else {
                continue;
            };
            if state == "D" {
                *shot.waiting.entry(name.to_owned()).or_default() += 1;
            }
            if flags & KERNEL_THREAD != 0 {
                continue;
            }
            match self.read(&format!("{pid}/io")).as_deref().map(parse_io) {
                Some(Some(bytes)) => {
                    let process = Process {
                        parent,
                        name: name.to_owned(),
                        bytes,
                    };
                    shot.processes.insert((number, start), process);
                }
                _ => shot.unread += 1,
            }
        }
        const ZFS: &str = "spl/kstat/zfs";
        for pool in self.names(ZFS) {
            let Some(stats) = self.read(&format!("{ZFS}/{pool}/iostats")) else {
                continue;
            };
            if let Some(bytes) = counters(&stats, "arc_read_bytes", "arc_write_bytes") {
                shot.pools.insert(pool.clone(), bytes);
            }
            for file in self.names(&format!("{ZFS}/{pool}")) {
                if !file.starts_with("objset-") {
                    continue;
                }
                let text = self
                    .read(&format!("{ZFS}/{pool}/{file}"))
                    .unwrap_or_default();
                if let (Some(name), Some(bytes)) = (
                    counter(&text, "dataset_name"),
                    counters(&text, "nread", "nwritten"),
                ) {
                    shot.datasets.insert(name.to_owned(), bytes);
                }
            }
        }
        shot
    }

    /// The nodes' names by their addresses.
    fn node_names(&self) -> HashMap<String, String> {
        let text = fs::read_to_string(&self.nodes).unwrap_or_default();
        cluster::parse_nodes(&text)
            .into_iter()
            .map(|node| (node.ip, node.host))
            .collect()
    }

    /// What each client's connections moved. A new connection counts whole,
    /// unless the first snapshot has none at all (`ss` gave no answer).
    fn clients(&self, before: &Snapshot, after: &Snapshot) -> Vec<(String, Bytes)> {
        if before.connections.is_empty() {
            return Vec::new();
        }
        let names = self.node_names();
        let mut sums: BTreeMap<String, Bytes> = BTreeMap::new();
        for (client, now) in &after.connections {
            let was = before.connections.get(client).copied().unwrap_or_default();
            let address = client.rsplit_once(':').map_or(client.as_str(), |c| c.0);
            let name = names.get(address).map_or(address, String::as_str);
            let sum = sums.entry(name.to_owned()).or_default();
            sum[0] += now[0].saturating_sub(was[0]);
            sum[1] += now[1].saturating_sub(was[1]);
        }
        sums.into_iter().collect()
    }

    /// The processes by name and working folder, the largest first.
    fn groups(&self, before: &Snapshot, after: &Snapshot) -> (Bytes, Vec<Group>) {
        #[derive(Default)]
        struct Sum {
            count: usize,
            bytes: Bytes,
            most: (u64, u32),
        }
        let mut all: Bytes = [0; 2];
        let mut sums: BTreeMap<(String, String), Sum> = BTreeMap::new();
        for (id, bytes) in moved(&before.processes, &after.processes) {
            let total = bytes[0] + bytes[1];
            if total == 0 {
                continue;
            }
            let folder = fs::read_link(self.proc.join(format!("{}/cwd", id.0)))
                .map(|f| f.display().to_string())
                .unwrap_or_default();
            let name = after.processes[&id].name.clone();
            let sum = sums.entry((name, folder)).or_default();
            sum.count += 1;
            sum.most = sum.most.max((total, id.0));
            sum.bytes[0] += bytes[0];
            sum.bytes[1] += bytes[1];
            all[0] += bytes[0];
            all[1] += bytes[1];
        }
        let mut sorted: Vec<_> = sums.into_iter().collect();
        sorted.sort_by_key(|(_, sum)| std::cmp::Reverse(sum.bytes[0] + sum.bytes[1]));
        let groups = sorted
            .into_iter()
            .take(LISTED)
            .map(|((name, folder), sum)| Group {
                name,
                count: sum.count,
                read: mb(sum.bytes[0]),
                write: mb(sum.bytes[1]),
                folder,
                command: self
                    .read(&format!("{}/cmdline", sum.most.1))
                    .unwrap_or_default()
                    .replace('\0', " ")
                    .trim()
                    .chars()
                    .take(COMMAND)
                    .collect(),
            })
            .collect();
        (all, groups)
    }

    fn line(&self, window: &Window, after: &Snapshot, now: Instant, time: &str) -> Option<String> {
        let before = &window.before;
        let secs = now
            .saturating_duration_since(window.since)
            .as_secs_f64()
            .max(0.001);
        let disks = grown(&before.disks, &after.disks)
            .into_iter()
            .filter(|(_, d)| d[2] > 0)
            .map(|(name, [read, write, ops, ms, busy])| Disk {
                name,
                read: mb(read),
                write: mb(write),
                ops,
                ms: (ms as f64 * 10.0 / ops as f64).round() / 10.0,
                busy: (busy as f64 / 10.0 / secs).round(),
            })
            .collect();
        let nodes = shares(self.clients(before, after));
        let (seen, processes) = self.groups(before, after);
        let mut waiting: Vec<_> = after.waiting.clone().into_iter().collect();
        waiting.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        waiting.truncate(LISTED);
        // In one glance: the largest process and the largest node.
        let mut summary = format!(
            "I/O pressure some {:.0} %, full {:.0} %",
            window.peak.io_some, window.peak.io_full
        );
        if let Some(p) = processes.first() {
            summary += &format!(
                "; {} x{} read {:.0} MB, wrote {:.0} MB",
                p.name, p.count, p.read, p.write
            );
        }
        if let Some(n) = nodes.first() {
            summary += &format!(
                "; {} read {:.0} MB, wrote {:.0} MB",
                n.name, n.read, n.write
            );
        }
        let record = Record {
            t: time.to_owned(),
            src: "disk-load",
            ev: "high",
            d: summary,
            host: self.host.clone(),
            secs: (secs * 10.0).round() / 10.0,
            psi: window.peak,
            disks,
            pools: shares(grown(&before.pools, &after.pools)),
            datasets: shares(grown(&before.datasets, &after.datasets)),
            nodes,
            seen: Total {
                read: mb(seen[0]),
                write: mb(seen[1]),
            },
            unread: after.unread,
            processes,
            waiting: waiting.into_iter().collect(),
        };
        let mut line = Vec::new();
        record
            .serialize(&mut serde_json::Serializer::with_formatter(
                &mut line, Spaced,
            ))
            .ok()?;
        line.push(b'\n');
        String::from_utf8(line).ok()
    }
}

/// The established connections to this machine's NFS service with their
/// counters (`ss` of iproute2, which needs no root for them).
fn nfs_connections() -> String {
    Command::new("ss")
        .args(["-Htni", "state", "established", "sport", "=", ":2049"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

/// The local time as the log's other lines have it.
fn local_time() -> String {
    // SAFETY: `tm` is plain data, and both calls only write to what they
    // are given.
    let parts = unsafe {
        let mut parts: libc::tm = std::mem::zeroed();
        let now = libc::time(std::ptr::null_mut());
        libc::localtime_r(&now, &mut parts);
        parts
    };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        parts.tm_year + 1900,
        parts.tm_mon + 1,
        parts.tm_mday,
        parts.tm_hour,
        parts.tm_min,
        parts.tm_sec
    )
}

/// Starts the recorder beside the queue's service, on a thread of its own
/// that ends with it: a read that waits for the disks holds no decision of
/// the queue. Nothing without a cluster's folder that has a `state` folder,
/// or without the kernel's pressure files (macOS).
pub fn start(o: &Options) {
    let proc = PathBuf::from("/proc");
    let Some(dir) = cluster::folder(o.cluster.as_deref()).filter(|_| !o.no_cluster) else {
        return;
    };
    let log = dir.join(LOG);
    if !log.parent().is_some_and(Path::is_dir) || !proc.join("pressure/io").is_file() {
        return;
    }
    let mut recorder = Recorder {
        proc,
        connections: Box::new(nfs_connections),
        nodes: dir.join(cluster::NODES),
        host: crate::backtrace::host(),
        open: None,
    };
    let started = std::thread::Builder::new()
        .name("disk-load".to_owned())
        .spawn(move || {
            loop {
                std::thread::sleep(LOOK_EVERY);
                let Some(line) = recorder.look(Instant::now(), &local_time()) else {
                    continue;
                };
                // One write for the whole line: other programs append too.
                let written = fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open(&log)
                    .and_then(|mut file| file.write_all(line.as_bytes()));
                if let Err(e) = written {
                    eprintln!("testrun: cannot write {}: {e}", log.display());
                }
            }
        });
    if let Err(e) = started {
        eprintln!("testrun: the disks' load is not recorded: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// A made-up `/proc` of the file server.
    struct Server {
        root: PathBuf,
        start: Instant,
        recorder: Recorder,
    }

    impl Server {
        fn new() -> Server {
            let root = std::env::temp_dir()
                .join(format!("mitcad-testrun-disk-load-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(root.join("proc")).unwrap();
            fs::write(
                root.join("nodes.txt"),
                "10.0.0.7 aa:bb:cc:dd:ee:07 node-7 2026-12-28T00:00:00\n",
            )
            .unwrap();
            let connections = root.join("connections");
            let recorder = Recorder {
                proc: root.join("proc"),
                connections: Box::new(move || fs::read_to_string(&connections).unwrap_or_default()),
                nodes: root.join("nodes.txt"),
                host: "server".to_owned(),
                open: None,
            };
            Server {
                root,
                start: Instant::now(),
                recorder,
            }
        }

        fn put(&self, path: &str, text: &str) {
            let path = self.root.join("proc").join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        fn process(&self, pid: u32, name: &str, state: &str, megabytes: Option<Bytes>) {
            self.put(
                &format!("{pid}/stat"),
                &format!("{pid} ({name}) {state} 1 1 1 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 500 0 0"),
            );
            self.put(
                &format!("{pid}/cmdline"),
                &format!("/usr/bin/{name}\0--all\0"),
            );
            if let Some([read, write]) = megabytes {
                self.put(
                    &format!("{pid}/io"),
                    &format!("rchar: 5\nread_bytes: {read}000000\nwrite_bytes: {write}000000\n"),
                );
            }
        }

        /// The counters after so many megabytes, all of them reads.
        fn moved(&self, megabytes: u64) {
            self.process(40, "copy tool", "D", Some([1000 + megabytes, 7]));
            self.process(41, "database", "S", None);
            self.put(
                "diskstats",
                &format!(
                    "8 0 sda {ops} 0 {sectors} {ms} 0 0 0 0 0 {busy} 0\n\
                     8 1 sda1 {ops} 0 {sectors} {ms} 0 0 0 0 0 {busy} 0\n",
                    ops = 100 + megabytes,
                    sectors = megabytes * 1_000_000 / 512,
                    ms = megabytes * 4,
                    busy = megabytes * 10,
                ),
            );
            self.put(
                "spl/kstat/zfs/tank/iostats",
                &format!(
                    "84 1 0x01\nname type data\narc_read_bytes 4 {megabytes}000000\narc_write_bytes 4 9\n"
                ),
            );
            self.put(
                "spl/kstat/zfs/tank/objset-0x36",
                &format!(
                    "name type data\ndataset_name 7 tank/work\nnwritten 4 9\nnread 4 {megabytes}000000\n"
                ),
            );
            fs::write(
                self.root.join("connections"),
                format!(
                    "0 0 10.0.0.1:2049 10.0.0.7:695\n\t cubic bytes_acked:{megabytes}000000 bytes_received:5\n"
                ),
            )
            .unwrap();
        }

        /// A look so many seconds from the start.
        fn look(&mut self, second: u64, some: &str, full: &str) -> Option<Value> {
            self.put(
                "pressure/io",
                &format!(
                    "some avg10={some} avg60=1.00 total=9\nfull avg10={full} avg60=0.00 total=9\n"
                ),
            );
            let line = self.recorder.look(
                self.start + Duration::from_secs(second),
                "2026-12-28T02:00:59",
            )?;
            // As the log's readers look for it, and one line.
            assert!(line.starts_with(r#"{"t": "2026-12-28T02:00:59", "src": "disk-load", "#));
            assert_eq!(line.find('\n'), Some(line.len() - 1));
            Some(serde_json::from_str(&line).unwrap())
        }
    }

    /// The known pauses: one with `full` high, one with the processor busy
    /// (`some` alone).
    #[test]
    fn the_disks_load_is_recorded_while_the_pressure_is_high_and_only_then() {
        let mut server = Server::new();
        server.moved(0);
        assert_eq!(server.look(0, "12.00", "7.00"), None);
        server.moved(500);
        assert_eq!(server.look(20, "19.00", "14.00"), None);
        // High: from here on, a record once 10 s are full.
        assert_eq!(server.look(22, "33.99", "0.13"), None);
        server.moved(700);
        assert_eq!(server.look(24, "48.34", "27.00"), None);
        server.moved(1500);
        let record = server.look(32, "40.00", "20.00").unwrap();
        assert_eq!(record["ev"], "high");
        assert_eq!(record["host"], "server");
        assert_eq!(record["secs"], 10.0);
        assert_eq!(
            record["psi"],
            serde_json::json!({"io_some": 48.34, "io_full": 27.0})
        );
        assert_eq!(
            record["processes"],
            serde_json::json!([{"name": "copy tool", "count": 1, "read": 1000.0, "write": 0.0,
                "folder": "", "command": "/usr/bin/copy tool --all"}])
        );
        assert_eq!(record["unread"], 1);
        assert_eq!(record["waiting"], serde_json::json!({"copy tool": 1}));
        let share = |name| serde_json::json!([{"name": name, "read": 1000.0, "write": 0.0}]);
        assert_eq!(record["datasets"], share("tank/work"));
        assert_eq!(record["pools"], share("tank"));
        assert_eq!(record["nodes"], share("node-7"));
        assert_eq!(
            record["disks"],
            serde_json::json!([{"name": "sda", "read": 1000.0, "write": 0.0, "ops": 1000,
                "ms": 4.0, "busy": 100.0}])
        );
        // It falls: what was moved until then, then nothing more.
        server.moved(1600);
        let last = server.look(36, "18.00", "3.00").unwrap();
        assert_eq!(last["secs"], 4.0);
        assert_eq!(last["processes"][0]["read"], 100.0);
        server.moved(9000);
        assert_eq!(server.look(38, "10.00", "1.00"), None);
        assert_eq!(server.look(60, "2.00", "0.00"), None);
        let _ = fs::remove_dir_all(&server.root);
    }

    #[test]
    fn a_child_that_ended_adds_only_what_it_moved_in_the_window() {
        let process = |parent, read| Process {
            parent,
            name: "p".to_owned(),
            bytes: [read, 0],
        };
        // A build tool (10), its shell (11) and a compiler (12) that had
        // read 900 before and 50 more until it ended with its shell.
        let before = BTreeMap::from([
            ((10, 1), process(1, 100)),
            ((11, 2), process(10, 5)),
            ((12, 3), process(11, 900)),
        ]);
        let after = BTreeMap::from([
            ((10, 1), process(1, 100 + 5 + 950 + 20)),
            // The compiler's number again, another process.
            ((12, 9), process(10, 30)),
        ]);
        assert_eq!(
            moved(&before, &after),
            BTreeMap::from([((10, 1), [70, 0]), ((12, 9), [30, 0])])
        );
    }
}
