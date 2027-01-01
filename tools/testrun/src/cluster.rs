// SPDX-License-Identifier: MIT
//! Cluster nodes (mitcad#2843, README.md "Cluster nodes"): with the
//! cluster's folder named (`--cluster DIR`, else `MITCAD_CLUSTER`), its
//! switch on (the file `DIR/enabled`) and nodes listed (`DIR/nodes.txt`,
//! lines `ip mac hostname seen`), `--schedule` runs tests on the nodes
//! beside the machine of the run: over ssh (`remote`), in the same working
//! folder (the build tree is on the shared file system at the same path),
//! each placed by its predicted memory and cores within the node's budget
//! (its available memory from the node's agent, `http://<ip>:9101/`, less a
//! reserve) and what its processor runs at full speed (`Reading::cores`,
//! mitcad#4938: its performance cores, a share for each second thread and
//! each efficiency core, `processor`), its CPU gate applied to that.
//! Without the folder, with the switch off or without a node that answers,
//! the run is as without this module.
//!
//! The decisions are pure functions here (`may_leave`, `node_budget`,
//! `place`); the runner keeps the nodes' state (`Cluster`).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::options::FREE_CAP;
use crate::processor::{self, Processor};
use crate::profile::Prediction;
use crate::remote;
use crate::schedule::{self, Candidate, Limits, Now, Refusal, Running};

/// The switch: the cluster is used only while this file is in its folder.
pub const SWITCH: &str = "enabled";
/// The nodes, a line each: `ip mac hostname seen`.
pub const NODES: &str = "nodes.txt";
/// The variable naming the cluster's folder when `--cluster` is not given.
pub const VARIABLE: &str = "MITCAD_CLUSTER";
/// The port of a node's agent (its memory, threads and load as JSON).
pub const AGENT_PORT: u16 = 9101;
/// The variable naming another port of the nodes' agents (the runs with
/// fake nodes of `tests/runs/cluster_nodes.rs`).
pub const AGENT_PORT_VARIABLE: &str = "MITCAD_CLUSTER_AGENT_PORT";
/// The variable that keeps the old placement, as `--local-first`
/// (mitcad#2870); `tools/check-all.sh`'s UI step reads it too.
pub const LOCAL_FIRST_VARIABLE: &str = "MITCAD_CLUSTER_LOCAL_FIRST";
/// How often a node's agent is asked.
const AGENT_EVERY: Duration = Duration::from_secs(1);
/// How long a node's agent may take to answer.
const AGENT_TIMEOUT: Duration = Duration::from_millis(800);
/// A node whose agent has not answered for this long has stopped
/// answering: it is left out, its running tests run again here.
pub const SILENT: Duration = Duration::from_secs(20);
/// The agent samples every 2 s: a test started less than this before a
/// reading is not yet in its available memory.
pub const AGENT_LAG: Duration = Duration::from_secs(3);
/// How long the nodes get to run the probe at the start.
pub const PROBE_WAIT: Duration = Duration::from_secs(30);
/// The memory a node keeps for itself when `--node-reserve` is not given.
pub const DEFAULT_RESERVE: u64 = 2 << 30;

/// A node as `nodes.txt` lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub ip: String,
    pub mac: String,
    pub host: String,
    pub seen: String,
}

/// The lines of `nodes.txt`: `ip mac hostname seen`; a line without a
/// hostname is named by its address. Empty lines and `#` comments are
/// left out, and a second line of the same address.
pub fn parse_nodes(text: &str) -> Vec<Listed> {
    let mut nodes: Vec<Listed> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        let ip = fields[0].to_owned();
        if nodes.iter().any(|n| n.ip == ip) {
            continue;
        }
        let field = |i: usize| fields.get(i).map_or("", |f| f).to_owned();
        let host = fields
            .get(2)
            .map_or_else(|| ip.clone(), |h| (*h).to_owned());
        nodes.push(Listed {
            mac: field(1),
            seen: field(3),
            host,
            ip,
        });
    }
    nodes
}

/// The cluster's folder: `--cluster`, else `MITCAD_CLUSTER`; None without
/// either.
pub fn folder(option: Option<&Path>) -> Option<PathBuf> {
    option.map(Path::to_owned).or_else(|| {
        std::env::var_os(VARIABLE)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    })
}

/// The port the nodes' agents answer on: `MITCAD_CLUSTER_AGENT_PORT`, else
/// `AGENT_PORT`.
pub fn agent_port() -> u16 {
    std::env::var(AGENT_PORT_VARIABLE)
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(AGENT_PORT)
}

/// Whether a value of `MITCAD_CLUSTER_LOCAL_FIRST` asks for the old
/// placement: anything but empty, `0`, `no`, `off` or `false`.
pub fn switch_value(value: Option<&str>) -> bool {
    value.is_some_and(|v| {
        let v = v.trim().to_ascii_lowercase();
        !matches!(v.as_str(), "" | "0" | "no" | "off" | "false")
    })
}

/// The placement of a run (mitcad#2870): the old one, this machine first
/// and a node only when nothing more starts here, with `--local-first` or
/// `MITCAD_CLUSTER_LOCAL_FIRST`; else the nodes first.
pub fn local_first(option: bool) -> bool {
    option || switch_value(std::env::var(LOCAL_FIRST_VARIABLE).ok().as_deref())
}

/// The run's line on its placement (mitcad#2870).
pub fn placement_line(local_first: bool) -> &'static str {
    if local_first {
        "Placement: this machine first, a node only when nothing more starts here (--local-first)"
    } else {
        "Placement: the nodes first; this machine runs what cannot go to a node and what no node takes now"
    }
}

/// The listed nodes when the switch is on, without those the cluster's
/// watch keeps out (`DIR/state/kept-out`, `read_kept_out`); None while it
/// is off.
pub fn switched_on(dir: &Path) -> Option<Vec<Listed>> {
    switched_on_with_kept_out(dir).map(|(listed, _)| listed)
}

/// The nodes that take work and those left out, each with the reason.
pub type Split = (Vec<Listed>, Vec<(String, String)>);

/// The listed nodes when the switch is on, without those kept out by the
/// cluster's watch, and those kept out with the reason; None while it is
/// off.
pub fn switched_on_with_kept_out(dir: &Path) -> Option<Split> {
    listed_when_on(dir).map(|listed| without_kept_out(listed, &read_kept_out(dir)))
}

/// Every listed node when the switch is on, those kept out by the
/// cluster's watch included (a caller that reads `KEPT_OUT` again while
/// it waits); None while it is off.
pub fn listed_when_on(dir: &Path) -> Option<Vec<Listed>> {
    if !dir.join(SWITCH).is_file() {
        return None;
    }
    let text = std::fs::read_to_string(dir.join(NODES)).unwrap_or_default();
    Some(parse_nodes(&text))
}

/// The nodes the cluster's watch keeps out (mitcad_private#374): a node
/// whose NFS session is squeezed or whose I/O stalled gets nothing new
/// until it has been drained, reset and found healthy again.
pub const KEPT_OUT: &str = "state/kept-out";
/// How often a run reads `KEPT_OUT` again (as the queue reads `NODES`).
pub const KEPT_OUT_EVERY: Duration = Duration::from_secs(30);

/// A node kept out by the cluster's watch: its address and the rest of its
/// line (when and why, as the watch wrote it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptOut {
    pub ip: String,
    pub note: String,
}

/// The lines of `KEPT_OUT`: `ip since reason...` (the address first, the
/// rest free text). Empty lines and `#` comments are left out, and a
/// second line of the same address.
pub fn parse_kept_out(text: &str) -> Vec<KeptOut> {
    let mut kept: Vec<KeptOut> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (ip, note) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if kept.iter().any(|k| k.ip == ip) {
            continue;
        }
        kept.push(KeptOut {
            ip: ip.to_owned(),
            note: note.trim().to_owned(),
        });
    }
    kept
}

/// The nodes the cluster's watch keeps out now; an unreadable or missing
/// file keeps none out.
pub fn read_kept_out(dir: &Path) -> Vec<KeptOut> {
    std::fs::read_to_string(kept_out_file(dir))
        .map(|text| parse_kept_out(&text))
        .unwrap_or_default()
}

/// Where the folder's `KEPT_OUT` is: in the folder itself when it is
/// there; else, when the folder's switch is a link (a cluster folder of
/// its own, such as the release build's, whose `enabled` links to the
/// cluster's), in the folder the switch links into, which the watch keeps.
pub fn kept_out_file(dir: &Path) -> PathBuf {
    let own = dir.join(KEPT_OUT);
    if own.exists() {
        return own;
    }
    match std::fs::read_link(dir.join(SWITCH)) {
        Ok(target) => dir
            .join(target)
            .parent()
            .map_or(own, |real| real.join(KEPT_OUT)),
        Err(_) => own,
    }
}

/// Why a node kept out by the watch takes nothing new.
pub fn kept_out_reason(kept: &KeptOut) -> String {
    if kept.note.is_empty() {
        format!("kept out by the cluster's watch ({KEPT_OUT})")
    } else {
        format!(
            "kept out by the cluster's watch ({KEPT_OUT}: {})",
            kept.note
        )
    }
}

/// The listed nodes without those kept out by the watch (by address or
/// name), and those kept out with the reason.
pub fn without_kept_out(listed: Vec<Listed>, kept: &[KeptOut]) -> Split {
    let mut taking = Vec::new();
    let mut left_out = Vec::new();
    for node in listed {
        match kept.iter().find(|k| k.ip == node.ip || k.ip == node.host) {
            Some(k) => left_out.push((node.host, kept_out_reason(k))),
            None => taking.push(node),
        }
    }
    (taking, left_out)
}

/// A node's agent's reading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub total: u64,
    pub available: u64,
    pub threads: usize,
    /// The CPU load, 0 to 1 (the share of its threads busy).
    pub load: f64,
    /// What the node runs at full speed, in threads' worth (mitcad#4938,
    /// `processor::Processor::capacity`): its tests' predicted cores and
    /// its busy threads are booked against this, not against its threads.
    /// Its threads while its processor is not known (`Agent::reading`).
    pub cores: f64,
    /// What it runs with one thread on each core, in threads' worth
    /// (mitcad#4906, `processor::Processor::whole_cores`): its CPU gate
    /// while a long entry runs there (`schedule::whole_cores`). `cores`
    /// while its processor is not known.
    pub full_cores: f64,
    /// From which predicted wall time an entry that is not a UI entry
    /// keeps a whole core on the node (mitcad#4906, the cluster folder's
    /// `processor::Shares::whole_core_from`, `node_limits`); 0 while not
    /// set: the long entries only (`schedule::LONG_WALL`).
    pub whole_core_from: f64,
    /// The tests at once and the CPU gate the cluster's folder sets for its
    /// nodes (W-133, `with_processor`, `node_limits`).
    pub overcommit: processor::Overcommit,
    /// What the agent's `mem.reserved_unused` took off `available`
    /// (`parse_reading`, bytes): the room the node's compile scopes and
    /// distcc's jobs may still grow into, 0 while nothing compiles there.
    /// A reading with some is no idle reading of the node
    /// (`queue::IdleMemory`, mitcad#5631).
    pub reserved: u64,
}

impl Reading {
    /// The node's load as a share of `cores` (0 to 1): its busy threads
    /// (`load` of its threads) over what it runs at full speed.
    pub fn cpu_share(&self) -> f64 {
        (self.load * self.threads as f64 / self.cores.max(1.0)).clamp(0.0, 1.0)
    }
}

/// The agent's JSON: `mem.total`, `mem.available` (bytes), `cores` (a
/// load per thread) and `cpu` (the load in percent).
///
/// `mem.reserved_unused` (bytes) is what the node's compile and import
/// scopes (node-run.sh's `run-p*-i*.scope` with a `MemoryMax`) may still
/// grow into: in the kernel's available memory now, but not free for tests,
/// so it is taken off `available` (owner 7.12.2026: compile jobs grew to
/// 10-13 GB beside tests placed on their early, small size, and the nodes
/// thrashed). An older agent without it counts as 0.
pub fn parse_reading(json: &str) -> Result<Reading, String> {
    let root: Value =
        serde_json::from_str(json).map_err(|e| format!("the agent's JSON does not parse: {e}"))?;
    let memory = |key: &str| root["mem"][key].as_u64();
    let (Some(total), Some(available)) = (memory("total"), memory("available")) else {
        return Err("the agent tells no memory (not sampled yet)".to_owned());
    };
    let reserved = memory("reserved_unused").unwrap_or(0);
    let available = available.saturating_sub(reserved);
    let threads = root["cores"].as_array().map_or(0, Vec::len);
    if threads == 0 {
        return Err("the agent tells no threads".to_owned());
    }
    let load = root["cpu"].as_f64().unwrap_or(0.0) / 100.0;
    Ok(Reading {
        total,
        available,
        threads,
        load: load.clamp(0.0, 1.0),
        cores: threads as f64,
        full_cores: threads as f64,
        whole_core_from: 0.0,
        overcommit: processor::Overcommit::default(),
        reserved,
    })
}

/// The reading with the node's processor (mitcad#4938): `cores` its
/// capacity with the shares when the processor read has as many threads as
/// the agent tells (another count is another machine's, or threads taken
/// offline since: its threads then); and from which predicted wall time an
/// entry keeps a whole core there (mitcad#4906, the shares'
/// `whole_core_from`; with its threads counted the whole cores are its
/// threads, so that changes nothing).
pub fn with_processor(
    reading: Reading,
    processor: Option<&Processor>,
    shares: processor::Shares,
) -> Reading {
    let (cores, full_cores) = match processor {
        Some(p) if p.threads == reading.threads => (p.capacity(shares), p.whole_cores(shares)),
        _ => (reading.threads as f64, reading.threads as f64),
    };
    Reading {
        cores,
        full_cores,
        whole_core_from: shares.whole_core_from,
        overcommit: shares.overcommit,
        ..reading
    }
}

/// The body of an HTTP response.
fn body(response: &str) -> Result<&str, String> {
    let status = response.lines().next().unwrap_or_default();
    if !status
        .split_whitespace()
        .nth(1)
        .is_some_and(|code| code == "200")
    {
        return Err(format!("the agent answered {}", status.trim()));
    }
    response
        .split_once("\r\n\r\n")
        .map(|(_, body)| body)
        .ok_or_else(|| "the agent's answer has no body".to_owned())
}

/// Asks a node's agent for its reading.
pub fn fetch(ip: &str, port: u16, timeout: Duration) -> Result<Reading, String> {
    let address: SocketAddr = format!("{ip}:{port}")
        .parse()
        .map_err(|e| format!("not an address {ip}: {e}"))?;
    let mut stream = TcpStream::connect_timeout(&address, timeout).map_err(|e| e.to_string())?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let request = format!("GET / HTTP/1.0\r\nHost: {ip}\r\nConnection: close\r\n\r\n");
    stream
        .write_all(request.as_bytes())
        .map_err(|e| e.to_string())?;
    let mut response = String::new();
    stream
        .read_to_string(&mut response)
        .map_err(|e| e.to_string())?;
    parse_reading(body(&response)?)
}

/// What a node's agent told last: its last reading and when it came, and
/// why it did not answer last.
#[derive(Clone, Debug, Default)]
struct Told {
    reading: Option<(Instant, Reading)>,
    error: Option<String>,
    /// The node's processor (mitcad#4938): the probe's (`set_processor`)
    /// or read over ssh (`read_processor`); None while not known.
    processor: Option<Processor>,
    /// While the processor is read over ssh: since when.
    reading_processor: Option<Instant>,
    shares: processor::Shares,
}

/// How long a node's processor may take to be read over ssh
/// (`Agent::read_processor`): ssh's connection timeout (5 s) and the
/// command's moment. A node whose read ends without one counts its
/// threads; the read is tried again `PROCESSOR_AGAIN` later.
pub const PROCESSOR_WAIT: Duration = Duration::from_secs(8);
/// After a failed read of a node's processor, when it is read again.
const PROCESSOR_AGAIN: Duration = Duration::from_secs(60);
/// How often a node's processor is read at most over ssh, failed reads.
const PROCESSOR_TRIES: usize = 5;

/// A node's agent asked in a thread of its own.
#[derive(Clone)]
pub struct Agent {
    last: Arc<Mutex<Told>>,
}

impl Agent {
    pub fn start(ip: String) -> Agent {
        let agent = Agent {
            last: Arc::new(Mutex::new(Told::default())),
        };
        let shared = Arc::clone(&agent.last);
        thread::spawn(move || {
            loop {
                let reading = fetch(&ip, agent_port(), AGENT_TIMEOUT);
                if let Ok(mut last) = shared.lock() {
                    match reading {
                        Ok(reading) => {
                            last.reading = Some((Instant::now(), reading));
                            last.error = None;
                        }
                        Err(e) => last.error = Some(e),
                    }
                }
                // The runner gave the node up: no more asking.
                if Arc::strong_count(&shared) == 1 {
                    return;
                }
                thread::sleep(AGENT_EVERY);
            }
        });
        agent
    }

    /// The last reading and when it came, with the node's processor and
    /// the shares (`with_processor`).
    pub fn reading(&self) -> Option<(Instant, Reading)> {
        self.last.lock().ok().and_then(|last| {
            last.reading.map(|(at, reading)| {
                (
                    at,
                    with_processor(reading, last.processor.as_ref(), last.shares),
                )
            })
        })
    }

    /// The node's processor, None while not known.
    pub fn processor(&self) -> Option<Processor> {
        self.last.lock().ok().and_then(|last| last.processor)
    }

    /// Sets the node's processor (the probe's, `remote::probe`).
    pub fn set_processor(&self, processor: Option<Processor>) {
        if let Ok(mut last) = self.last.lock() {
            last.processor = processor;
        }
    }

    /// Sets the shares its processor's capacity is counted with (the
    /// cluster folder's, `processor::read_shares`).
    pub fn set_shares(&self, shares: processor::Shares) {
        if let Ok(mut last) = self.last.lock() {
            last.shares = shares;
        }
    }

    /// Reads the node's processor over ssh in a thread of its own
    /// (`processor::DUMP_COMMAND`; the queue's service, which runs no
    /// probe), again `PROCESSOR_AGAIN` after a failed read, at most
    /// `PROCESSOR_TRIES` times; it stops once the agent is given up.
    pub fn read_processor(&self, ip: String) {
        let weak = Arc::downgrade(&self.last);
        if let Ok(mut last) = self.last.lock() {
            last.reading_processor = Some(Instant::now());
        }
        thread::spawn(move || {
            for _ in 0..PROCESSOR_TRIES {
                let read = remote::ssh(&ip)
                    .arg(processor::DUMP_COMMAND)
                    .stdin(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .output()
                    .ok()
                    .and_then(|out| processor::parse_dump(&String::from_utf8_lossy(&out.stdout)));
                let Some(shared) = weak.upgrade() else {
                    return;
                };
                if let Ok(mut last) = shared.lock() {
                    last.reading_processor = None;
                    if read.is_some() {
                        last.processor = read;
                        return;
                    }
                }
                drop(shared);
                thread::sleep(PROCESSOR_AGAIN);
            }
        });
    }

    /// Whether its processor is being read over ssh, for less than
    /// `PROCESSOR_WAIT` (the queue's service places nothing on the node
    /// meanwhile, so that its first tests are booked by its processor).
    pub fn processor_pending(&self, now: Instant) -> bool {
        self.last.lock().ok().is_some_and(|last| {
            last.processor.is_none()
                && last
                    .reading_processor
                    .is_some_and(|since| now.saturating_duration_since(since) < PROCESSOR_WAIT)
        })
    }

    /// Why the agent did not answer last.
    pub fn error(&self) -> Option<String> {
        self.last.lock().ok().and_then(|last| last.error.clone())
    }
}

/// Whether a node has stopped answering: no reading for `SILENT` (since
/// the run started using it, when it never answered).
pub fn silent(last: Option<Instant>, since: Instant, now: Instant) -> bool {
    now.saturating_duration_since(last.unwrap_or(since)) >= SILENT
}

/// The most a node's tests may predict: `FREE_CAP` of its memory, and
/// never into its reserve.
pub fn node_cap(total: u64, reserve: u64) -> u64 {
    ((total as f64 * FREE_CAP) as u64).min(total.saturating_sub(reserve))
}

/// The room of the smallest of the nodes read (mitcad#4802): the fewest
/// cores (`Reading::cores`, whole ones, mitcad#4938) and the smallest
/// `node_cap`, which a test that waits for a node
/// (`--node-only`) is planned within so that any node may take it. None
/// without a reading.
pub fn smallest_room<'r>(
    readings: impl IntoIterator<Item = &'r Reading>,
    reserve: u64,
) -> Option<crate::corpus::Room> {
    readings
        .into_iter()
        .map(|r| crate::corpus::Room {
            cores: (r.cores.floor() as usize).clamp(1, r.threads.max(1)),
            memory: node_cap(r.total, reserve),
        })
        .reduce(|a, b| crate::corpus::Room {
            cores: a.cores.min(b.cores),
            memory: a.memory.min(b.memory),
        })
}

/// A node's memory budget now (as `--memory-budget free` on the machine of
/// the run): its running tests' predicted memory plus its available
/// memory less the reserve, less the predictions of the tests started on
/// it since the reading (`unseen`: not yet in it), at most `node_cap`.
pub fn node_budget(reading: &Reading, reserve: u64, running_memory: u64, unseen: u64) -> u64 {
    schedule::free_budget(
        node_cap(reading.total, reserve),
        running_memory,
        unseen,
        Some(reading.available),
        reserve,
    )
}

/// What a test may predict at most on a node for "a node could take it"
/// (`may_leave`, `stays_here`; mitcad#5656): what the node can give once
/// it is idle, its `node_cap` or, where lower, the budget it had while it
/// ran nothing (`idle_available`: the smallest available memory an idle
/// reading of it showed; None while none is known). An idle node of 16 GiB
/// reads about 13.3 to 13.6 GiB available, so its budget is about 11.3 to
/// 11.6 GiB against a cap of 13.6 GiB: a rerun predicted between the two
/// waited for an idle node (`here_first`) that never admitted it
/// (`schedule::admit_node`), and the run hung with its last test waiting.
pub fn idle_cap(reading: &Reading, reserve: u64, idle_available: Option<u64>) -> u64 {
    let cap = node_cap(reading.total, reserve);
    idle_available.map_or(cap, |available| {
        let idle = Reading {
            available,
            ..*reading
        };
        node_budget(&idle, reserve, 0, 0).min(cap)
    })
}

/// What decides whether a test may run on a node at all.
#[derive(Clone, Copy, Debug, Default)]
pub struct Movable {
    /// It runs alone across the hosts (RUN_SERIAL).
    pub alone: bool,
    /// It sets up or cleans up a fixture (the cargo test builds and the
    /// like stay on the machine of the run), or is labelled here-only
    /// (`ctest::TestDef::keeps_here`, mitcad#5694).
    pub fixture: bool,
    /// It lost its node twice: it runs here (mitcad#2870; a test lost once
    /// is a rerun).
    pub lost: bool,
    /// A rerun (after its memory limit, after failing beside other UI
    /// entries, after its node was lost): it goes to an idle node, alone
    /// there, before anything else and before the machine of the run
    /// (mitcad#2870).
    pub rerun: bool,
    pub memory: u64,
    /// A rerun after its node was left out while it ran there
    /// (mitcad#3517): it still goes to an idle node first, but when no idle
    /// node takes it now it may also start on the machine of the run
    /// (`here_first`). Waiting only for an idle node hung a check: the
    /// other checks' entries kept every node busy, and the run slept with
    /// its last test waiting and nothing running.
    pub node_lost: bool,
    /// An entry of `node_wall` or more that waits for a node (`for_a_node`,
    /// mitcad#3963, mitcad#4067, mitcad#4906, mitcad#7329): it does not start on the
    /// machine of the run while a node could take it (`here_first`). A long
    /// entry among them (`schedule::long_entry`) also goes to a node that
    /// takes it before anything else but the reruns, and a node is held for
    /// it while none does (`place`).
    pub for_a_node: bool,
}

/// Whether an entry waits for a node rather than starting on the machine
/// of the run (`Movable::for_a_node`): its predicted wall time (`wall`,
/// seconds) is at least `node_wall`, and that machine's measured
/// load (`load`, 0 to 1) is at or above its CPU gate (mitcad#3963) or a
/// node will take it (`node_will_take`: `will_take_any`, mitcad#4067).
///
/// mitcad#3963: in a big bundle's check such an entry found the nodes full
/// and started on the machine of the run while that compiled the next
/// bundle: 1095 s there against 650 to 710 s on a node, the check's last
/// entry. The load alone did not keep it off: at the compile gate the
/// machine of the run is calm for a moment (its build has just ended, its
/// tests have not started), and a check's entry predicted 544 s started
/// there then with the nodes full of the check's longer entries; the
/// check's own tests filled the machine at once, and it ran 1307 s (498 s
/// on a node in the next check) and ended the run 11 minutes after the
/// rest (mitcad#4067). So it waits while a node will
/// take it, now or once that node's tests have ended; when none will (no
/// node, none whose memory ever holds it, an idle one that refuses it) it
/// starts on the machine of the run as before.
///
/// mitcad#4906: since mitcad#4946 the long fillet and flex tests are
/// predicted at 87 to 200 s from their calm runs, below `LONG_WALL`, and
/// started on the machine of the run whenever no node took them at that
/// moment. That machine also compiles the next bundle and the agents'
/// builds (a load average of about 100 on its 32 threads), so both threads
/// of its cores are busy: `geometry.fillet_web_pocket_cusps` took 209 to
/// 211 s of CPU there in bundle-dev-963 and -964 against 123 to 141 s on
/// the nodes, `geometry.flex_route` 305 s against 183 to 196 s, and the
/// tests of 60 to 240 s that started there took 1.2 to 1.4 times their
/// CPU time on the nodes. So an entry predicted at least `NODE_WALL` waits
/// for a node in the same way (`node_wall`); only the long entries go
/// ahead of the rest and have a node held for them (`place`).
///
/// mitcad#7329: the entries below `NODE_WALL` were still started there
/// whenever the nodes were full, and so were the UI entries. In the bundle
/// checks of 21 to 27.12.2026 those of 10 to 75 s took 2.1 times their node
/// time there at the median (1.4 to 1.5 times the CPU time; on the nodes
/// 1.0), the UI entries 1.7 to 1.9 times, while above 75 s hardly any ran
/// there. About a tenth of them did in each check, others each time, so of a
/// test's last three runs two were such ones often enough that 22 tests
/// looked slower at once without any change of their own. So an entry with a
/// history (`known`) waits from `WAIT_WALL` on, a UI entry too. Through the cluster's test queue a UI entry,
/// one with a history of a few seconds and a timing-sensitive one wait for a
/// node too while that machine is busy (`queue::World::waits_while_busy`,
/// mitcad#7341, mitcad#7469).
///
/// mitcad#7417: from 5 s on, not from 10. In the bundle checks of 20 to
/// 27.12.2026 the entries of 5 to 10 s that started there took 1.7 times
/// their node time at the median, and a fifth of those runs 10 s and 30 %
/// more, what the timing alarm counts as slower (`cli.draft_parting_line`,
/// 7 s on the nodes, 20 and 28 s there). They were 33 runs a check, 250 s of
/// node time in all. Of the entries of 3 to 5 s one run in 25 did.
///
/// mitcad#7460: `WAIT_WALL` was 10 s, as twice the time of a shorter entry is
/// a few seconds. Beside a build that keeps that machine at a load of 0.93 to
/// 0.96 it is more: 61 and 147 entries of 5 to 10 s
/// started there in the checks of bundle-dev-1332 and -1333 and took 2.6 and
/// 1.9 times their node time at the median, 38 and 24 of them at least 10 s
/// longer.
pub fn for_a_node(
    wall: f64,
    ui: bool,
    known: bool,
    load: f64,
    cpu_gate: f64,
    node_will_take: bool,
) -> bool {
    wall >= node_wall(ui, known) && (load >= cpu_gate || node_will_take)
}

/// An entry predicted from its own runs at this or more, seconds, waits for
/// a node rather than starting on the machine of the run (`for_a_node`,
/// mitcad#7329; 10 s until mitcad#7417 and mitcad#7460). The shorter ones,
/// most of a check's entries, still start there while the nodes are full (at
/// 2.6 times their time, the most a check's median was there, they take some
/// 8 s longer), but through the queue those of a few seconds only while that
/// machine has cores free (`queue::World::waits_while_busy`, mitcad#7469).
pub const WAIT_WALL: f64 = 5.0;

/// An entry that is not a UI entry and is predicted at least this, seconds,
/// keeps a whole core on a node (`processor::Shares::whole_core_from`), and
/// waits for a node (`for_a_node`, mitcad#4906) also when its time is only a
/// guess; a long entry (`schedule::LONG_WALL`) also goes ahead of the rest
/// and has a node held for it. Above the guess of a test with no history
/// (`--default-wall`, 60 s), so that in a run without profiles the tests
/// still start here while the nodes are full.
pub const NODE_WALL: f64 = 75.0;

/// From what predicted wall time an entry waits for a node (`for_a_node`):
/// `WAIT_WALL` for one predicted from its own runs (`known`), a UI entry
/// (`ui`) or not; for a guess `schedule::LONG_WALL` for a UI entry, else
/// `NODE_WALL`.
pub fn node_wall(ui: bool, known: bool) -> f64 {
    if known {
        WAIT_WALL
    } else if ui {
        schedule::LONG_WALL
    } else {
        NODE_WALL
    }
}

/// Whether the node `host` (with its `cap`, `node_cap`) will take the
/// candidate (mitcad#4067, `for_a_node`): it takes it now (`takes`), or it
/// would be held for it (`drains_to`).
pub fn will_take(c: &Candidate, m: &Movable, host: &Host, cap: u64) -> bool {
    takes(c, m, host, cap) || drains_to(c, m, host, cap)
}

/// Whether any of the nodes `hosts` (None: one that takes nothing now) will
/// take the candidate (`will_take`).
pub fn will_take_any(c: &Candidate, m: &Movable, hosts: &[Option<Host>], caps: &[u64]) -> bool {
    hosts
        .iter()
        .zip(caps)
        .any(|(host, &cap)| host.as_ref().is_some_and(|host| will_take(c, m, host, cap)))
}

/// Whether the node `host` could be held for the candidate (`drain_for`):
/// it may go there (`may_leave`), the node has tests running, its budget
/// holds the candidate's prediction once they have ended (a node's budget
/// counts its running tests' memory, `node_budget`), and it refuses the
/// candidate now only for what those tests free when they end (a slot,
/// memory, the lane's share of the memory, the load or the memory floor;
/// not a UI entry's room or a lock, which other tests do not take from it).
///
/// The lane's share (`Refusal::LaneReserve`, mitcad#4946): while the
/// check's priority lane waits, a node whose other tests hold more than
/// their share of its memory refuses an entry outside the lane before its
/// load is read. Without it here, a node at its CPU gate that refused an
/// entry of `NODE_WALL` or more by the lane's share instead counted as one
/// that will never take it; with every node so, the entry started on the
/// machine of the run, which `for_a_node` keeps it from (the compile gate,
/// when the lane waits and the nodes fill, is when
/// `cli.f3d_edit_reported` started there). That share is freed as the
/// other tests end, as a slot is. A long entry is not held back by the
/// lane's share at all (`schedule::admit_node`), so the nodes held for one
/// are the same.
pub fn drains_to(c: &Candidate, m: &Movable, host: &Host, cap: u64) -> bool {
    host.running.count > 0
        && may_leave(m, cap)
        && host.limits.budget >= c.prediction.memory
        && matches!(
            schedule::admit_node(c, &host.running, &host.now, &host.limits),
            Err(Refusal::Parallel
                | Refusal::Memory
                | Refusal::LaneReserve
                | Refusal::Available
                | Refusal::Cpu)
        )
}

/// Whether a test may go to a node whose tests may predict `cap`: not
/// one that runs alone across the hosts or sets up or cleans up a
/// fixture, not one that lost its node twice, and only one whose
/// prediction fits the node.
pub fn may_leave(m: &Movable, cap: u64) -> bool {
    !m.alone && !m.fixture && !m.lost && m.memory <= cap
}

/// A node at a decision: its tests running, its machine now and its
/// limits (`node_limits`), or None when it takes nothing now.
#[derive(Clone, Debug)]
pub struct Host {
    pub running: Running,
    pub now: Now,
    pub limits: Limits,
}

/// A node's limits: those of the run with its budget, what its processor
/// runs at full speed as its cores (`Reading::cores`, mitcad#4938: the CPU
/// gate and the tests' booked cores apply to that) and, rounded, as its
/// tests at once (mitcad#4946: tests predicted at less than a core each
/// filled a node's 20 threads past what it runs at full speed), at most its
/// threads; and its whole cores (`Reading::full_cores`, mitcad#4906), which
/// the gate counts while a long entry runs there (`schedule::whole_cores`),
/// or an entry predicted at its `Reading::whole_core_from` or more. What the
/// cluster's folder sets (`Reading::overcommit`, W-133) goes beside these
/// (`Limits::tests_set`, `Limits::gate_set`): `schedule::with_settings`
/// tells for which tests it holds.
pub fn node_limits(base: &Limits, budget: u64, reading: &Reading) -> Limits {
    let threads = reading.threads.max(1);
    let set = &reading.overcommit;
    Limits {
        budget,
        cores: reading.cores.max(1.0),
        max_parallel: (reading.cores.round().max(1.0) as usize).min(threads),
        full_cores: reading.full_cores,
        whole_core_from: reading.whole_core_from,
        tests_set: set
            .tests_per_thread
            .map(|each| ((threads as f64 * each).round() as usize).max(1)),
        gate_set: set.cpu_gate,
        ..*base
    }
}

/// A node's room at a decision (mitcad#2870): the share left of the
/// resource it has less of, its memory budget or its processors (the
/// running tests' predictions, or its measured load where higher,
/// `schedule::effective_load`); 0 to 1. With a CPU gate above 1 set for the
/// nodes (`Limits::gate_set`, W-133) the processors' share is that of the
/// gate, so that of nodes booked past full speed the one with the most
/// memory left still goes first.
pub fn room(host: &Host) -> f64 {
    let budget = host.limits.budget.max(1) as f64;
    let memory = 1.0 - host.running.memory as f64 / budget;
    let gate = host.limits.gate_set.unwrap_or(1.0).max(1.0);
    let cpu = 1.0 - schedule::effective_load(&host.running, &host.now, &host.limits) / gate;
    memory.min(cpu).clamp(0.0, 1.0)
}

/// Whether the node `host` (with what a test there may predict at most,
/// `cap`) takes the candidate now: it may leave the machine of the run for
/// that node (`may_leave`) and the node admits it (`schedule::admit_node`).
pub fn takes(c: &Candidate, m: &Movable, host: &Host, cap: u64) -> bool {
    may_leave(m, cap) && schedule::admit_node(c, &host.running, &host.now, &host.limits).is_ok()
}

/// Which waiting test starts on which node now (mitcad#2870):
///
/// 1. The reruns (`Movable::rerun`), the highest rank first, each on an
///    idle node that takes it (nothing runs there; it then runs alone
///    there), as many at once as nodes are idle.
/// 2. For each rerun that found no idle node, the busy node with the fewest
///    tests running that could take it takes nothing more until it is idle
///    (so a rerun waits for one node, not for a moment when one happens to
///    be idle).
/// 3. The long entries (`schedule::long_entry`, mitcad#3963, mitcad#4038;
///    those kept from the busy machine of the run, `Movable::for_a_node`,
///    among them; a shorter entry kept from it, mitcad#4906, waits for
///    step 4), the highest rank first: each on a node not held that
///    takes it; for each that none takes, a node is held for it as for a
///    rerun (`drain_for`: one with tests running whose budget holds it once
///    they end, the most memory free first), until it admits it; at most
///    half of the nodes (at least one) are held so.
/// 4. The other nodes in the order of their room (`room`, the most first;
///    of equal rooms the one with fewer tests running, then the first
///    listed), each taking the test `schedule::pick` chooses among those
///    that may leave the machine of the run (`movable`, `may_leave` for
///    that node) and that it admits (`schedule::admit_node`). A UI entry
///    goes to the node with the fewest UI entries running among those that
///    take it (of equal counts the first in that order), so that the UI
///    entries spread evenly over the nodes.
///
/// (candidate, host), or None.
pub fn place(
    candidates: &[Candidate],
    movable: &[Movable],
    hosts: &[Option<Host>],
    caps: &[u64],
) -> Option<(usize, usize)> {
    place_or_keep(candidates, movable, hosts, caps).ok()
}

/// `place`, or where nothing starts the nodes it keeps free for one of the
/// candidates, a rerun or a long entry (its steps 2 and 3): (host,
/// candidate). The queue's state names them (W-164).
pub fn place_or_keep(
    candidates: &[Candidate],
    movable: &[Movable],
    hosts: &[Option<Host>],
    caps: &[u64],
) -> Result<(usize, usize), Vec<(usize, usize)>> {
    let mut order: Vec<(usize, &Host)> = hosts
        .iter()
        .enumerate()
        .filter_map(|(h, host)| host.as_ref().map(|host| (h, host)))
        .collect();
    // A stable sort: of equal rooms and counts the first listed first.
    order.sort_by(|(_, a), (_, b)| {
        room(b)
            .total_cmp(&room(a))
            .then(a.running.count.cmp(&b.running.count))
    });
    // 1. The reruns on idle nodes.
    let mut reruns: Vec<usize> = (0..candidates.len())
        .filter(|&k| movable[k].rerun)
        .collect();
    reruns.sort_by(|&a, &b| candidates[b].rank.total_cmp(&candidates[a].rank));
    let mut waiting: Vec<usize> = Vec::new();
    for &k in &reruns {
        let idle = order.iter().find(|&&(h, host)| {
            host.running.count == 0 && takes(&candidates[k], &movable[k], host, caps[h])
        });
        if let Some(&(h, _)) = idle {
            return Ok((k, h));
        }
        if order.iter().any(|&(h, _)| may_leave(&movable[k], caps[h])) {
            waiting.push(k);
        }
    }
    // 2. A node held for each rerun that waits.
    let mut held: Vec<usize> = Vec::new();
    let mut kept: Vec<(usize, usize)> = Vec::new();
    for &k in &waiting {
        let drain = order
            .iter()
            .filter(|&&(h, host)| {
                host.running.count > 0 && !held.contains(&h) && may_leave(&movable[k], caps[h])
            })
            .min_by(|(_, a), (_, b)| a.running.count.cmp(&b.running.count));
        if let Some(&(h, _)) = drain {
            held.push(h);
            kept.push((h, k));
        }
    }
    order.retain(|(h, _)| !held.contains(h));
    // 3. The long entries.
    let mut long: Vec<usize> = (0..candidates.len())
        .filter(|&k| schedule::long_entry(&candidates[k]) && !movable[k].rerun)
        .collect();
    long.sort_by(|&a, &b| candidates[b].rank.total_cmp(&candidates[a].rank));
    let most = long_holds(order.len());
    let mut drained = 0;
    for &k in &long {
        let on = order.iter().find(|&&(h, host)| {
            !held.contains(&h) && takes(&candidates[k], &movable[k], host, caps[h])
        });
        if let Some(&(h, _)) = on {
            return Ok((k, evenly(k, h, candidates, movable, &order, caps)));
        }
        if drained < most
            && let Some(h) = drain_for(&candidates[k], &movable[k], &order, caps, &held)
        {
            held.push(h);
            kept.push((h, k));
            drained += 1;
        }
    }
    order.retain(|(h, _)| !held.contains(h));
    // 4. The other tests on the other nodes.
    for &(h, host) in &order {
        let admissible: Vec<usize> = (0..candidates.len())
            .filter(|&k| takes(&candidates[k], &movable[k], host, caps[h]))
            .collect();
        let offered: Vec<Candidate> = admissible.iter().map(|&k| candidates[k].clone()).collect();
        let Some(k) = schedule::pick(&offered, &host.running, &host.now, &host.limits) else {
            continue;
        };
        let k = admissible[k];
        return Ok((k, evenly(k, h, candidates, movable, &order, caps)));
    }
    Err(kept)
}

/// The node a candidate `k` that the node `h` takes goes to (`place`): `h`,
/// or for a UI entry the node with the fewest UI entries running among
/// those in `order` that take it (of equal counts `h`, then the first in
/// that order), so that the UI entries spread evenly over the nodes.
fn evenly(
    k: usize,
    h: usize,
    candidates: &[Candidate],
    movable: &[Movable],
    order: &[(usize, &Host)],
    caps: &[u64],
) -> usize {
    let Some(&(_, host)) = order.iter().find(|&&(g, _)| g == h) else {
        return h;
    };
    if !candidates[k].ui {
        return h;
    }
    let mut even = (h, host.running.ui);
    for &(g, other) in order {
        if other.running.ui < even.1 && takes(&candidates[k], &movable[k], other, caps[g]) {
            even = (g, other.running.ui);
        }
    }
    even.0
}

/// How many of `nodes` nodes may be held for long entries at once (`place`,
/// the queue's `World::hold_for_long`): half of them, at least one, so that
/// the other entries keep most of the nodes while several long ones wait.
pub fn long_holds(nodes: usize) -> usize {
    (nodes / 2).max(1)
}

/// The node held for a long entry that no node takes now (mitcad#4038,
/// `place`; the queue's `World::hold_for_long`): of the nodes in `order`
/// not `held` already that could be held for it (`drains_to`: it may go
/// there, they have tests running, they refuse it for what those free when
/// they end, and their budget holds it once they have), the one with the most
/// memory free now (its budget less its running tests' predictions; of
/// equal the one with fewer tests running, then the first in `order`). The
/// node then takes nothing else until it admits the entry. Without that,
/// each slot and each GiB a node freed went to a shorter entry that fitted
/// (a big check's longest entry, 4.2 GiB predicted, waited minutes after
/// the compile gate while hundreds of short ones started, and ended the
/// run). None where no node qualifies: an idle node that does not take it,
/// or one whose budget never holds it, gains nothing by waiting.
pub fn drain_for(
    c: &Candidate,
    m: &Movable,
    order: &[(usize, &Host)],
    caps: &[u64],
    held: &[usize],
) -> Option<usize> {
    let free = |host: &Host| host.limits.budget.saturating_sub(host.running.memory);
    let mut best: Option<(usize, &Host)> = None;
    for &(h, host) in order {
        if held.contains(&h) || !drains_to(c, m, host, caps[h]) {
            continue;
        }
        let better = match best {
            None => true,
            Some((_, b)) => {
                free(host) > free(b)
                    || (free(host) == free(b) && host.running.count < b.running.count)
            }
        };
        if better {
            best = Some((h, host));
        }
    }
    best.map(|(h, _)| h)
}

/// Whether a test can go to none of the nodes that take tests now (`caps`:
/// what a test may predict at most on each of them): it runs on the
/// machine of the run (mitcad#2870).
pub fn stays_here(m: &Movable, caps: &[u64]) -> bool {
    !caps.iter().any(|&cap| may_leave(m, cap))
}

/// Nodes first (mitcad#2870): of the tests the machine of the run admits
/// now (`movable`, theirs), the indices of those that only it can run
/// (`stays_here`), when there are any; else of all of them, which then
/// start here because no node takes them now. So the machine of the run
/// keeps its room for what cannot go to a node, and still runs the rest
/// while the nodes are full. A rerun a node could take never starts here:
/// it waits for an idle node (`place`); except a rerun after its node was
/// left out (`Movable::node_lost`, mitcad#3517), which starts here when no
/// idle node took it first, so that it never waits for a node that other
/// work keeps busy. Nor does a long entry a node could take start here
/// while this machine is above its CPU gate or a node will take it
/// (`Movable::for_a_node`, mitcad#3963, mitcad#4067): a node is held for
/// it (`place`); one after its node was left out excepted, as above.
pub fn here_first(movable: &[Movable], caps: &[u64]) -> Vec<usize> {
    let allowed: Vec<usize> = (0..movable.len())
        .filter(|&k| {
            let m = &movable[k];
            (!m.rerun && !m.for_a_node) || m.node_lost || stays_here(m, caps)
        })
        .collect();
    let only_here: Vec<usize> = allowed
        .iter()
        .copied()
        .filter(|&k| stays_here(&movable[k], caps))
        .collect();
    if only_here.is_empty() {
        allowed
    } else {
        only_here
    }
}

/// A node of the run.
pub struct Node {
    pub listed: Listed,
    agent: Agent,
    /// Since when the run uses it.
    since: Instant,
    /// Left out: when (seconds from the run's start) and why.
    pub down: Option<(f64, String)>,
    /// Tests started on it, and tests that ran again (on an idle node or
    /// here) after it was left out.
    pub started: usize,
    pub again_here: usize,
    /// Kept out by the cluster's watch now (`KEPT_OUT`, read again every
    /// `KEPT_OUT_EVERY`): no new test starts there, its running tests end
    /// there (the watch drains it before a reset).
    pub kept_out: Option<String>,
}

impl Node {
    pub fn up(&self) -> bool {
        self.down.is_none()
    }

    /// Whether a new test may start there: up and not kept out by the
    /// cluster's watch.
    pub fn takes_new(&self) -> bool {
        self.up() && self.kept_out.is_none()
    }

    /// The agent's last reading and when it came.
    pub fn reading(&self) -> Option<(Instant, Reading)> {
        self.agent.reading()
    }

    /// Whether it has stopped answering now.
    pub fn silent(&self, now: Instant) -> bool {
        silent(self.reading().map(|(at, _)| at), self.since, now)
    }
}

/// The nodes a run uses, from the start's probe on.
pub struct Cluster {
    pub nodes: Vec<Node>,
    /// The memory each node keeps for itself.
    pub reserve: u64,
    /// The listed nodes left out at the start, with the reason.
    pub left_out: Vec<(String, String)>,
    /// The cluster's folder, for `KEPT_OUT`.
    dir: PathBuf,
    /// When `KEPT_OUT` was last read.
    kept_read: Option<Instant>,
}

impl Cluster {
    /// The cluster of a run, when the switch is on and nodes are listed:
    /// each listed node whose agent answers and that runs the probe
    /// (`remote::probe`: `program --version` in a scope, through the
    /// shared folder; its answer carries the node's processor, mitcad#4938)
    /// within `PROBE_WAIT`; the others are left out with their reason. None
    /// with the switch off or no node listed.
    /// `kept_out`: the addresses or names the caller keeps for its own
    /// work (`--no-node`), left out with that reason and not asked.
    pub fn start(
        dir: &Path,
        program: &str,
        out: &Path,
        reserve: u64,
        kept_out: &[String],
    ) -> Option<Cluster> {
        let (listed, watch_kept) = switched_on_with_kept_out(dir)?;
        if listed.is_empty() && watch_kept.is_empty() {
            return None;
        }
        let (listed, mut left_out) = keep_out(listed, kept_out);
        // The nodes the cluster's watch keeps out (mitcad_private#374) are
        // not asked: a node whose file system stalls would hold the probe.
        left_out.extend(watch_kept);
        let agents: Vec<Agent> = listed.iter().map(|n| Agent::start(n.ip.clone())).collect();
        let probes_dir = out.join("nodes");
        let _ = std::fs::create_dir_all(&probes_dir);
        let addresses: Vec<(String, String)> = listed
            .iter()
            .map(|n| (n.ip.clone(), file_name(&n.host)))
            .collect();
        let probes = remote::probe(&addresses, program, &probes_dir, PROBE_WAIT);
        // Each node's processor from its probe (mitcad#4938), counted with
        // the cluster folder's shares.
        let shares = processor::read_shares(dir);
        for (agent, probe) in agents.iter().zip(&probes) {
            agent.set_shares(shares);
            if let Ok(processor) = probe {
                agent.set_processor(*processor);
            }
        }
        // The agents' first readings (asked at once, each within a second).
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline
            && probes
                .iter()
                .zip(&agents)
                .any(|(probe, agent)| probe.is_ok() && agent.reading().is_none())
        {
            thread::sleep(Duration::from_millis(100));
        }
        let mut nodes = Vec::new();
        for ((listed, agent), probe) in listed.into_iter().zip(agents).zip(probes) {
            let reason = match (probe, agent.reading()) {
                (Err(e), _) => Some(e),
                (Ok(_), None) => Some(format!(
                    "its agent does not answer ({})",
                    agent.error().unwrap_or_else(|| "no reading yet".to_owned())
                )),
                (Ok(_), Some(_)) => None,
            };
            match reason {
                Some(reason) => left_out.push((listed.host, reason)),
                None => nodes.push(Node {
                    listed,
                    agent,
                    since: Instant::now(),
                    down: None,
                    started: 0,
                    again_here: 0,
                    kept_out: None,
                }),
            }
        }
        Some(Cluster {
            nodes,
            reserve,
            left_out,
            dir: dir.to_owned(),
            kept_read: Some(Instant::now()),
        })
    }

    /// Reads `KEPT_OUT` again when `KEPT_OUT_EVERY` has passed since the
    /// last read and marks the run's nodes: a node kept out by the
    /// cluster's watch takes no new test (`Node::takes_new`) while its
    /// running tests end there; a node no longer listed takes tests again.
    /// Returns the changes as lines for the run's output.
    pub fn refresh_kept_out(&mut self, now: Instant) -> Vec<String> {
        if self
            .kept_read
            .is_some_and(|at| now.saturating_duration_since(at) < KEPT_OUT_EVERY)
        {
            return Vec::new();
        }
        self.kept_read = Some(now);
        mark_kept_out(&mut self.nodes, &read_kept_out(&self.dir))
    }
}

/// Marks the nodes the watch keeps out (`kept`) and clears the others;
/// the changes as lines (`Cluster::refresh_kept_out`).
fn mark_kept_out(nodes: &mut [Node], kept: &[KeptOut]) -> Vec<String> {
    let mut lines = Vec::new();
    for node in nodes {
        let now = kept
            .iter()
            .find(|k| k.ip == node.listed.ip || k.ip == node.listed.host)
            .map(kept_out_reason);
        match (&node.kept_out, &now) {
            (None, Some(reason)) => lines.push(format!(
                "node {} takes no new test: {reason}; its running tests end there",
                node.listed.host
            )),
            (Some(_), None) => lines.push(format!(
                "node {} takes tests again: the cluster's watch no longer keeps it out",
                node.listed.host
            )),
            _ => {}
        }
        node.kept_out = now;
    }
    lines
}

impl Cluster {
    /// The run's first line on the cluster.
    pub fn line(&self) -> String {
        let taking: Vec<String> = self
            .nodes
            .iter()
            .map(|n| match n.reading() {
                Some((_, r)) => format!(
                    "{} ({}, {} available)",
                    n.listed.host,
                    cores_line(&r, n.agent.processor().as_ref()),
                    crate::report::size(r.available)
                ),
                None => n.listed.host.clone(),
            })
            .collect();
        let mut line = format!(
            "Cluster: {} of {} listed nodes take tests",
            self.nodes.len(),
            self.nodes.len() + self.left_out.len()
        );
        if !taking.is_empty() {
            line.push_str(&format!(": {}", taking.join(", ")));
        }
        line.push_str(&format!(
            "; each keeps {}",
            crate::report::size(self.reserve)
        ));
        for (host, reason) in &self.left_out {
            line.push_str(&format!("\n  {host} left out: {reason}"));
        }
        line
    }

    /// The report's lines: each node's tests, and the nodes left out
    /// during the run.
    pub fn report(&self) -> String {
        let mut out = self.line();
        for n in &self.nodes {
            out.push_str(&format!(
                "\n  {}: {} tests started",
                n.listed.host, n.started
            ));
            if let Some((at, reason)) = &n.down {
                out.push_str(&format!(
                    "; left out at {} ({reason}), {} of its tests ran again",
                    crate::report::clock(*at),
                    n.again_here
                ));
            }
        }
        out
    }
}

/// A node's threads and what it runs at full speed (mitcad#4938), for the
/// run's line: `20 threads, 11.5 at full speed: 6 performance cores (12
/// threads), 8 efficiency cores`; `20 threads` alone while its processor
/// is not known or counts each thread fully. Then what the cluster's folder
/// sets (`processor::Overcommit`): `; up to 30 tests at once; CPU gate 2`.
pub fn cores_line(reading: &Reading, processor: Option<&Processor>) -> String {
    let mut line = format!("{} threads", reading.threads);
    if (reading.cores - reading.threads as f64).abs() > 1e-9 {
        line.push_str(&format!(", {:.1} at full speed", reading.cores));
        if let Some(p) = processor {
            line.push_str(&format!(": {}", p.line()));
        }
    }
    if let Some(each) = reading.overcommit.tests_per_thread {
        let tests = (reading.threads as f64 * each).round().max(1.0);
        line.push_str(&format!("; up to {tests} tests at once"));
    }
    if let Some(gate) = reading.overcommit.cpu_gate {
        line.push_str(&format!("; CPU gate {gate}"));
    }
    line
}

/// `--cluster-nodes`: the nodes that take work now (they answer and run
/// the probe), `address<TAB>name` a line each, for the Linux check
/// script's UI tests; nothing while the switch is off, without nodes or
/// with `--no-cluster`. The probes' files go into `--out` (default
/// `testrun-nodes` in the working folder).
pub fn nodes_command(o: &crate::options::Options) -> String {
    let Some(dir) = folder(o.cluster.as_deref()).filter(|_| !o.no_cluster) else {
        return String::new();
    };
    let out = o
        .out
        .clone()
        .unwrap_or_else(|| PathBuf::from("testrun-nodes"));
    let Some(cluster) = Cluster::start(&dir, &o.ctest, &out, o.node_reserve, &o.no_nodes) else {
        return String::new();
    };
    for (host, reason) in &cluster.left_out {
        eprintln!("testrun: node {host} left out: {reason}");
    }
    cluster
        .nodes
        .iter()
        .map(|n| format!("{}\t{}\n", n.listed.ip, n.listed.host))
        .collect()
}

/// The listed nodes without those the caller keeps for its own work
/// (`--no-node`, by address or name: the check script's UI tests run there
/// while this run's tests run, mitcad#2886, so that a test with a time
/// limit never shares a node's processors with a dozen UI tests), and those
/// left out with the reason.
pub fn keep_out(listed: Vec<Listed>, kept_out: &[String]) -> (Vec<Listed>, Vec<(String, String)>) {
    let mut kept = Vec::new();
    let mut left_out = Vec::new();
    for node in listed {
        if kept_out.contains(&node.ip) || kept_out.contains(&node.host) {
            left_out.push((
                node.host,
                "kept for the caller's UI tests (--no-node)".to_owned(),
            ));
        } else {
            kept.push(node);
        }
    }
    (kept, left_out)
}

/// A file name for a node's files.
pub fn file_name(host: &str) -> String {
    host.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// What decides whether a test may run on a node, with its prediction's
/// memory.
pub fn movable(p: &Prediction, alone: bool, fixture: bool, lost: bool, rerun: bool) -> Movable {
    Movable {
        alone,
        fixture,
        lost,
        rerun,
        memory: p.memory,
        node_lost: false,
        for_a_node: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::GIB;

    const BASE: Limits = Limits {
        budget: 48 << 30,
        cores: 32.0,
        cpu_gate: 0.9,
        sensitive_load: 0.7,
        sensitive_max: 2,
        ui_max: 12,
        lane_share: 0.2,
        max_parallel: 32,
        pair_window: 0.6,
        pair_weight: 0.5,
        memory_floor: 1536 << 20,
        full_cores: 0.0,
        whole_core_from: 0.0,
        tests_set: None,
        gate_set: None,
    };

    fn gib(n: f64) -> u64 {
        (n * GIB) as u64
    }

    fn test<'a>(wall: f64, cores: f64, memory: f64) -> Candidate<'a> {
        let memory = gib(memory);
        Candidate {
            prediction: Prediction {
                wall,
                cores,
                memory,
                memory_raw: memory,
                known: true,
            },
            rank: wall,
            score: 0.0,
            lane: false,
            sensitive: false,
            ui: false,
            ui_room: None,
            alone: false,
            serial: false,
            locks: &[],
        }
    }

    fn movable_of(c: &Candidate) -> Movable {
        movable(&c.prediction, c.alone, false, false, false)
    }

    /// A fake node of 16 GiB and 20 threads with `available` GiB free and
    /// the tests `running` on it.
    fn node(available: f64, running: &[Candidate]) -> (Option<Host>, u64) {
        let reading = Reading {
            total: gib(16.0),
            available: gib(available),
            threads: 20,
            load: 0.1,
            cores: 20.0,
            full_cores: 20.0,
            whole_core_from: 0.0,
            overcommit: processor::Overcommit::default(),
            reserved: 0,
        };
        node_of(&reading, running)
    }

    /// A node of the reading with the tests `running` on it, as the runner
    /// and the queue see it at a decision.
    fn node_of(reading: &Reading, running: &[Candidate]) -> (Option<Host>, u64) {
        let mut r = Running::default();
        for c in running {
            r.add(c);
        }
        let budget = node_budget(reading, DEFAULT_RESERVE, r.memory, 0);
        let host = Host {
            running: r,
            now: Now {
                load: reading.cpu_share(),
                available: Some(reading.available),
                lane_waiting: false,
            },
            limits: node_limits(&BASE, budget, reading),
        };
        (Some(host), node_cap(reading.total, DEFAULT_RESERVE))
    }

    /// The cluster's node of mitcad#4938: 6 performance cores with two
    /// threads each and 8 efficiency cores, 16 GiB with 14 available, its
    /// threads `busy` (of other work) as its agent's load.
    fn hybrid_node(busy: f64) -> Reading {
        let processor = Processor {
            threads: 20,
            performance_cores: 6,
            performance_seconds: 6,
            efficiency_cores: 8,
            efficiency_seconds: 0,
        };
        let reading = Reading {
            total: gib(16.0),
            available: gib(14.0),
            threads: 20,
            load: busy / 20.0,
            cores: 20.0,
            full_cores: 20.0,
            whole_core_from: 0.0,
            overcommit: processor::Overcommit::default(),
            reserved: 0,
        };
        with_processor(reading, Some(&processor), processor::Shares::default())
    }

    /// The cluster's node of mitcad#4906: 16 equal cores with two threads
    /// each, 16 GiB with 14 available, idle.
    fn two_thread_node() -> Reading {
        let processor = Processor {
            threads: 32,
            performance_cores: 16,
            performance_seconds: 16,
            ..Processor::default()
        };
        let reading = Reading {
            total: gib(16.0),
            available: gib(14.0),
            threads: 32,
            load: 0.0,
            cores: 32.0,
            full_cores: 32.0,
            whole_core_from: 0.0,
            overcommit: processor::Overcommit::default(),
            reserved: 0,
        };
        with_processor(reading, Some(&processor), processor::Shares::default())
    }

    /// How many one-core tests of a quarter of a GiB a node of the reading
    /// takes beside the tests `first` (each through `place`, as the runner
    /// and the queue place them; their memory never the limit here).
    fn filled_beside(reading: &Reading, first: &[Candidate]) -> usize {
        let small = test(30.0, 1.0, 0.25);
        let mut on_node: Vec<Candidate> = first.to_vec();
        loop {
            let (host, cap) = node_of(reading, &on_node);
            match place(
                std::slice::from_ref(&small),
                &[movable_of(&small)],
                &[host],
                &[cap],
            ) {
                Some((0, 0)) => on_node.push(small.clone()),
                Some(other) => panic!("placed {other:?}"),
                None => break,
            }
        }
        on_node.len() - first.len()
    }

    #[test]
    fn a_long_entry_keeps_a_core_of_its_own_on_a_node() {
        // mitcad#4906: `geometry.fillet_web_pocket_cusps` and
        // `geometry.fillet_pocket_rims` (one thread each, 240 s or more)
        // took up to twice their CPU time on nodes of 16 cores with two
        // threads each filled up to 0.9 of their capacity (20 with a second
        // thread at a quarter): 18 busy threads on 16 cores, so some cores
        // ran two tests and the long entries, which start first and run
        // beside the most tests, lost the most. While a long entry runs on
        // the node, its gate counts its 16 whole cores: 0.9 of 16 is 14.4
        // threads, the long entry and 13 one-core tests.
        let reading = two_thread_node();
        assert!((reading.cores - 20.0).abs() < 1e-9);
        assert!((reading.full_cores - 16.0).abs() < 1e-9);
        let long = test(300.0, 1.0, 1.0);
        assert!(schedule::long_entry(&long));
        assert_eq!(filled_beside(&reading, std::slice::from_ref(&long)), 13);
        // Beside a test below the entries that wait for a node (`NODE_WALL`)
        // the node still fills up to its capacity: 17 one-core tests beside
        // it, 18 busy threads.
        let shorter = test(NODE_WALL - 1.0, 1.0, 1.0);
        assert_eq!(filled_beside(&reading, &[shorter]), 17);
        // An entry of 75 s or more keeps a whole core too (the cluster
        // folder's `whole-core-from`, by default `NODE_WALL`): the fillet
        // and flex tests, predicted at 87 to 200 s, are no long entries.
        let fillet = test(200.0, 1.0, 1.0);
        assert!(!schedule::long_entry(&fillet));
        assert_eq!(filled_beside(&reading, std::slice::from_ref(&fillet)), 13);
        let from_node_wall = test(NODE_WALL, 1.0, 1.0);
        assert_eq!(filled_beside(&reading, &[from_node_wall]), 13);
        // With `whole-core-from 240` only the long entries keep one.
        let long_only = Reading {
            whole_core_from: schedule::LONG_WALL,
            ..reading
        };
        assert_eq!(filled_beside(&long_only, std::slice::from_ref(&fillet)), 17);
        assert_eq!(filled_beside(&long_only, std::slice::from_ref(&long)), 13);
        // A UI entry below the long entries' 240 s does not (it does not
        // wait for a node either, `node_wall`).
        let ui = Candidate {
            ui: true,
            ..test(200.0, 1.0, 1.0)
        };
        assert_eq!(filled_beside(&reading, &[ui]), 17);
        // A node whose processor is not known counts its threads, as
        // before: up to 0.9 of 32, the long entry and 27 more.
        let unknown = Reading {
            cores: 32.0,
            full_cores: 32.0,
            ..reading
        };
        assert_eq!(filled_beside(&unknown, std::slice::from_ref(&long)), 27);
        // A node of 6 performance cores with two threads each and 8
        // efficiency cores: its whole cores are 6 + 8 x 0.5 = 10, so 8
        // one-core tests beside a long entry (9 busy threads) instead of 9.
        let hybrid = hybrid_node(0.0);
        assert!((hybrid.full_cores - 10.0).abs() < 1e-9);
        assert_eq!(filled_beside(&hybrid, std::slice::from_ref(&long)), 8);
        assert_eq!(filled_beside(&hybrid, std::slice::from_ref(&fillet)), 8);
        assert_eq!(filled_beside(&hybrid, &[test(60.0, 1.0, 1.0)]), 9);
    }

    #[test]
    fn a_long_entry_waits_for_a_node_whose_busy_threads_leave_it_a_core() {
        // mitcad#4906: 15 busy threads of other work on the node of 16
        // cores (0.75 of its capacity of 20): a one-core test still starts,
        // a long entry does not (15 of 16 whole cores are 0.94, above the
        // gate); with 12 busy threads it does.
        let busy = |threads: f64| Reading {
            load: threads / 32.0,
            ..two_thread_node()
        };
        let beside = [test(30.0, 1.0, 0.5)];
        let takes = |reading: &Reading, c: &Candidate| {
            let (host, cap) = node_of(reading, &beside);
            place(std::slice::from_ref(c), &[movable_of(c)], &[host], &[cap]).is_some()
        };
        let long = test(300.0, 1.0, 1.0);
        let small = test(30.0, 1.0, 0.5);
        assert!(takes(&busy(15.0), &small));
        assert!(!takes(&busy(15.0), &long));
        assert!(takes(&busy(12.0), &long));
    }

    #[test]
    fn a_node_is_counted_by_what_its_processor_runs_at_full_speed() {
        let reading = hybrid_node(0.0);
        assert!((reading.cores - 11.5).abs() < 1e-9);
        assert_eq!(reading.threads, 20);
        let limits = node_limits(&BASE, gib(10.0), &reading);
        assert!((limits.cores - 11.5).abs() < 1e-9);
        // mitcad#4946: as many tests at once as it runs at full speed.
        assert_eq!(limits.max_parallel, 12);
        // Its busy threads count against that: 10.5 of 20 threads are 0.91
        // of what it runs at full speed.
        assert!((hybrid_node(10.5).cpu_share() - 10.5 / 11.5).abs() < 1e-9);
        assert_eq!(hybrid_node(30.0).cpu_share(), 1.0);
        // A processor read of another thread count is not this node's: its
        // threads count, as without one.
        let other = Processor {
            threads: 32,
            performance_cores: 16,
            performance_seconds: 16,
            ..Processor::default()
        };
        let plain = Reading {
            cores: 0.0,
            ..hybrid_node(0.0)
        };
        let shares = processor::Shares::default();
        assert_eq!(with_processor(plain, Some(&other), shares).cores, 20.0);
        assert_eq!(with_processor(plain, None, shares).cores, 20.0);
        // The smallest room of corpus children: its whole cores.
        assert_eq!(
            smallest_room([&reading], DEFAULT_RESERVE).unwrap().cores,
            11
        );
        assert_eq!(
            cores_line(&reading, Some(&other)),
            "20 threads, 11.5 at full speed: 16 equal cores (32 threads)"
        );
        assert_eq!(
            cores_line(&with_processor(plain, None, shares), None),
            "20 threads"
        );
    }

    #[test]
    fn a_hybrid_node_takes_tests_up_to_what_it_runs_at_full_speed() {
        // mitcad#4938: one-core tests fill an idle node of 6 performance
        // cores (12 threads) and 8 efficiency cores up to its CPU gate of
        // what it runs at full speed (0.9 of 11.5: 10), not of its 20
        // threads (18).
        let reading = hybrid_node(0.0);
        let small = test(30.0, 1.0, 0.5);
        let mut on_node: Vec<Candidate> = Vec::new();
        loop {
            let (host, cap) = node_of(&reading, &on_node);
            let candidates = [small.clone()];
            let movable = [movable_of(&small)];
            match place(&candidates, &movable, &[host], &[cap]) {
                Some((0, 0)) => on_node.push(small.clone()),
                Some(other) => panic!("placed {other:?}"),
                None => break,
            }
        }
        assert_eq!(on_node.len(), 10);
    }

    #[test]
    fn a_node_takes_tests_past_its_threads_while_its_memory_holds_them() {
        // W-133: nodes of 20 threads never ran more than 12 tests, 10 beside
        // a long one, with at least 6.8 GiB of their memory free.
        let set = |text: &str, reading: Reading| Reading {
            overcommit: processor::parse_shares(text).overcommit,
            ..reading
        };
        let both = "tests-per-thread 1.5\ncpu-gate 4\n";
        let free = set(both, hybrid_node(0.0));
        assert_eq!(filled_beside(&free, &[]), 30);
        let long = test(300.0, 1.0, 1.0);
        assert_eq!(filled_beside(&free, std::slice::from_ref(&long)), 29);
        assert_eq!(
            cores_line(&free, None),
            "20 threads, 11.5 at full speed; up to 30 tests at once; CPU gate 4"
        );
        // Without memory it takes none.
        let full = Reading {
            available: DEFAULT_RESERVE,
            ..free
        };
        assert_eq!(filled_beside(&full, &[]), 0);
        // The tests at once alone leave the CPU gate as it is (0.9 of 11.5),
        // and without a setting both hold as before.
        let tests_only = set("tests-per-thread 1.5\n", hybrid_node(0.0));
        assert_eq!(filled_beside(&tests_only, &[]), 10);
        assert_eq!(filled_beside(&hybrid_node(0.0), &[]), 10);
        // A timing-sensitive test and one that runs alone keep the limits
        // from before: not on a node that other work keeps busy, and beside
        // the first the node fills up to its own gate only.
        let sensitive = Candidate {
            sensitive: true,
            ..test(30.0, 1.0, 0.25)
        };
        let alone = Candidate {
            alone: true,
            ..test(30.0, 1.0, 0.25)
        };
        let (host, _) = node_of(&set(both, hybrid_node(20.0)), &[]);
        let h = host.unwrap();
        let admits = |c: &Candidate| schedule::admit_node(c, &h.running, &h.now, &h.limits).is_ok();
        assert!(admits(&test(30.0, 1.0, 0.25)));
        assert!(!admits(&sensitive));
        assert!(!admits(&alone));
        assert_eq!(filled_beside(&free, &[sensitive]), 9);
    }

    #[test]
    fn a_test_of_a_core_and_a_half_waits_beside_ten_busy_threads() {
        // mitcad#4938, bundle-dev-904 and 905: `ui-rvt-import-corpus` (1.4
        // cores) ran 127 s beside 10.5 busy threads of a node and 92 s
        // beside 7. Booked by 20 threads both fit under the gate; booked by
        // what the node runs at full speed, only beside 7.
        let ui = test(120.0, 1.4, 1.0);
        let beside = [test(60.0, 1.0, 0.5)];
        let takes = |busy: f64| {
            let (host, cap) = node_of(&hybrid_node(busy), &beside);
            place(
                std::slice::from_ref(&ui),
                &[movable_of(&ui)],
                &[host],
                &[cap],
            )
            .is_some()
        };
        assert!(takes(7.0));
        assert!(!takes(10.5));
        // Counted as 20 equal threads, the node took it beside 10.5 too.
        let threads = Reading {
            cores: 20.0,
            full_cores: 20.0,
            ..hybrid_node(10.5)
        };
        let (host, cap) = node_of(&threads, &beside);
        assert!(
            place(
                std::slice::from_ref(&ui),
                &[movable_of(&ui)],
                &[host],
                &[cap]
            )
            .is_some()
        );
    }

    #[test]
    fn nodes_txt_parses() {
        let text = "192.0.2.101 aa:bb:cc:dd:ee:01 node-a 2026-11-30T12:00:00+02:00\n\
                    \n# a comment\n192.0.2.102 aa:bb:cc:dd:ee:02\n\
                    192.0.2.101 aa:bb:cc:dd:ee:01 node-a later\n";
        let nodes = parse_nodes(text);
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[0].host, "node-a");
        assert_eq!(nodes[0].mac, "aa:bb:cc:dd:ee:01");
        assert_eq!(nodes[0].seen, "2026-11-30T12:00:00+02:00");
        // Without a hostname, named by its address.
        assert_eq!(nodes[1].host, "192.0.2.102");
        assert_eq!(nodes[1].seen, "");
        assert!(parse_nodes("").is_empty());
    }

    #[test]
    fn the_switch_and_the_list_decide() {
        let dir =
            std::env::temp_dir().join(format!("mitcad-testrun-cluster-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(NODES), "192.0.2.101 m node-a seen\n").unwrap();
        // The switch off: no cluster, whatever the list says.
        assert_eq!(switched_on(&dir), None);
        std::fs::write(dir.join(SWITCH), "").unwrap();
        let nodes = switched_on(&dir).unwrap();
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].host, "node-a");
        std::fs::remove_dir_all(&dir).unwrap();
        // No folder at all: none.
        assert_eq!(folder(Some(Path::new("/c"))), Some(PathBuf::from("/c")));
    }

    #[test]
    fn the_nodes_kept_for_the_callers_ui_tests_are_left_out() {
        // The check script keeps its UI tests' nodes while the ctest step
        // runs beside them (mitcad#2886): by address or by name.
        let listed = parse_nodes("10.0.0.1 m1 node-a\n10.0.0.2 m2 node-b\n10.0.0.3 m3 node-c\n");
        let kept_out = ["10.0.0.1".to_owned(), "node-c".to_owned()];
        let (kept, left_out) = keep_out(listed.clone(), &kept_out);
        let ips: Vec<&str> = kept.iter().map(|n| n.ip.as_str()).collect();
        assert_eq!(ips, ["10.0.0.2"]);
        let hosts: Vec<&str> = left_out.iter().map(|(h, _)| h.as_str()).collect();
        assert_eq!(hosts, ["node-a", "node-c"]);
        assert!(left_out[0].1.contains("--no-node"));
        // None kept out: every node stays.
        let (kept, left_out) = keep_out(listed, &[]);
        assert_eq!(kept.len(), 3);
        assert!(left_out.is_empty());
    }

    #[test]
    fn the_nodes_the_watch_keeps_out_get_nothing_new() {
        // mitcad_private#374: the cluster's watch lists a node whose NFS
        // session is squeezed in DIR/state/kept-out until its reset passes.
        let kept = parse_kept_out(
            "# kept out by the watch\n\
             10.0.0.2 2026-12-17T10:00:00+02:00 NFSSLOT 1 of 16 slots\n\
             \n10.0.0.2 later line\nnode-c\n",
        );
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[0].ip, "10.0.0.2");
        assert_eq!(
            kept[0].note,
            "2026-12-17T10:00:00+02:00 NFSSLOT 1 of 16 slots"
        );
        assert_eq!(kept[1].note, "");
        let listed = parse_nodes("10.0.0.1 m1 node-a\n10.0.0.2 m2 node-b\n10.0.0.3 m3 node-c\n");
        let (taking, left_out) = without_kept_out(listed, &kept);
        let ips: Vec<&str> = taking.iter().map(|n| n.ip.as_str()).collect();
        assert_eq!(ips, ["10.0.0.1"]);
        assert_eq!(left_out[0].0, "node-b");
        assert!(left_out[0].1.contains("kept out by the cluster's watch"));
        assert!(left_out[0].1.contains("NFSSLOT 1 of 16 slots"));
        assert_eq!(left_out[1].0, "node-c");

        // Through the cluster's folder, as every caller reads it.
        let dir =
            std::env::temp_dir().join(format!("mitcad-testrun-kept-out-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("state")).unwrap();
        std::fs::write(dir.join(SWITCH), "").unwrap();
        std::fs::write(dir.join(NODES), "10.0.0.1 m1 node-a\n10.0.0.2 m2 node-b\n").unwrap();
        // No file: none kept out.
        assert!(read_kept_out(&dir).is_empty());
        assert_eq!(switched_on(&dir).unwrap().len(), 2);
        std::fs::write(dir.join(KEPT_OUT), "10.0.0.2 since 10:00 NFSSTALL\n").unwrap();
        let on = switched_on(&dir).unwrap();
        assert_eq!(on.len(), 1);
        assert_eq!(on[0].host, "node-a");
        let (on, kept) = switched_on_with_kept_out(&dir).unwrap();
        assert_eq!(on.len(), 1);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].0, "node-b");
        // The callers that read it again while they wait get every node.
        assert_eq!(listed_when_on(&dir).unwrap().len(), 2);
        // An unreadable file (here a folder) keeps no node out.
        std::fs::remove_file(dir.join(KEPT_OUT)).unwrap();
        std::fs::create_dir_all(dir.join(KEPT_OUT)).unwrap();
        assert!(read_kept_out(&dir).is_empty());
        assert_eq!(switched_on(&dir).unwrap().len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_cluster_folder_whose_switch_links_reads_the_kept_out_nodes_where_it_links() {
        // The release build's cluster folder has a nodes.txt of its own and
        // links its switch to the cluster's (mitcad_private#374).
        let base = std::env::temp_dir().join(format!(
            "mitcad-testrun-kept-out-link-{}",
            std::process::id()
        ));
        let cluster = base.join("cluster");
        let release = base.join("release");
        std::fs::create_dir_all(cluster.join("state")).unwrap();
        std::fs::create_dir_all(&release).unwrap();
        std::fs::write(cluster.join(SWITCH), "").unwrap();
        std::fs::write(cluster.join(KEPT_OUT), "10.0.0.2 since NFSSLOT\n").unwrap();
        std::os::unix::fs::symlink(cluster.join(SWITCH), release.join(SWITCH)).unwrap();
        std::fs::write(
            release.join(NODES),
            "10.0.0.1 m1 node-a\n10.0.0.2 m2 node-b\n",
        )
        .unwrap();
        assert_eq!(kept_out_file(&release), cluster.join(KEPT_OUT));
        let on = switched_on(&release).unwrap();
        assert_eq!(on.len(), 1);
        assert_eq!(on[0].host, "node-a");
        // A file of the folder's own goes first.
        std::fs::create_dir_all(release.join("state")).unwrap();
        std::fs::write(release.join(KEPT_OUT), "").unwrap();
        assert_eq!(kept_out_file(&release), release.join(KEPT_OUT));
        assert_eq!(switched_on(&release).unwrap().len(), 2);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn the_agents_reading_parses() {
        let json = r#"{"host": "node-a", "cpu": 37.5, "cores": [10.0, 20.0, 30.0, 40.0],
            "mem": {"total": 17179869184, "available": 12884901888, "used": 4294967296},
            "load": [1.0, 1.0, 1.0]}"#;
        let r = parse_reading(json).unwrap();
        assert_eq!(r.total, 16 << 30);
        assert_eq!(r.available, 12 << 30);
        assert_eq!(r.threads, 4);
        assert_eq!(r.load, 0.375);
        // An agent that has not sampled yet answers {}.
        assert!(parse_reading("{}").is_err());
        assert!(parse_reading("not json").is_err());
        let ok = "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\n\r\n{\"a\": 1}";
        assert_eq!(body(ok), Ok("{\"a\": 1}"));
        assert!(body("HTTP/1.0 500 Oops\r\n\r\n{}").is_err());
    }

    #[test]
    fn the_compile_scopes_unused_reservation_is_not_available() {
        let json = r#"{"cpu": 0.0, "cores": [0.0, 0.0],
            "mem": {"total": 17179869184, "available": 12884901888,
                    "reserved_unused": 8589934592}}"#;
        assert_eq!(parse_reading(json).unwrap().available, 4 << 30);
        // The reading keeps what was taken off (mitcad#5631): no idle
        // reading of the node while a compile reserves room there.
        assert_eq!(parse_reading(json).unwrap().reserved, 8 << 30);
        // More reserved than available: nothing is left, never below 0.
        let json = r#"{"cpu": 0.0, "cores": [0.0],
            "mem": {"total": 17179869184, "available": 4294967296,
                    "reserved_unused": 13958643712}}"#;
        assert_eq!(parse_reading(json).unwrap().available, 0);
        // An older agent tells none: nothing reserved.
        let json = r#"{"cpu": 0.0, "cores": [0.0],
            "mem": {"total": 17179869184, "available": 4294967296}}"#;
        assert_eq!(parse_reading(json).unwrap().reserved, 0);
    }

    #[test]
    fn a_node_stops_answering_after_the_silence() {
        let start = Instant::now();
        let later = start + SILENT;
        assert!(!silent(Some(start), start, start + Duration::from_secs(5)));
        assert!(silent(Some(start), start, later));
        // Never answered since the run took it: from then on.
        assert!(silent(None, start, later));
        assert!(!silent(None, start, start + Duration::from_secs(1)));
    }

    #[test]
    fn the_smallest_room_is_the_fewest_threads_and_the_smallest_cap() {
        // mitcad#4802: a corpus test that waits for a node is planned
        // within the smallest node's room.
        let reading = |total: f64, threads: usize| Reading {
            total: gib(total),
            available: gib(total / 2.0),
            threads,
            load: 0.5,
            cores: threads as f64,
            full_cores: threads as f64,
            whole_core_from: 0.0,
            overcommit: processor::Overcommit::default(),
            reserved: 0,
        };
        let readings = [reading(16.0, 20), reading(32.0, 12)];
        let room = smallest_room(&readings, gib(4.0)).unwrap();
        assert_eq!(room.cores, 12);
        assert_eq!(room.memory, gib(12.0));
        assert_eq!(
            smallest_room(std::iter::empty::<&Reading>(), gib(4.0)),
            None
        );
    }

    #[test]
    fn a_nodes_budget_is_its_available_memory_less_the_reserve() {
        let reading = Reading {
            total: gib(16.0),
            available: gib(12.0),
            threads: 20,
            load: 0.0,
            cores: 20.0,
            full_cores: 20.0,
            whole_core_from: 0.0,
            overcommit: processor::Overcommit::default(),
            reserved: 0,
        };
        // 16 GiB: at most 13.6 GiB of tests, 2 GiB kept.
        assert_eq!(node_cap(gib(16.0), DEFAULT_RESERVE), gib(13.6));
        assert_eq!(node_cap(gib(16.0), gib(4.0)), gib(12.0));
        assert_eq!(node_budget(&reading, DEFAULT_RESERVE, 0, 0), gib(10.0));
        // Tests running whose memory the reading shows: their predictions
        // plus what is left beyond the reserve.
        assert_eq!(
            node_budget(&reading, DEFAULT_RESERVE, gib(3.0), 0),
            gib(13.0)
        );
        // A test started after the reading is not in it yet.
        assert_eq!(
            node_budget(&reading, DEFAULT_RESERVE, gib(3.0), gib(3.0)),
            gib(10.0)
        );
    }

    #[test]
    fn the_big_ones_alone_and_fixtures_stay_on_the_machine_of_the_run() {
        let cap = node_cap(gib(16.0), DEFAULT_RESERVE);
        let small = Movable {
            memory: gib(2.0),
            ..Movable::default()
        };
        assert!(may_leave(&small, cap));
        let big = Movable {
            memory: gib(26.0),
            ..small
        };
        assert!(!may_leave(&big, cap));
        assert!(!may_leave(
            &Movable {
                alone: true,
                ..small
            },
            cap
        ));
        assert!(!may_leave(
            &Movable {
                fixture: true,
                ..small
            },
            cap
        ));
        // A test that lost its node twice runs here.
        assert!(!may_leave(
            &Movable {
                lost: true,
                ..small
            },
            cap
        ));
    }

    #[test]
    fn tests_go_to_the_node_with_the_most_room() {
        let long = test(300.0, 2.0, 3.0);
        let short = test(20.0, 1.0, 1.0);
        let candidates = [short.clone(), long.clone()];
        let movable: Vec<Movable> = candidates.iter().map(movable_of).collect();
        let (busy, cap) = node(5.0, &[test(100.0, 4.0, 6.0)]);
        let (idle, _) = node(14.0, &[]);
        let hosts = [busy, idle];
        let caps = [cap, cap];
        // The idle node first, and the longest test first.
        assert_eq!(place(&candidates, &movable, &hosts, &caps), Some((1, 1)));
        // A node left out (None) takes nothing; with only the busy one the
        // test that fits it goes there.
        let (busy, _) = node(5.0, &[test(100.0, 4.0, 6.0)]);
        let hosts = [busy, None];
        assert_eq!(place(&candidates, &movable, &hosts, &caps), Some((1, 0)));
        assert_eq!(place(&candidates, &movable, &[None, None], &caps), None);
    }

    #[test]
    fn a_test_that_fits_no_node_waits_for_the_machine_of_the_run() {
        // A large import and the like: predicted over what a node has.
        let huge = test(900.0, 4.0, 20.0);
        let serial = Candidate {
            alone: true,
            ..test(50.0, 1.0, 1.0)
        };
        let candidates = [huge.clone(), serial.clone()];
        let movable: Vec<Movable> = candidates.iter().map(movable_of).collect();
        let (idle, cap) = node(14.0, &[]);
        assert_eq!(place(&candidates, &movable, &[idle], &[cap]), None);
        // A fixture's setup stays too.
        let small = test(50.0, 1.0, 1.0);
        let fixture = [Movable {
            fixture: true,
            ..movable_of(&small)
        }];
        let (idle, cap) = node(14.0, &[]);
        assert_eq!(place(&[small], &fixture, &[idle], &[cap]), None);
    }

    #[test]
    fn a_node_holds_its_own_memory_and_ui_entries() {
        // 6 GiB left beyond the reserve: a 5 GiB test fits, a 7 GiB one not.
        let (host, cap) = node(8.0, &[]);
        let fits = test(60.0, 1.0, 5.0);
        let over = test(600.0, 1.0, 7.0);
        let candidates = [over.clone(), fits.clone()];
        let movable: Vec<Movable> = candidates.iter().map(movable_of).collect();
        assert_eq!(place(&candidates, &movable, &[host], &[cap]), Some((1, 0)));
        // Twelve UI entries on the node: no thirteenth there, but another
        // node takes it (the cap is per host).
        let ui = Candidate {
            ui: true,
            ..test(30.0, 1.0, 0.5)
        };
        let twelve: Vec<Candidate> = (0..12).map(|_| ui.clone()).collect();
        let (full, cap) = node(14.0, &twelve);
        let candidates = [ui.clone()];
        let movable = [movable_of(&ui)];
        let (empty, _) = node(14.0, &[]);
        let hosts = [full.clone(), empty];
        assert_eq!(
            place(&candidates, &movable, &hosts, &[cap, cap]),
            Some((0, 1))
        );
        assert_eq!(place(&candidates, &movable, &[full], &[cap]), None);
    }

    #[test]
    fn locks_and_tests_alone_hold_across_the_hosts() {
        let lock = ["cargo_build".to_owned()];
        let locked = Candidate {
            locks: &lock,
            ..test(60.0, 1.0, 1.0)
        };
        // The lock is held by a test on the machine of the run.
        let (mut host, cap) = node(14.0, &[]);
        if let Some(h) = host.as_mut() {
            h.running.add_elsewhere(&locked);
        }
        let candidates = [locked.clone()];
        let movable = [movable_of(&locked)];
        assert_eq!(place(&candidates, &movable, &[host], &[cap]), None);
        // A RUN_SERIAL test runs on the machine of the run: nothing goes
        // to a node beside it.
        let serial = Candidate {
            alone: true,
            serial: true,
            ..test(60.0, 1.0, 1.0)
        };
        let (mut host, cap) = node(14.0, &[]);
        if let Some(h) = host.as_mut() {
            h.running.add_elsewhere(&serial);
        }
        let small = test(10.0, 1.0, 1.0);
        let movable = [movable_of(&small)];
        assert_eq!(
            place(std::slice::from_ref(&small), &movable, &[host], &[cap]),
            None
        );
        // A rerun alone on the machine of the run (mitcad#2870) holds back
        // nothing on the nodes.
        let rerun = Candidate {
            alone: true,
            ..test(60.0, 1.0, 1.0)
        };
        let (mut host, cap) = node(14.0, &[]);
        if let Some(h) = host.as_mut() {
            h.running.add_elsewhere(&rerun);
        }
        assert_eq!(place(&[small], &movable, &[host], &[cap]), Some((0, 0)));
    }

    /// A rerun's `Movable` (mitcad#2870).
    fn rerun_of(c: &Candidate) -> Movable {
        Movable {
            rerun: true,
            ..movable(&c.prediction, false, false, false, true)
        }
    }

    #[test]
    fn reruns_go_alone_to_idle_nodes_first() {
        // A rerun after its memory limit (alone on its host) and a plain
        // test; node 0 runs a test, node 1 and node 2 are idle.
        let rerun = Candidate {
            alone: true,
            ..test(30.0, 1.0, 4.0)
        };
        let plain = test(300.0, 1.0, 0.5);
        let candidates = [plain.clone(), rerun.clone(), rerun.clone()];
        let movable = [movable_of(&plain), rerun_of(&rerun), rerun_of(&rerun)];
        let (busy, cap) = node(13.0, &[test(100.0, 1.0, 1.0)]);
        let (idle1, _) = node(14.0, &[]);
        let (idle2, _) = node(14.0, &[]);
        let caps = [cap, cap, cap];
        // The rerun first (the plain test is ranked higher), on an idle node.
        let hosts = [busy.clone(), idle1.clone(), idle2.clone()];
        assert_eq!(place(&candidates, &movable, &hosts, &caps), Some((1, 1)));
        // The second rerun on the other idle node: as many at once as
        // nodes are idle.
        let (taken, _) = node(14.0, std::slice::from_ref(&rerun));
        let hosts = [busy.clone(), taken.clone(), idle2.clone()];
        assert_eq!(
            place(&candidates[..2], &movable[..2], &hosts, &caps),
            Some((1, 2))
        );
        // Nothing starts beside a rerun on its node: the plain test goes
        // to the busy node.
        assert_eq!(
            place(
                &candidates[..1],
                &movable[..1],
                &[busy.clone(), taken.clone()],
                &caps[..2]
            ),
            Some((0, 0))
        );
        // No node idle: the busy node with the fewest tests takes nothing
        // more until it is idle, the other still takes the plain test.
        let (busier, _) = node(12.0, &[test(100.0, 1.0, 1.0), test(100.0, 1.0, 1.0)]);
        let hosts = [busier, busy];
        assert_eq!(
            place(&candidates[..2], &movable[..2], &hosts, &caps[..2]),
            Some((0, 0))
        );
        let (only, _) = node(13.0, &[test(100.0, 1.0, 1.0)]);
        assert_eq!(
            place(&candidates[..2], &movable[..2], &[only], &caps[..1]),
            None
        );
    }

    #[test]
    fn a_node_takes_tests_up_to_its_threads() {
        // mitcad#2870: one-core tests of 0.5 GiB fill an idle node of 20
        // threads up to its CPU gate (0.9 of 20 cores: 18), not one.
        let small = test(30.0, 1.0, 0.5);
        let mut on_node: Vec<Candidate> = Vec::new();
        loop {
            let (host, cap) = node(14.0, &on_node);
            let candidates = [small.clone()];
            let movable = [movable_of(&small)];
            match place(&candidates, &movable, &[host], &[cap]) {
                Some((0, 0)) => on_node.push(small.clone()),
                Some(other) => panic!("placed {other:?}"),
                None => break,
            }
        }
        assert_eq!(on_node.len(), 18);
    }

    #[test]
    fn the_node_with_the_most_room_in_its_scarcer_resource_first() {
        // node 0: little memory taken but many cores; node 1: more memory
        // taken, few cores. Its processors are node 0's scarcer resource.
        let busy_cpu: Vec<Candidate> = (0..4).map(|_| test(100.0, 3.0, 0.25)).collect();
        let (cpu_bound, cap) = node(13.0, &busy_cpu);
        let (memory_bound, _) = node(10.0, &[test(100.0, 1.0, 3.0)]);
        let small = test(30.0, 1.0, 0.5);
        let hosts = [cpu_bound.clone(), memory_bound.clone()];
        let room0 = room(hosts[0].as_ref().unwrap());
        let room1 = room(hosts[1].as_ref().unwrap());
        assert!(room1 > room0, "{room0} {room1}");
        assert_eq!(
            place(
                std::slice::from_ref(&small),
                &[movable_of(&small)],
                &hosts,
                &[cap, cap]
            ),
            Some((0, 1))
        );
        // Equal rooms: the first listed.
        let (a, _) = node(14.0, &[]);
        let (b, _) = node(14.0, &[]);
        assert_eq!(
            place(
                std::slice::from_ref(&small),
                &[movable_of(&small)],
                &[a, b],
                &[cap, cap]
            ),
            Some((0, 0))
        );
    }

    #[test]
    fn ui_entries_spread_evenly_over_the_nodes() {
        // node 0 has the most room (nothing else runs there) but two UI
        // entries; node 1 runs a larger test and no UI entry: the UI entry
        // goes to node 1, a test that is no UI entry to node 0.
        let ui = Candidate {
            ui: true,
            ..test(30.0, 1.0, 0.5)
        };
        let (with_ui, cap) = node(14.0, &[ui.clone(), ui.clone()]);
        let (busier, _) = node(9.0, &[test(300.0, 4.0, 4.0)]);
        let hosts = [with_ui, busier];
        let caps = [cap, cap];
        assert!(room(hosts[0].as_ref().unwrap()) > room(hosts[1].as_ref().unwrap()));
        assert_eq!(
            place(std::slice::from_ref(&ui), &[movable_of(&ui)], &hosts, &caps),
            Some((0, 1))
        );
        let plain = test(30.0, 1.0, 0.5);
        assert_eq!(
            place(
                std::slice::from_ref(&plain),
                &[movable_of(&plain)],
                &hosts,
                &caps
            ),
            Some((0, 0))
        );
        // Placed one by one, twelve UI entries over three empty nodes: four
        // each, never more than one apart on the way.
        let mut on: [Vec<Candidate>; 3] = Default::default();
        for _ in 0..12 {
            let built: Vec<(Option<Host>, u64)> = on.iter().map(|r| node(14.0, r)).collect();
            let hosts: Vec<Option<Host>> = built.iter().map(|(h, _)| h.clone()).collect();
            let caps: Vec<u64> = built.iter().map(|(_, c)| *c).collect();
            let (_, h) =
                place(std::slice::from_ref(&ui), &[movable_of(&ui)], &hosts, &caps).unwrap();
            on[h].push(ui.clone());
            let counts: Vec<usize> = on.iter().map(Vec::len).collect();
            let (low, high) = (counts.iter().min().unwrap(), counts.iter().max().unwrap());
            assert!(high - low <= 1, "{counts:?}");
        }
        assert!(on.iter().all(|r| r.len() == 4));
    }

    #[test]
    fn this_machine_runs_first_what_cannot_go_to_a_node() {
        let cap = node_cap(gib(16.0), DEFAULT_RESERVE);
        let small = Movable {
            memory: gib(1.0),
            ..Movable::default()
        };
        let fixture = Movable {
            fixture: true,
            ..small
        };
        let big = Movable {
            memory: gib(20.0),
            ..small
        };
        assert!(!stays_here(&small, &[cap]));
        assert!(stays_here(&fixture, &[cap]));
        assert!(stays_here(&big, &[cap]));
        // Without a node that takes tests everything stays here.
        assert!(stays_here(&small, &[]));
        // Of the tests this machine admits, the fixture's setup and the big
        // one go first; the small one waits for a node.
        assert_eq!(here_first(&[small, fixture, big], &[cap]), vec![1, 2]);
        // When only tests a node could run are admitted here (no node
        // takes them now), this machine still runs them.
        assert_eq!(here_first(&[small, small], &[cap]), vec![0, 1]);
        assert!(here_first(&[], &[cap]).is_empty());
        // A rerun a node could take never starts here: it waits for an
        // idle node; one no node can take runs here, and so does any
        // without a node.
        let rerun = Movable {
            rerun: true,
            ..small
        };
        assert_eq!(here_first(&[rerun, small], &[cap]), vec![1]);
        assert!(here_first(&[rerun], &[cap]).is_empty());
        let big_rerun = Movable { rerun: true, ..big };
        assert_eq!(here_first(&[big_rerun, small], &[cap]), vec![0]);
        assert_eq!(here_first(&[rerun], &[]), vec![0]);
        // A rerun after its node was left out (mitcad#3517) may start here
        // too when no idle node took it: it never waits for an idle node
        // that other work keeps busy.
        let node_lost = Movable {
            node_lost: true,
            ..rerun
        };
        assert_eq!(here_first(&[node_lost], &[cap]), vec![0]);
        assert_eq!(here_first(&[node_lost, rerun, small], &[cap]), vec![0, 2]);
        // What only this machine can run still goes first.
        assert_eq!(here_first(&[node_lost, fixture], &[cap]), vec![1]);
    }

    #[test]
    fn a_rerun_after_a_left_out_node_starts_here_when_no_idle_node_takes_it() {
        // The run's last test came back from a node left out; the only node
        // that answers runs other work (another check's entries), so no
        // node is idle and `place` holds that node for the rerun.
        let candidates = [test(120.0, 1.0, 2.0)];
        let movable = [Movable {
            node_lost: true,
            ..rerun_of(&candidates[0])
        }];
        let (busy, cap) = node(8.0, &[test(600.0, 2.0, 2.0)]);
        let hosts = [busy];
        assert_eq!(place(&candidates, &movable, &hosts, &[cap]), None);
        // This machine takes it (mitcad#3517); before, it waited for an
        // idle node, for as long as the node was kept busy.
        assert_eq!(here_first(&movable, &[cap]), vec![0]);
        // On an idle node it still goes there first.
        let (idle, cap) = node(14.0, &[]);
        assert_eq!(place(&candidates, &movable, &[idle], &[cap]), Some((0, 0)));
    }

    #[test]
    fn a_long_entry_waits_for_a_node_while_this_machine_is_busy() {
        // mitcad#3963: a long entry found the nodes full and started here
        // while this machine compiled the next bundle (1095 s against 650
        // to 710 s on a node).
        assert!(for_a_node(650.0, false, false, 0.95, 0.9, false));
        assert!(for_a_node(300.0, false, false, 0.9, 0.9, false));
        assert!(!for_a_node(650.0, false, false, 0.5, 0.9, false));
        // A UI entry from `schedule::LONG_WALL` only, as before mitcad#4906.
        assert!(!for_a_node(120.0, true, false, 0.95, 0.9, false));
        assert!(for_a_node(300.0, true, false, 0.95, 0.9, false));
        // mitcad#4067: calm here, it still waits while a node will take it.
        assert!(for_a_node(650.0, false, false, 0.1, 0.9, true));
        assert!(for_a_node(240.0, false, false, 0.1, 0.9, true));
        assert!(!for_a_node(120.0, true, false, 0.1, 0.9, true));
        // mitcad#4906: an entry of `NODE_WALL` or more that is not a UI
        // entry waits too; a test with no history (guessed at 60 s) or a
        // shorter one does not.
        assert!(for_a_node(120.0, false, false, 0.95, 0.9, false));
        assert!(for_a_node(NODE_WALL, false, false, 0.1, 0.9, true));
        assert!(!for_a_node(60.0, false, false, 0.1, 0.9, true));
        assert!(!for_a_node(60.0, false, false, 0.95, 0.9, false));
        // mitcad#7329: predicted from its own runs it waits from `WAIT_WALL`
        // on, a UI entry too; not a shorter one, nor one no node will take
        // while this machine is calm.
        for ui in [false, true] {
            assert!(for_a_node(WAIT_WALL, ui, true, 0.1, 0.9, true));
            assert!(for_a_node(56.0, ui, true, 0.95, 0.9, false));
            assert!(!for_a_node(56.0, ui, true, 0.5, 0.9, false));
            assert!(!for_a_node(WAIT_WALL - 1.0, ui, true, 0.95, 0.9, true));
        }
        let cap = node_cap(gib(16.0), DEFAULT_RESERVE);
        let long = Movable {
            memory: gib(2.0),
            for_a_node: true,
            ..Movable::default()
        };
        let small = Movable {
            memory: gib(1.0),
            ..Movable::default()
        };
        let fixture = Movable {
            fixture: true,
            ..small
        };
        // Not here while a node could take it; the rest as before.
        assert_eq!(here_first(&[long, small], &[cap]), vec![1]);
        assert!(here_first(&[long], &[cap]).is_empty());
        assert_eq!(here_first(&[long, fixture], &[cap]), vec![1]);
        // Here when no node could: none takes tests, or it is too large.
        assert_eq!(here_first(&[long], &[]), vec![0]);
        let big_long = Movable {
            memory: gib(20.0),
            ..long
        };
        assert_eq!(here_first(&[big_long], &[cap]), vec![0]);
        // Back from a node left out it may start here as before
        // (mitcad#3517).
        let lost = Movable {
            rerun: true,
            node_lost: true,
            ..long
        };
        assert_eq!(here_first(&[lost], &[cap]), vec![0]);
        // With this machine calm it is as any other test.
        let calm = Movable {
            for_a_node: false,
            ..long
        };
        assert_eq!(here_first(&[calm], &[cap]), vec![0]);

        // On the nodes: node 0 is full (all its threads run tests) and
        // holds the long entry once one of them ends; node 1 has a slot but
        // a budget that never holds the long entry's memory.
        let candidates = [test(650.0, 1.0, 8.0), test(60.0, 1.0, 1.0)];
        let movable = [
            Movable {
                for_a_node: true,
                ..movable_of(&candidates[0])
            },
            movable_of(&candidates[1]),
        ];
        let full: Vec<Candidate> = (0..20).map(|_| test(100.0, 0.5, 0.1)).collect();
        let (a, cap_a) = node(12.0, &full);
        let (b, cap_b) = node(6.0, &full[..19]);
        let hosts = [a, b];
        let caps = [cap_a, cap_b];
        // Node 0 is held for the long entry (mitcad#4038: not node 1, the
        // one with fewer tests running, which would wait for nothing): the
        // short one takes node 1's slot.
        assert_eq!(place(&candidates, &movable, &hosts[..1], &caps[..1]), None);
        assert_eq!(place(&candidates, &movable, &hosts, &caps), Some((1, 1)));
        // A node that takes it takes it first, before the short entry.
        let (idle, cap_idle) = node(14.0, &[]);
        let hosts = [hosts[0].clone(), idle];
        let caps = [cap_a, cap_idle];
        assert_eq!(place(&candidates, &movable, &hosts, &caps), Some((0, 1)));
    }

    #[test]
    fn a_node_is_held_for_a_long_entry_that_none_takes() {
        // mitcad#4038: a big check's longest entry (4.2 GiB predicted) fit
        // no node: each GiB a node freed went to a shorter entry, and it
        // waited minutes after the compile gate and ended the run.
        let long = test(700.0, 1.0, 4.2);
        let short = test(60.0, 1.0, 1.0);
        let candidates = [long.clone(), short.clone()];
        let movable = [movable_of(&long), movable_of(&short)];
        let five: Vec<Candidate> = (0..5).map(|_| test(100.0, 0.5, 1.0)).collect();
        // Node 0: 5 GiB running, budget 7 GiB (2 free); node 1: 5 GiB
        // running, budget 9 GiB (4 free). Neither takes the long entry now,
        // both take the short one; both hold the long one once their tests
        // have ended.
        let (a, cap_a) = node(4.0, &five);
        let (b, cap_b) = node(6.0, &five);
        let caps = [cap_a, cap_b];
        let hosts = [a.clone(), b.clone()];
        for (h, host) in hosts.iter().enumerate() {
            let host = host.as_ref().unwrap();
            assert!(!takes(&long, &movable[0], host, caps[h]));
            assert!(takes(&short, &movable[1], host, caps[h]));
        }
        // Node 1, with the most memory free, is held for the long entry:
        // the short one goes to node 0, though node 1 has more room.
        assert_eq!(place(&candidates, &movable, &hosts, &caps), Some((1, 0)));
        assert_eq!(
            drain_for(
                &long,
                &movable[0],
                &[(0, hosts[0].as_ref().unwrap())],
                &caps,
                &[]
            ),
            Some(0)
        );
        // Before (an entry not long) the short one went to node 1.
        let mut shorter = long.clone();
        shorter.prediction.wall = 200.0;
        let without = [shorter, short.clone()];
        assert_eq!(place(&without, &movable, &hosts, &caps), Some((1, 1)));
        // With node 1 alone, the short one waits rather than taking its
        // memory.
        let only = [None, b.clone()];
        assert_eq!(place(&candidates, &movable, &only, &caps), None);
        // Once a test there has ended the long entry fits: it starts there.
        let (drained, _) = node(7.0, &five[..4]);
        let hosts = [a.clone(), drained];
        assert_eq!(place(&candidates, &movable, &hosts, &caps), Some((0, 1)));
        // An idle node that does not take it, or one whose budget never
        // holds it, is not held: the short one starts there.
        let (idle_small, _) = node(5.0, &[]);
        let hosts = [None, idle_small];
        assert_eq!(place(&candidates, &movable, &hosts, &caps), Some((1, 1)));
        let (small, _) = node(3.5, &five[..1]);
        let hosts = [None, small];
        assert_eq!(place(&candidates, &movable, &hosts, &caps), Some((1, 1)));
        // At most half of the nodes (at least one) are held: of two long
        // entries that wait, only one holds a node of the two.
        let other_long = test(650.0, 1.0, 4.2);
        let candidates = [long.clone(), other_long.clone(), short.clone()];
        let movable = [
            movable_of(&long),
            movable_of(&other_long),
            movable_of(&short),
        ];
        let hosts = [a, b];
        assert_eq!(place(&candidates, &movable, &hosts, &caps), Some((2, 0)));
        assert_eq!(long_holds(1), 1);
        assert_eq!(long_holds(9), 4);
        // A rerun keeps its own rule: it waits for its node to be idle, so
        // the short one does not start there either.
        let rerun = Movable {
            rerun: true,
            ..movable_of(&long)
        };
        let (c, cap_c) = node(6.0, &five);
        assert_eq!(
            place(
                &[long.clone(), short.clone()],
                &[rerun, movable_of(&short)],
                &[c],
                &[cap_c]
            ),
            None
        );
    }

    #[test]
    fn a_long_entry_waits_for_a_node_that_will_take_it_while_this_machine_is_calm() {
        // mitcad#4067: at the compile gate this machine was calm for a
        // moment, and an entry predicted 544 s and 4.2 GiB started here with
        // the nodes full; the check's tests filled this machine at once, and
        // it ran 1307 s (498 s on a node) and ended the run.
        let long = test(544.0, 1.0, 4.2);
        let m = movable_of(&long);
        let five: Vec<Candidate> = (0..5).map(|_| test(100.0, 0.5, 1.0)).collect();
        // A node with tests running whose budget holds it once they end:
        // it will take it, though it does not now.
        let (busy, cap) = node(6.0, &five);
        let busy_host = busy.as_ref().unwrap();
        assert!(!takes(&long, &m, busy_host, cap));
        assert!(drains_to(&long, &m, busy_host, cap));
        assert!(will_take(&long, &m, busy_host, cap));
        // A node that takes it now will take it.
        let (idle, cap_idle) = node(14.0, &[]);
        assert!(will_take(&long, &m, idle.as_ref().unwrap(), cap_idle));
        // Not an idle node that refuses it (its memory never holds it), nor
        // a busy one whose budget never holds it, nor a node it may not go
        // to (larger than the node's cap).
        let (idle_small, cap_small) = node(5.0, &[]);
        assert!(!will_take(
            &long,
            &m,
            idle_small.as_ref().unwrap(),
            cap_small
        ));
        let (small, cap_small) = node(3.5, &five[..1]);
        assert!(!will_take(&long, &m, small.as_ref().unwrap(), cap_small));
        let huge = test(544.0, 1.0, 20.0);
        assert!(!will_take(&huge, &movable_of(&huge), busy_host, cap));
        // Over the nodes: one that will is enough; none (no node, or only
        // those that take nothing now, None) is not.
        assert!(will_take_any(
            &long,
            &m,
            &[None, idle_small.clone(), busy.clone()],
            &[0, cap_small, cap]
        ));
        assert!(!will_take_any(
            &long,
            &m,
            &[None, idle_small],
            &[0, cap_small]
        ));
        assert!(!will_take_any(&long, &m, &[], &[]));
        // So with this machine calm it waits for that node (not here), and
        // starts here when no node will take it.
        let waits = Movable {
            for_a_node: for_a_node(long.prediction.wall, false, false, 0.1, 0.9, true),
            ..m
        };
        assert_eq!(here_first(&[waits], &[cap]), Vec::<usize>::new());
        let alone = Movable {
            for_a_node: for_a_node(long.prediction.wall, false, false, 0.1, 0.9, false),
            ..m
        };
        assert_eq!(here_first(&[alone], &[cap]), vec![0]);
        // The node then takes it before any shorter entry once it has room.
        let (drained, _) = node(7.0, &five[..4]);
        let short = test(60.0, 1.0, 1.0);
        assert_eq!(
            place(
                &[short.clone(), long.clone()],
                &[movable_of(&short), waits],
                &[drained],
                &[cap]
            ),
            Some((1, 0))
        );
    }

    #[test]
    fn an_entry_of_a_few_minutes_waits_for_a_node_but_holds_none() {
        // mitcad#4906: `geometry.fillet_web_pocket_cusps`, predicted 140 s
        // (not a long entry), started on the machine of the run while no
        // node took it at that moment, and took 209 to 211 s of CPU there
        // beside the next bundle's build against 123 to 141 s on the nodes.
        // It now waits for a node that will take it, as a long entry does,
        // but a node is not held for it: the node takes shorter tests
        // meanwhile and it once it has room.
        let five: Vec<Candidate> = (0..5).map(|_| test(100.0, 0.5, 1.0)).collect();
        let (busy, cap) = node(6.0, &five);
        let busy_host = busy.as_ref().unwrap();
        let fillet = test(140.0, 1.0, 4.2);
        assert!(!schedule::long_entry(&fillet));
        let plain = movable_of(&fillet);
        assert!(!takes(&fillet, &plain, busy_host, cap));
        let node_will_take = will_take(&fillet, &plain, busy_host, cap);
        assert!(node_will_take);
        let waits = Movable {
            for_a_node: for_a_node(
                fillet.prediction.wall,
                false,
                false,
                0.1,
                0.9,
                node_will_take,
            ),
            ..plain
        };
        assert!(waits.for_a_node);
        assert!(here_first(&[waits], &[cap]).is_empty());
        // With no node that will take it, it starts here as before.
        let alone = Movable {
            for_a_node: for_a_node(fillet.prediction.wall, false, false, 0.1, 0.9, false),
            ..plain
        };
        assert_eq!(here_first(&[alone], &[cap]), vec![0]);
        // The busy node is not held for it: a shorter test starts there.
        let short = test(30.0, 1.0, 1.0);
        assert_eq!(
            place(
                &[fillet.clone(), short.clone()],
                &[waits, movable_of(&short)],
                std::slice::from_ref(&busy),
                &[cap]
            ),
            Some((1, 0))
        );
        // A long entry in its place holds the node (mitcad#4038).
        let long = test(544.0, 1.0, 4.2);
        assert_eq!(
            place(
                &[long.clone(), short.clone()],
                &[movable_of(&long), movable_of(&short)],
                std::slice::from_ref(&busy),
                &[cap]
            ),
            None
        );
        // Once the node has room, it goes there before the shorter test.
        let (roomy, _) = node(7.0, &five[..4]);
        assert_eq!(
            place(
                &[short.clone(), fillet.clone()],
                &[movable_of(&short), waits],
                &[roomy],
                &[cap]
            ),
            Some((1, 0))
        );
    }

    #[test]
    fn the_old_order_is_a_switch() {
        assert!(local_first(true));
        assert!(!switch_value(None));
        for off in ["", "0", "no", "OFF", "false"] {
            assert!(!switch_value(Some(off)), "{off}");
        }
        for on in ["1", "yes", "on"] {
            assert!(switch_value(Some(on)), "{on}");
        }
        assert!(placement_line(true).contains("--local-first"));
        assert!(placement_line(false).contains("the nodes first"));
    }

    #[test]
    fn two_long_tests_on_a_hybrid_node_keep_their_cores() {
        // mitcad#4946: cli.f3d_edit_reported and cli.f3d_mirrored_assembly
        // (about two cores each) on a node of 20 threads beside one-core
        // tests. Counted by its threads the node took 14 more beside them
        // (18 busy threads of 20), and both ran at half speed on its
        // efficiency cores and second threads; counted by what its
        // processor runs at full speed (11.5, 0.9 of it: 10.35) it takes 6.
        let long = test(200.0, 2.0, 1.0);
        let small = test(30.0, 1.0, 0.25);
        let fill = |reading: &Reading, one: &Candidate| {
            let mut on_node = vec![long.clone(), long.clone()];
            loop {
                let (host, cap) = node_of(reading, &on_node);
                match place(
                    std::slice::from_ref(one),
                    &[movable_of(one)],
                    &[host],
                    &[cap],
                ) {
                    Some((0, 0)) => on_node.push(one.clone()),
                    Some(other) => panic!("placed {other:?}"),
                    None => break,
                }
            }
            on_node.len() - 2
        };
        // Counted without mitcad#4906's whole cores for the entries of 75 s
        // or more (`whole-core-from 240`), as this rule was made.
        let hybrid = Reading {
            whole_core_from: schedule::LONG_WALL,
            ..hybrid_node(0.0)
        };
        let threads = Reading {
            cores: 20.0,
            full_cores: 20.0,
            ..hybrid
        };
        assert_eq!(fill(&threads, &small), 14);
        assert_eq!(fill(&hybrid, &small), 6);
        // Tests predicted at a tenth of a core each pass the CPU gate long
        // after the processor is full: its most tests at once are what it
        // runs at full speed (12 with the two), not its 20 threads (18).
        let tiny = test(30.0, 0.1, 0.25);
        assert_eq!(fill(&threads, &tiny), 18);
        assert_eq!(fill(&hybrid, &tiny), 10);
        // mitcad#4906: the two entries of 200 s keep whole cores by default,
        // so the gate counts the node's 10 whole cores (6 performance cores
        // and 8 efficiency cores at half): 0.9 of 10 less their 4 cores
        // leaves 5 one-core tests, and 8 tiny ones (10 tests at once).
        let whole = hybrid_node(0.0);
        assert_eq!(fill(&whole, &small), 5);
        assert_eq!(fill(&whole, &tiny), 8);
    }

    #[test]
    fn the_edit_test_of_mitcad_4946_waits_for_a_node() {
        // mitcad#4946: `cli.f3d_edit_reported`, predicted 177 to 235 s from
        // its runs on nodes, was no long entry and started on the machine
        // of the run at the compile gate in 11 of the 18 checks from
        // bundle-dev-952 to -966 (that machine calm for a moment, the
        // nodes at their CPU gate), where it ran 292 to 401 s beside the
        // next bundle's build (170 to 258 s on a node). Under mitcad#4906's
        // rule (`NODE_WALL`) it waits for a node in all of them, without
        // being a long entry.
        for wall in [177.0, 235.0] {
            assert!(!schedule::long_entry(&test(wall, 1.6, 0.8)));
            assert!(for_a_node(wall, false, false, 0.1, 0.9, true));
            assert!(for_a_node(wall, false, false, 0.95, 0.9, false));
        }
        // 17 one-core tests of the node's 18 under its gate: it refuses the
        // 1.6 cores now and will take them once one of those has ended.
        let edit = test(180.0, 1.6, 0.8);
        let busy: Vec<Candidate> = (0..17).map(|_| test(100.0, 1.0, 0.25)).collect();
        let (host, cap) = node(12.0, &busy);
        let plain = movable_of(&edit);
        assert!(!takes(&edit, &plain, host.as_ref().unwrap(), cap));
        let will = will_take(&edit, &plain, host.as_ref().unwrap(), cap);
        assert!(will);
        let waits = Movable {
            for_a_node: for_a_node(edit.prediction.wall, false, false, 0.1, 0.9, will),
            ..plain
        };
        let short = test(60.0, 1.0, 0.5);
        let movable = [waits, movable_of(&short)];
        // Not here; a short test still starts here.
        assert_eq!(here_first(&movable, &[cap]), vec![1]);
        // The node is not held for it (no long entry): a one-core test,
        // which fits under the gate (0.85 + 0.05), takes the room meanwhile.
        let candidates = [edit.clone(), short.clone()];
        assert_eq!(place(&candidates, &movable, &[host], &[cap]), Some((1, 0)));
        // With room for it, the node takes it before the shorter test.
        let (roomy, cap) = node(14.0, &busy[..2]);
        assert_eq!(place(&candidates, &movable, &[roomy], &[cap]), Some((0, 0)));
    }

    #[test]
    fn a_node_refusing_by_the_lanes_share_will_take_the_entry_later() {
        // mitcad#4946: at the compile gate the check's priority lane waits
        // while the nodes fill. A node at its CPU gate whose other tests
        // hold more than their share of its memory refuses
        // `cli.f3d_edit_reported` (180 s, 1.6 cores, 2 GiB) by the lane's
        // share before its load is read. That share is freed as those tests
        // end, so the node will take it: it waits for the node rather than
        // starting on the calm machine of the run.
        let edit = test(180.0, 1.6, 2.0);
        let busy: Vec<Candidate> = (0..10).map(|_| test(100.0, 1.9, 1.0)).collect();
        let (host, cap) = node(6.0, &busy);
        let mut host = host.unwrap();
        host.now.lane_waiting = true;
        assert_eq!(
            schedule::admit_node(&edit, &host.running, &host.now, &host.limits),
            Err(Refusal::LaneReserve)
        );
        let plain = movable_of(&edit);
        assert!(!takes(&edit, &plain, &host, cap));
        assert!(drains_to(&edit, &plain, &host, cap));
        let will = will_take_any(&edit, &plain, &[Some(host.clone())], &[cap]);
        assert!(will);
        let waits = Movable {
            for_a_node: for_a_node(edit.prediction.wall, false, false, 0.1, 0.9, will),
            ..plain
        };
        assert!(here_first(&[waits], &[cap]).is_empty());
        // A long entry is not held back by the lane's share: the node is
        // held for one only for what it is (its load here), as before.
        let long = test(300.0, 1.6, 2.0);
        assert_eq!(
            schedule::admit_node(&long, &host.running, &host.now, &host.limits),
            Err(Refusal::Cpu)
        );
        // An idle node refuses nothing for its tests: none to wait for.
        let (idle, idle_cap) = node(14.0, &[]);
        assert!(!drains_to(&edit, &plain, idle.as_ref().unwrap(), idle_cap));
    }
}
