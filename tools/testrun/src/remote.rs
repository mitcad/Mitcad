// SPDX-License-Identifier: MIT
//! A test on a cluster node (mitcad#2843, README.md "Cluster nodes"): the
//! runner starts `ssh <node> <this program> --node-exec` and writes the
//! job, one line of JSON, to its standard input; on the node the same
//! program (the build tree is on the shared file system at the same path)
//! enters the working folder, starts the command as the runner would start
//! it here (`sys::spawn`: a systemd scope of its own with the test's
//! memory limit, its working set sampled, `wait4`'s CPU time), its output
//! into the test's log on the shared file system, and answers with one
//! result line on its standard output, which ssh carries back into a reply
//! file beside the log.
//!
//! The runner keeps ssh's standard input open while the test runs: when
//! it closes it (a timeout, the runner stopping) or the connection drops,
//! the node's side sees the end of its input and kills the test. A reply
//! without a result line (ssh could not connect, the connection was lost,
//! the node could not start the command) is a lost node, never a result
//! of the test (`End::Lost`).
//!
//! Files the runner's machine has just written (a crate's test binaries
//! linked a moment ago, its table) may be absent on a node for a while: its
//! NFS client keeps an earlier lookup's absence cached. The job names the
//! files its command reads that the runner sees (`Job::needs`); the node's
//! side waits until it sees them too, reading their folders again (which
//! drops the cached absence), for at most `VISIBLE_WAIT` (`wait_visible`,
//! mitcad#2906). A file the runner does not see is not named, so a file
//! that is really missing still fails the test at once.

use std::fs::{self, File};
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};

use crate::backtrace::{self, Place, Reader};
use crate::crash;
use crate::ctest;
use crate::limit::{self, TimeLimit};
use crate::processor::{self, Processor};
use crate::scratch::{self, Scratch};
use crate::sys::{self, Exit, Spec, Usage};

/// The start of the node's result line.
pub const RESULT: &str = "mitcad-testrun-node-result ";
/// `--on-node`'s exit status when the node was lost before the command
/// ended (EX_TEMPFAIL): the caller runs the command elsewhere.
pub const LOST_EXIT: u8 = 75;
/// `--on-node`'s exit status when the command was over its time limit, as
/// `timeout`'s.
const LATE_EXIT: u8 = 124;
/// After the runner closed a test's input, how long ssh gets to bring the
/// node's answer before it is killed.
const HARD_KILL_AFTER: Duration = Duration::from_secs(15);
/// How long a command that is over its own time limit (`Job::time_limit`) gets
/// to clean up after SIGTERM before it is killed.
const COMMAND_KILL_AFTER: Duration = Duration::from_secs(30);
/// How often the node's side polls its test.
const POLL: Duration = Duration::from_millis(100);
/// How long the node's side waits for the files a job needs to become
/// visible: beyond the NFS attribute cache's longest default (60 s), after
/// which even a cached absence is looked up again.
pub const VISIBLE_WAIT: Duration = Duration::from_secs(90);
/// How often the node's side reads the folders of files not yet visible.
const VISIBLE_POLL: Duration = Duration::from_millis(500);

/// Variables of the runner's environment that a node does not take: the
/// node's own session has its own (display, session bus, runtime folder,
/// home, ssh, the shell's and systemd's own).
const LOCAL_ONLY: &[&str] = &[
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "XAUTHORITY",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "PWD",
    "OLDPWD",
    "SHLVL",
    "_",
    "TERM",
    "MAIL",
    "INVOCATION_ID",
    "JOURNAL_STREAM",
    "MANAGERPID",
    "SYSTEMD_EXEC_PID",
    "NOTIFY_SOCKET",
    "WATCHDOG_PID",
    "WATCHDOG_USEC",
];
const LOCAL_PREFIXES: &[&str] = &["SSH_", "XDG_", "DBUS_", "LISTEN_", "MEMORY_PRESSURE_"];

/// The variables of the runner's environment a node takes: all but those
/// of the runner's own session (`LOCAL_ONLY`, `LOCAL_PREFIXES`).
pub fn forwarded(vars: impl Iterator<Item = (String, String)>) -> Vec<(String, String)> {
    vars.filter(|(name, _)| {
        !LOCAL_ONLY.contains(&name.as_str()) && !LOCAL_PREFIXES.iter().any(|p| name.starts_with(p))
    })
    .collect()
}

/// What a node runs: the command as `sys::Spec` gives it, in a working
/// folder, with the variables to set on top of the node's session's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub cwd: PathBuf,
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub log: PathBuf,
    pub limit: Option<u64>,
    pub seq: u64,
    pub cgroup: bool,
    /// Files the command reads that the runner's machine sees when it
    /// sends the job; the node waits until it sees them (`wait_visible`).
    #[serde(default)]
    pub needs: Vec<PathBuf>,
    /// The modification times the runner saw of the files in `needs`, by
    /// index (milliseconds since the epoch; none where it could not read
    /// one): the node waits until each file it sees is that new too
    /// (`wait_visible`, mitcad#3021), so that a binary an earlier build
    /// left there, still in the node's cache, does not count as the one
    /// linked a moment ago.
    #[serde(default)]
    pub modified: Vec<Option<u64>>,
    /// The node answers with its processor too (`Answer::processor`, the
    /// probe's, mitcad#4938).
    #[serde(default)]
    pub processor: bool,
    /// The test's time limit, seconds: the runner gives the test up
    /// `runner::GRACE` after it, so a crash's backtrace ends before that.
    #[serde(default)]
    pub timeout: Option<f64>,
    /// The ctest it runs: the node's side keeps that test's `timeout`
    /// (`limit::TimeLimit`, W-144). None: nobody there stops it.
    #[serde(default)]
    pub test: Option<String>,
    /// The time limit of a command that is no ctest (`--on-node`'s
    /// `--time-limit`, W-540), seconds: the node's side keeps it and ends the
    /// command as `timeout -k 30` does.
    #[serde(default)]
    pub time_limit: Option<f64>,
}

impl Job {
    /// A test's spec as a job: the runner's environment (`forwarded`) with
    /// the spec's variables on top, in the runner's working folder.
    pub fn of(spec: &Spec, cwd: PathBuf) -> Job {
        let mut env = forwarded(std::env::vars());
        env.extend(spec.env.iter().cloned());
        Job {
            cwd,
            program: spec.program.clone(),
            args: spec.args.clone(),
            env,
            log: spec.log.clone(),
            limit: spec.limit,
            seq: spec.seq,
            cgroup: spec.cgroup,
            needs: Vec::new(),
            modified: Vec::new(),
            processor: false,
            timeout: None,
            test: None,
            time_limit: None,
        }
    }

    /// Names a file the command reads, with its modification time as this
    /// machine sees it now (`needs`, `modified`).
    pub fn need(&mut self, path: PathBuf) {
        self.modified.push(modified_ms(&path));
        self.needs.push(path);
    }

    pub fn line(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn parse(line: &str) -> Result<Job, String> {
        serde_json::from_str(line.trim()).map_err(|e| format!("not a job: {e}"))
    }

    /// The job as this process starts it: in the job's working folder, set
    /// for the started process alone (`Spec::cwd`, mitcad#5203), with a
    /// relative log or program path (one with a folder in it; a bare name is
    /// looked up in `PATH`) taken from that folder, as when the node's
    /// process itself moved there.
    fn spec(&self, cgroup: bool) -> Spec {
        let in_folder = Path::new(&self.program)
            .parent()
            .is_some_and(|folder| !folder.as_os_str().is_empty());
        let program = if in_folder {
            self.cwd.join(&self.program).to_string_lossy().into_owned()
        } else {
            self.program.clone()
        };
        Spec {
            program,
            args: self.args.clone(),
            log: self.cwd.join(&self.log),
            limit: self.limit,
            seq: self.seq,
            cgroup,
            env: self.env.clone(),
            cwd: Some(self.cwd.clone()),
        }
    }
}

/// The node's answer: how the command ended and what it used, or why it
/// could not run (`error`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub success: bool,
    pub code: Option<i32>,
    pub cpu: f64,
    pub peak: u64,
    pub over_memory: bool,
    pub tree: bool,
    /// Killed on the node because the runner closed its input.
    pub stopped: bool,
    /// How long it waited for a processor, seconds, and whether the node
    /// stopped it at its time limit (W-144).
    #[serde(default)]
    pub waited: f64,
    #[serde(default)]
    pub late: bool,
    #[serde(default)]
    pub error: Option<String>,
    /// The node's processor, where the job asked for it (`Job::processor`)
    /// and the node's `/sys` tells it (`processor::here`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub processor: Option<Processor>,
}

/// The processor of the node's answer in a reply (`parse_reply`'s result
/// line), None without one.
pub fn reply_processor(text: &str) -> Option<Processor> {
    text.lines()
        .rev()
        .find_map(|line| line.strip_prefix(RESULT))
        .and_then(|json| serde_json::from_str::<Answer>(json).ok())
        .and_then(|answer| answer.processor)
}

impl Answer {
    fn error(message: String) -> Answer {
        Answer {
            error: Some(message),
            ..Answer::default()
        }
    }
}

/// How a test on a node ended.
#[derive(Clone, Debug, PartialEq)]
pub enum End {
    Done {
        exit: Exit,
        usage: Usage,
    },
    /// No result came back: the node or the connection to it was lost, or
    /// the node could not start the command.
    Lost(String),
    /// ssh ended with exit 255 and said nothing (mitcad#3451): it was
    /// signalled on this machine (OpenSSH exits 255 without a word on
    /// SIGTERM), not turned away by the node, which always says why
    /// ("Connection closed by", "Timeout, server not responding",
    /// "Permission denied"). The runner keeps the node while its agent
    /// answers (`runner::cut_keeps_node`).
    Cut(String),
}

/// The reply ssh brought back (the node's standard output and error and
/// ssh's own messages) and ssh's exit status, as an end: the last result
/// line, else lost with the reply's last line as the reason (cut when ssh
/// ended with 255 and an empty reply).
pub fn parse_reply(text: &str, ssh_code: Option<i32>) -> End {
    let answer = text
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix(RESULT))
        .map(serde_json::from_str::<Answer>);
    match answer {
        Some(Ok(answer)) => match answer.error {
            Some(error) => End::Lost(format!("the node could not run it: {error}")),
            None => End::Done {
                exit: Exit {
                    success: answer.success,
                    code: answer.code,
                },
                usage: Usage {
                    cpu: answer.cpu,
                    peak: answer.peak,
                    over_memory: answer.over_memory,
                    tree: answer.tree,
                    waited: answer.waited,
                    late: answer.late,
                },
            },
        },
        Some(Err(e)) => End::Lost(format!("the node's answer does not parse: {e}")),
        None => {
            let last = text.lines().rev().find(|l| !l.trim().is_empty());
            let status = match ssh_code {
                Some(code) => format!("ssh exit {code}"),
                None => "ssh killed".to_owned(),
            };
            match last {
                Some(line) => End::Lost(format!(
                    "no answer from the node ({status}: {})",
                    line.trim()
                )),
                None if ssh_code == Some(255) => {
                    End::Cut(format!("no answer from the node ({status}, nothing said)"))
                }
                None => End::Lost(format!("no answer from the node ({status})")),
            }
        }
    }
}

/// A path as one word of a POSIX shell (the command ssh hands the node's
/// shell).
pub fn shell_word(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// ssh to a node without questions, giving up on a connection that does
/// not answer for 15 s; `user` from `MITCAD_CLUSTER_USER`, else ssh's own
/// (the runner's user).
pub fn ssh(address: &str) -> Command {
    let mut command = Command::new("ssh");
    command.args([
        "-o",
        "BatchMode=yes",
        "-o",
        "ConnectTimeout=5",
        "-o",
        "ServerAliveInterval=5",
        "-o",
        "ServerAliveCountMax=3",
        "-o",
        "StrictHostKeyChecking=accept-new",
    ]);
    if let Some(user) = std::env::var("MITCAD_CLUSTER_USER")
        .ok()
        .filter(|u| !u.is_empty())
    {
        command.arg("-l").arg(user);
    }
    command.arg(address).arg("--");
    command
}

/// A command running on a node, seen from the runner.
pub struct Remote {
    child: Child,
    /// Open while the command may run; closing it stops the command.
    input: Option<ChildStdin>,
    reply: PathBuf,
    closed: Option<Instant>,
    end: Option<End>,
}

impl Remote {
    /// Starts the job on the node at `address`; ssh's output goes to
    /// `reply`.
    pub fn spawn(address: &str, job: &Job, reply: &Path) -> io::Result<Remote> {
        let out = File::create(reply)?;
        let errors = out.try_clone()?;
        let program = std::env::current_exe()?;
        let remote = format!("{} --node-exec", shell_word(&program.to_string_lossy()));
        let mut child = ssh(address)
            .arg(remote)
            .stdin(Stdio::piped())
            .stdout(out)
            .stderr(errors)
            .spawn()?;
        let mut input = child.stdin.take();
        if let Some(pipe) = input.as_mut() {
            // A failed write shows as a lost node when ssh ends.
            let _ = writeln!(pipe, "{}", job.line()).and_then(|()| pipe.flush());
        }
        Ok(Remote {
            child,
            input,
            reply: reply.to_owned(),
            closed: None,
            end: None,
        })
    }

    /// The end once ssh has ended; never blocks.
    pub fn poll(&mut self) -> Option<&End> {
        if self.end.is_none() {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    // Lossily: a byte that is not UTF-8 in ssh's output
                    // must not hide the node's answer (mitcad#6023).
                    let text = crate::ctest::read_log(&self.reply);
                    self.end = Some(parse_reply(&text, status.code()));
                }
                Ok(None) => {
                    if self
                        .closed
                        .is_some_and(|at| at.elapsed() >= HARD_KILL_AFTER)
                    {
                        let _ = self.child.kill();
                    }
                }
                Err(e) => self.end = Some(End::Lost(format!("cannot wait for ssh: {e}"))),
            }
        }
        self.end.as_ref()
    }

    /// Stops the command: its input closes, the node kills it and answers;
    /// ssh is killed when no answer comes.
    pub fn kill(&mut self) {
        self.input = None;
        self.closed.get_or_insert_with(Instant::now);
    }

    /// Gives the node up: ssh is killed now (the node's side, if it still
    /// runs, sees its input end and kills the command).
    pub fn abandon(&mut self) {
        self.input = None;
        self.closed.get_or_insert_with(Instant::now);
        let _ = self.child.kill();
    }
}

/// The node's side (`--node-exec`): reads the job from the first line of
/// the standard input, runs it and prints the result line. The exit
/// status is 0 whenever an answer was printed.
pub fn node_exec() -> u8 {
    let mut line = String::new();
    if io::stdin().lock().read_line(&mut line).is_err() || line.trim().is_empty() {
        eprintln!("mitcad-testrun --node-exec: no job on the standard input");
        return 2;
    }
    // What finished tests left in the node's temporary folder, at most once
    // an hour, beside the test (mitcad#4615); a sweep cut short when this
    // process ends is done again by the next one.
    thread::spawn(|| scratch::sweep_if_due(&std::env::temp_dir()));
    let answer = match Job::parse(&line) {
        Ok(job) => {
            let mut answer = run_job(&job, watch_input());
            if job.processor {
                answer.processor = processor::here();
            }
            answer
        }
        Err(e) => Answer::error(e),
    };
    println!(
        "{RESULT}{}",
        serde_json::to_string(&answer).unwrap_or_default()
    );
    let _ = io::stdout().flush();
    0
}

/// A flag set when the standard input ends (the runner closed it, or the
/// connection dropped).
fn watch_input() -> Arc<AtomicBool> {
    let ended = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&ended);
    thread::spawn(move || {
        let mut sink = [0u8; 256];
        let mut input = io::stdin();
        while matches!(input.read(&mut sink), Ok(n) if n > 0) {}
        flag.store(true, Ordering::SeqCst);
    });
    ended
}

fn run_job(job: &Job, ended: Arc<AtomicBool>) -> Answer {
    // From here, before any wait: the runner counts from about now.
    let deadline = job
        .timeout
        .and_then(|limit| Duration::try_from_secs_f64(limit::given_up(limit)).ok())
        .and_then(|limit| Instant::now().checked_add(limit.saturating_sub(backtrace::END_MARGIN)));
    match wait_visible(
        &job.needs,
        &job.modified,
        VISIBLE_WAIT,
        VISIBLE_POLL,
        &ended,
    ) {
        Visible::All => {}
        // The runner stopped the test before it began.
        Visible::Stopped => {
            return Answer {
                stopped: true,
                ..Answer::default()
            };
        }
        // The runner's machine sees it, this node does not: the node's
        // fault (it is lost, the test runs again elsewhere), never the
        // test's.
        Visible::Missing(path) => {
            return Answer::error(format!(
                "{} is not visible on the node, or older there than the runner saw it, after {} s",
                path.display(),
                VISIBLE_WAIT.as_secs()
            ));
        }
    }
    // The test starts in its working folder (`Job::spec`); this process
    // stays where it is (mitcad#5203: moving it raced with other jobs'
    // spawns on parallel threads).
    match fs::metadata(&job.cwd) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => {
            return Answer::error(format!("cannot enter {}: not a folder", job.cwd.display()));
        }
        Err(e) => return Answer::error(format!("cannot enter {}: {e}", job.cwd.display())),
    }
    // The test's own temporary folder in the node's (mitcad#4615): removed
    // with what the test left in it when this function returns, however the
    // test ended (the guard's drop), so that nothing stays in the node's
    // tmpfs. The node's own temporary folder, not the runner's `TMPDIR`
    // forwarded in the job's variables.
    let scratch = match Scratch::make(&std::env::temp_dir(), job.seq) {
        Ok(scratch) => scratch,
        Err(e) => {
            return Answer::error(format!(
                "cannot make the test's temporary folder in {}: {e}",
                std::env::temp_dir().display()
            ));
        }
    };
    let cgroup = job.cgroup && sys::cgroups_available();
    let mut spec = job.spec(cgroup);
    // With the folder where its crashes' dumps may go (mitcad#5782), which
    // replaces one the runner's side forwarded.
    spec.env.extend(crash::scratch_vars(&scratch));
    // A ctest's `Testing/` in that folder too, not in the build tree on the
    // shared file system (mitcad#5011: each run replaced its files there,
    // and the server kept an open state of each for good).
    // The test's time limit is kept here, where its wait for a processor is
    // known (W-144).
    let limit = job.test.as_deref().zip(job.timeout);
    let mut time_limit = job.time_limit.map(TimeLimit::of_command);
    match ctest::own_test_dir(&spec.program, &spec.args, &job.cwd, scratch.path(), limit) {
        Ok(Some(args)) => {
            spec.args = args;
            time_limit = limit.map(|(_, seconds)| TimeLimit::new(seconds));
        }
        Ok(None) => {}
        Err(e) => {
            return Answer::error(format!(
                "cannot make the test's ctest folder in {}: {e}",
                scratch.path().display()
            ));
        }
    }
    let begun = SystemTime::now();
    let mut process = match sys::spawn(&spec) {
        Ok(process) => process,
        Err(e) => return Answer::error(format!("cannot start {}: {e}", job.program)),
    };
    let started = Instant::now();
    let mut stopped = false;
    let mut late = false;
    let mut kill_at = None;
    let exit = loop {
        if let Some(exit) = process.poll() {
            break exit;
        }
        if !stopped && ended.load(Ordering::SeqCst) {
            process.kill();
            stopped = true;
        }
        let wall = started.elapsed().as_secs_f64();
        let over = |limit: &mut TimeLimit| limit.over(wall, process.waited(), &spec.log);
        if !stopped && !late && time_limit.as_mut().is_some_and(over) {
            if job.time_limit.is_some() {
                process.terminate();
                kill_at = Instant::now().checked_add(COMMAND_KILL_AFTER);
            } else {
                process.kill();
            }
            late = true;
        }
        if kill_at.is_some_and(|at| Instant::now() >= at) {
            process.kill();
            kill_at = None;
        }
        thread::sleep(POLL);
    };
    let usage = process.usage();
    // A crash's backtrace beside the log, read here, where the core dump
    // is (mitcad#5742): before the answer, so that the runner names it.
    if !exit.success
        && !stopped
        && (!late || job.time_limit.is_some())
        && let Some(tag) = crash::tag_of(&spec.env)
    {
        let output = fs::read(&spec.log).unwrap_or_default();
        let output = String::from_utf8_lossy(&output);
        // A relative `core_pattern` (the nodes' `core`) writes the dump in
        // the crashed process's folder: a ctest's own one too (mitcad#5782).
        let mut dirs = vec![job.cwd.clone(), scratch.path().to_owned()];
        dirs.extend(crash::working_dirs(&output));
        // The check's own variables come with the test's, not with this
        // process's session; gdb itself runs in this session's.
        let reader = Reader::new(
            Place::Node,
            |name| {
                let mut vars = spec.env.iter().rev();
                vars.find(|(n, _)| n == name).map(|(_, v)| v.clone())
            },
            deadline,
            &ended,
        );
        crash::collect(
            tag,
            begun,
            &dirs,
            &crash::prefix_of(&spec.log),
            crash::names_a_crash(&output),
            &reader,
        );
    }
    Answer {
        success: exit.success,
        code: exit.code,
        cpu: usage.cpu,
        peak: usage.peak,
        over_memory: usage.over_memory,
        tree: usage.tree,
        stopped,
        waited: usage.waited,
        late,
        error: None,
        processor: None,
    }
}

/// Whether the files a job needs became visible (`wait_visible`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Visible {
    All,
    /// The runner closed the input while the node waited.
    Stopped,
    /// Still not visible when the wait ended: the first such file.
    Missing(PathBuf),
}

/// How much older than the runner saw it a file may look here and still
/// count as the same (`wait_visible`): file systems keep modification
/// times at different precisions (a second at the coarsest), while a
/// binary of an earlier build is minutes or hours older.
pub const MODIFIED_SLACK_MS: u64 = 2000;

/// A file's modification time in milliseconds since the epoch, None when
/// it cannot be read.
pub fn modified_ms(path: &Path) -> Option<u64> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    let since = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    u64::try_from(since.as_millis()).ok()
}

/// Whether `path` is visible here and, with `modified` (the time the
/// runner saw), not older than that (within `MODIFIED_SLACK_MS`).
fn ready(path: &Path, modified: Option<u64>) -> bool {
    match modified {
        None => path.exists(),
        Some(wanted) => {
            modified_ms(path).is_some_and(|here| here.saturating_add(MODIFIED_SLACK_MS) >= wanted)
        }
    }
}

/// Waits until each of `paths` is visible here, for at most `wait`, and,
/// where `modified` gives the time the runner saw (by index), as new as
/// that (mitcad#3021: an earlier build's binary at the same path is not
/// the one linked a moment ago): while one is not, the nearest folder of
/// it that exists is opened and read whole each `every` (an NFS client then
/// checks the folder's attributes with the server again and drops the
/// absences it had cached, mitcad#2906), and the files are looked up again.
/// Stops early when `stop` is set.
pub fn wait_visible(
    paths: &[PathBuf],
    modified: &[Option<u64>],
    wait: Duration,
    every: Duration,
    stop: &AtomicBool,
) -> Visible {
    let deadline = Instant::now() + wait;
    let when = |i: usize| modified.get(i).copied().flatten();
    let pending = || -> Vec<&PathBuf> {
        paths
            .iter()
            .enumerate()
            .filter(|&(i, p)| !ready(p, when(i)))
            .map(|(_, p)| p)
            .collect()
    };
    loop {
        let missing = pending();
        let Some(first) = missing.first() else {
            return Visible::All;
        };
        let mut read = Vec::new();
        for path in &missing {
            revalidate(path, &mut read);
            // An open of the file itself checks its attributes with the
            // server again (close-to-open), where it is there but older.
            if path.exists() {
                let _ = File::open(path);
            }
        }
        if pending().is_empty() {
            return Visible::All;
        }
        if stop.load(Ordering::SeqCst) {
            return Visible::Stopped;
        }
        if Instant::now() >= deadline {
            return Visible::Missing((*first).clone());
        }
        thread::sleep(every);
    }
}

/// Opens and reads whole the nearest folder of `path` that exists (each
/// folder once a round: `read` holds those read already).
fn revalidate(path: &Path, read: &mut Vec<PathBuf>) {
    for dir in path.ancestors().skip(1) {
        if read.iter().any(|d| d == dir) {
            return;
        }
        if let Ok(entries) = fs::read_dir(dir) {
            for _entry in entries {}
            read.push(dir.to_owned());
            return;
        }
    }
}

/// The line `--on-node` writes into `<log>.usage`: the CPU time in seconds,
/// the peak memory in bytes and how long the command waited for a processor,
/// seconds (W-540).
pub fn usage_line(usage: &Usage) -> String {
    let (cpu, waited) = (usage.cpu.max(0.0), usage.waited.max(0.0));
    format!("{cpu:.3} {} {waited:.3}\n", usage.peak)
}

/// `--on-node ADDRESS --log FILE -- COMMAND...`: runs a command on a node
/// (`tools/check-all.sh`'s UI tests), its output into FILE (on the shared
/// file system), and exits with its status; `LOST_EXIT` when the node was
/// lost before it ended (the caller runs it elsewhere). With a `limit`
/// (seconds) the node's side ends it when it has run that long without its wait
/// for a processor (`limit::over`): `LATE_EXIT` then.
pub fn on_node(address: &str, log: &Path, limit: Option<f64>, command: &[String]) -> u8 {
    let Some((program, args)) = command.split_first() else {
        eprintln!("mitcad-testrun --on-node: no command");
        return 2;
    };
    let cwd = match std::env::current_dir() {
        Ok(cwd) => cwd,
        Err(e) => {
            eprintln!("mitcad-testrun --on-node: no working folder: {e}");
            return 2;
        }
    };
    let log = cwd.join(log);
    // Tagged, so that the node's side reads a crash's core dump into the
    // backtrace beside the log (mitcad#5742, `crash`).
    let seq = u64::from(std::process::id());
    let spec = Spec {
        program: program.clone(),
        args: args.to_vec(),
        log: log.clone(),
        limit: None,
        seq,
        cgroup: false,
        env: vec![(crash::TAG.to_owned(), crash::new_tag(seq))],
        cwd: None,
    };
    let mut job = Job::of(&spec, cwd);
    job.time_limit = limit;
    let mut reply = log.clone().into_os_string();
    reply.push(".node");
    let reply = PathBuf::from(reply);
    let started = Instant::now();
    let mut remote = match Remote::spawn(address, &job, &reply) {
        Ok(remote) => remote,
        Err(e) => {
            eprintln!("mitcad-testrun --on-node: cannot start ssh: {e}");
            return LOST_EXIT;
        }
    };
    // What the command used, for the caller (mitcad#4803: the check script's
    // UI runs book their measured cores): `<log>.usage`, one line
    // `CPU-SECONDS PEAK-BYTES WAITED-SECONDS`, emptied first so that a lost node leaves no
    // older run's numbers.
    let mut usage_file = log.clone().into_os_string();
    usage_file.push(".usage");
    let usage_file = PathBuf::from(usage_file);
    let _ = fs::write(&usage_file, "");
    loop {
        if let Some(end) = remote.poll() {
            if let End::Done { usage, .. } = end {
                let _ = fs::write(&usage_file, usage_line(usage));
            }
            return match end {
                End::Done { usage, .. } if usage.late => {
                    let wall = started.elapsed().as_secs_f64();
                    let note = limit::stopped_note(limit.unwrap_or(0.0), wall, usage.waited);
                    eprintln!("mitcad-testrun --on-node {address}: {note}");
                    LATE_EXIT
                }
                End::Done { exit, .. } => match exit.code {
                    Some(code) => u8::try_from(code).unwrap_or(1),
                    // Killed by a signal, as a shell reports SIGKILL.
                    None => 137,
                },
                End::Lost(reason) | End::Cut(reason) => {
                    eprintln!("mitcad-testrun --on-node {address}: {reason}");
                    LOST_EXIT
                }
            };
        }
        thread::sleep(POLL);
    }
}

/// Whether each node runs a job (`ctest --version` with a scope, its output
/// into `dir/<name>.probe.log`) within `wait`: the program on the node,
/// the shared folder, ssh without questions. Ok with the node's processor
/// (mitcad#4938: the node's side reads it from its `/sys`, None where it
/// cannot), or the reason, a node each.
pub fn probe(
    nodes: &[(String, String)],
    program: &str,
    dir: &Path,
    wait: Duration,
) -> Vec<Result<Option<Processor>, String>> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| dir.to_owned());
    let mut remotes: Vec<Result<Remote, String>> = nodes
        .iter()
        .enumerate()
        .map(|(seq, (address, name))| {
            let spec = Spec {
                program: program.to_owned(),
                args: vec!["--version".to_owned()],
                log: dir.join(format!("{name}.probe.log")),
                limit: None,
                seq: seq as u64,
                cgroup: true,
                env: Vec::new(),
                cwd: None,
            };
            let mut job = Job::of(&spec, cwd.clone());
            job.processor = true;
            let reply = dir.join(format!("{name}.probe.reply"));
            Remote::spawn(address, &job, &reply).map_err(|e| format!("cannot start ssh: {e}"))
        })
        .collect();
    let deadline = Instant::now() + wait;
    loop {
        let waiting = remotes
            .iter_mut()
            .any(|r| r.as_mut().is_ok_and(|remote| remote.poll().is_none()));
        if !waiting || Instant::now() >= deadline {
            break;
        }
        thread::sleep(POLL);
    }
    remotes
        .into_iter()
        .map(|remote| {
            let mut remote = remote?;
            match remote.poll().cloned() {
                Some(End::Done { exit, .. }) if exit.success => {
                    Ok(reply_processor(&crate::ctest::read_log(&remote.reply)))
                }
                Some(End::Done { exit, .. }) => Err(match exit.code {
                    Some(code) => format!("{program} --version failed on the node (exit {code})"),
                    None => format!("{program} --version was killed on the node"),
                }),
                Some(End::Lost(reason) | End::Cut(reason)) => Err(reason),
                None => {
                    remote.abandon();
                    Err(format!("no answer within {} s", wait.as_secs()))
                }
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_runners_session_stays_here() {
        let vars = [
            ("PATH", "/usr/bin"),
            ("MITCAD_F3D_CORPUS", "/data/corpus"),
            ("DISPLAY", ":0"),
            ("XDG_RUNTIME_DIR", "/run/user/1"),
            ("DBUS_SESSION_BUS_ADDRESS", "unix:path=/run/user/1/bus"),
            ("SSH_AUTH_SOCK", "/tmp/agent"),
            ("HOME", "/home/someone"),
            ("CARGO_BUILD_JOBS", "8"),
            // The check's log folder on the shared file system: a UI test on
            // a node keeps its logs and its pictures of the screen at a
            // failure there (mitcad#5742).
            ("MITCAD_UI_LOG_DIR", "/work/tree/build/dev/check-logs"),
        ];
        let kept = forwarded(vars.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        let names: Vec<&str> = kept.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            names,
            [
                "PATH",
                "MITCAD_F3D_CORPUS",
                "CARGO_BUILD_JOBS",
                "MITCAD_UI_LOG_DIR"
            ]
        );
    }

    #[test]
    fn jobs_go_as_one_line() {
        let job = Job {
            cwd: PathBuf::from("/work/tree"),
            program: "ctest".to_owned(),
            args: vec![
                "--test-dir".into(),
                "build dir".into(),
                "-R".into(),
                "^a\\.b$".into(),
            ],
            env: vec![("MITCAD_CORPUS_JOBS".into(), "3".into())],
            log: PathBuf::from("/work/tree/build/testrun/logs/a.b.log"),
            limit: Some(4 << 30),
            seq: 7,
            cgroup: true,
            needs: vec![PathBuf::from("/work/tree/target/debug/deps/a-0123")],
            modified: vec![Some(1_764_660_000_123)],
            processor: false,
            timeout: None,
            test: None,
            time_limit: None,
        };
        let line = job.line();
        assert!(!line.contains('\n'), "{line}");
        assert_eq!(Job::parse(&line), Ok(job.clone()));
        assert!(Job::parse("{").is_err());
        // A runner of before mitcad#2906 sends no files to wait for.
        let older = line.replace(r#","needs":["/work/tree/target/debug/deps/a-0123"]"#, "");
        assert_ne!(older, line);
        assert_eq!(Job::parse(&older).unwrap().needs, Vec::<PathBuf>::new());
        // Nor, before mitcad#3021, their modification times.
        let older = line.replace(r#","modified":[1764660000123]"#, "");
        assert_ne!(older, line);
        assert_eq!(
            Job::parse(&older).unwrap().modified,
            Vec::<Option<u64>>::new()
        );
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mitcad-testrun-remote-{name}-{}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_node_waits_for_the_files_a_job_needs() {
        let dir = scratch("visible");
        let stop = AtomicBool::new(false);
        let short = Duration::from_millis(10);
        // Nothing to wait for, and files that are there: at once.
        assert_eq!(wait_visible(&[], &[], short, short, &stop), Visible::All);
        let table = dir.join("table.tsv");
        fs::write(&table, "x\n").unwrap();
        assert_eq!(
            wait_visible(std::slice::from_ref(&table), &[], short, short, &stop),
            Visible::All
        );
        // A binary in a folder written later (as the build links it): the
        // wait sees it once it is there.
        let binary = dir.join("deps").join("a-0123");
        let later = binary.clone();
        let writer = thread::spawn(move || {
            thread::sleep(Duration::from_millis(150));
            fs::create_dir_all(later.parent().unwrap()).unwrap();
            fs::write(&later, "").unwrap();
        });
        let needs = [table.clone(), binary.clone()];
        let seen = wait_visible(
            &needs,
            &[],
            Duration::from_secs(30),
            Duration::from_millis(20),
            &stop,
        );
        writer.join().unwrap();
        assert_eq!(seen, Visible::All);
        // A file that does not come: the first missing one, after the wait.
        let never = dir.join("deps").join("never");
        let start = Instant::now();
        let needs = [binary, never.clone()];
        assert_eq!(
            wait_visible(&needs, &[], Duration::from_millis(100), short, &stop),
            Visible::Missing(never.clone())
        );
        assert!(start.elapsed() >= Duration::from_millis(100));
        // The runner stopped the test: no further wait.
        stop.store(true, Ordering::SeqCst);
        assert_eq!(
            wait_visible(&[never], &[], Duration::from_secs(30), short, &stop),
            Visible::Stopped
        );
    }

    #[test]
    fn a_node_waits_for_the_binary_the_runner_saw_not_an_earlier_one() {
        // mitcad#3021: the runner sees the binary linked a moment ago; the
        // node still sees the one an earlier build left at the same path,
        // an hour older.
        let dir = scratch("modified");
        let stop = AtomicBool::new(false);
        let short = Duration::from_millis(10);
        let binary = dir.join("a-0123");
        fs::write(&binary, "this build's").unwrap();
        let mut job = Job {
            cwd: dir.clone(),
            program: "true".to_owned(),
            args: Vec::new(),
            env: Vec::new(),
            log: dir.join("t.log"),
            limit: None,
            seq: 1,
            cgroup: false,
            needs: Vec::new(),
            modified: Vec::new(),
            processor: false,
            timeout: None,
            test: None,
            time_limit: None,
        };
        job.need(binary.clone());
        let seen = job.modified[0].expect("the binary's time");
        assert_eq!(modified_ms(&binary), Some(seen));
        let hour_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
        let old = fs::OpenOptions::new().write(true).open(&binary).unwrap();
        old.set_modified(hour_ago).unwrap();
        drop(old);
        // There, but older than the runner saw it: not yet.
        assert_eq!(
            wait_visible(
                &job.needs,
                &job.modified,
                Duration::from_millis(100),
                short,
                &stop
            ),
            Visible::Missing(binary.clone())
        );
        // Without a time (an older runner), being there is enough.
        assert_eq!(
            wait_visible(&job.needs, &[None], short, short, &stop),
            Visible::All
        );
        // This build's binary shows up: it starts.
        let later = binary.clone();
        let writer = thread::spawn(move || {
            thread::sleep(Duration::from_millis(150));
            fs::write(&later, "this build's").unwrap();
        });
        let waited = wait_visible(
            &job.needs,
            &job.modified,
            Duration::from_secs(30),
            Duration::from_millis(20),
            &stop,
        );
        writer.join().unwrap();
        assert_eq!(waited, Visible::All);
        // No binary yet at all: waits as for any missing file.
        let absent = dir.join("b-4567");
        assert_eq!(
            wait_visible(
                std::slice::from_ref(&absent),
                &[Some(seen)],
                short,
                short,
                &stop
            ),
            Visible::Missing(absent)
        );
    }

    #[test]
    fn a_job_stopped_while_it_waits_never_starts() {
        let dir = scratch("missing");
        let job = Job {
            cwd: dir.clone(),
            program: "true".to_owned(),
            args: Vec::new(),
            env: Vec::new(),
            log: dir.join("t.log"),
            limit: None,
            seq: 1,
            cgroup: false,
            needs: vec![dir.join("gone")],
            modified: vec![None],
            processor: false,
            timeout: None,
            test: None,
            time_limit: None,
        };
        let waited = wait_visible(
            &job.needs,
            &job.modified,
            Duration::from_millis(50),
            Duration::from_millis(10),
            &AtomicBool::new(false),
        );
        assert_eq!(waited, Visible::Missing(dir.join("gone")));
        // Stopped while it waits: an answer of a stopped test, not an error,
        // and the command never started (no log).
        let stopped = run_job(&job, Arc::new(AtomicBool::new(true)));
        assert!(stopped.stopped && stopped.error.is_none(), "{stopped:?}");
        assert!(!stopped.success);
        assert!(!job.log.exists());
    }

    #[test]
    fn the_probes_answer_carries_the_nodes_processor() {
        // mitcad#4938: the probe's job asks for the node's processor, its
        // answer carries it back.
        let processor = Processor {
            threads: 20,
            performance_cores: 6,
            performance_seconds: 6,
            efficiency_cores: 8,
            efficiency_seconds: 0,
        };
        let answer = Answer {
            success: true,
            code: Some(0),
            processor: Some(processor),
            ..Answer::default()
        };
        let reply = format!("{RESULT}{}\n", serde_json::to_string(&answer).unwrap());
        assert_eq!(reply_processor(&reply), Some(processor));
        assert!(matches!(parse_reply(&reply, Some(0)), End::Done { .. }));
        // A job without the field (an older runner's) asks for none.
        let job = Job::parse(
            r#"{"cwd":"/w","program":"ctest","args":[],"env":[],"log":"/w/l","limit":null,"seq":0,"cgroup":false}"#,
        )
        .unwrap();
        assert!(!job.processor);
    }

    #[test]
    fn the_nodes_answer_is_the_tests_end() {
        let answer = Answer {
            success: false,
            code: Some(8),
            cpu: 12.5,
            peak: 1 << 30,
            over_memory: false,
            tree: true,
            stopped: false,
            waited: 0.0,
            late: false,
            error: None,
            processor: None,
        };
        let line = format!("{RESULT}{}", serde_json::to_string(&answer).unwrap());
        // An answer without a processor names none (mitcad#4938).
        assert!(!line.contains("processor"), "{line}");
        assert_eq!(reply_processor(&line), None);
        let reply =
            format!("Warning: Permanently added '192.0.2.5' to the list of known hosts.\n{line}\n");
        let end = parse_reply(&reply, Some(0));
        let End::Done { exit, usage } = end else {
            panic!("{end:?}");
        };
        assert_eq!(exit.code, Some(8));
        assert!(!exit.success);
        assert_eq!(usage.cpu, 12.5);
        assert_eq!(usage.peak, 1 << 30);
        assert!(usage.tree);
        // What --on-node leaves for its caller (mitcad#4803).
        assert_eq!(usage_line(&usage), "12.500 1073741824 0.000\n");
    }

    #[test]
    fn no_answer_is_a_lost_node() {
        let end = parse_reply(
            "ssh: connect to host 192.0.2.5 port 22: No route to host\n",
            Some(255),
        );
        let End::Lost(reason) = end else {
            panic!("{end:?}");
        };
        assert!(reason.contains("ssh exit 255"), "{reason}");
        assert!(reason.contains("No route to host"), "{reason}");
        assert!(matches!(parse_reply("", None), End::Lost(_)));
        // The node could not start the command: lost too, never a failure
        // of the test.
        let error = Answer::error("cannot start ctest: not found".into());
        let line = format!("{RESULT}{}\n", serde_json::to_string(&error).unwrap());
        let End::Lost(reason) = parse_reply(&line, Some(0)) else {
            panic!("an error is a lost node");
        };
        assert!(reason.contains("cannot start ctest"), "{reason}");
    }

    #[test]
    fn a_silent_exit_255_is_a_cut_not_a_lost_node() {
        // mitcad#3451: ssh given SIGTERM on this machine exits 255 and says
        // nothing; that is a cut, which the runner does not take for an
        // unreachable node while the node's agent answers.
        for reply in ["", "\n", "  \n\n"] {
            let end = parse_reply(reply, Some(255));
            let End::Cut(reason) = end else {
                panic!("{reply:?}: {end:?}");
            };
            assert!(reason.contains("ssh exit 255"), "{reason}");
        }
        // The node said why: lost.
        assert!(matches!(
            parse_reply("Connection closed by 192.0.2.5 port 22\n", Some(255)),
            End::Lost(_)
        ));
        // Another exit or a killed ssh with nothing said: lost as before.
        assert!(matches!(parse_reply("", Some(1)), End::Lost(_)));
        assert!(matches!(parse_reply("", None), End::Lost(_)));
    }

    #[test]
    fn shell_words_keep_their_quotes() {
        assert_eq!(shell_word("/a b/c"), "'/a b/c'");
        assert_eq!(shell_word("it's"), r"'it'\''s'");
    }

    /// A job running `sh -c script` in `dir`, its log there.
    #[cfg(unix)]
    fn shell_job(dir: &Path, script: &str, seq: u64) -> Job {
        Job {
            cwd: dir.to_owned(),
            program: "sh".to_owned(),
            args: vec!["-c".to_owned(), script.to_owned()],
            // The runner's own temporary folder, forwarded: the node's
            // side gives the test a folder of its own instead.
            env: vec![("TMPDIR".to_owned(), "/runner/tmp".to_owned())],
            log: dir.join(format!("job-{seq}.log")),
            limit: None,
            seq,
            cgroup: false,
            needs: Vec::new(),
            modified: Vec::new(),
            processor: false,
            timeout: None,
            test: None,
            time_limit: None,
        }
    }

    /// mitcad#4615: each test on a node gets a temporary folder of its own,
    /// which goes with what the test left in it however the test ends:
    /// passed, failed, crashed or stopped for its timeout.
    #[cfg(unix)]
    #[test]
    fn a_tests_temporary_folder_goes_however_it_ends() {
        let dir = scratch("tmpdir");
        let base = fs::canonicalize(std::env::temp_dir()).unwrap();
        // Writes its temporary folder's path, leaves a folder of Qt's and a
        // file in it, then ends as `end` says.
        let script = |seq: u64, end: &str| {
            format!(
                "echo \"$TMPDIR\" > tmpdir-{seq}.txt && mkdir \"$TMPDIR/Mitcad-xyz\" && \
                 echo x > \"$TMPDIR/Mitcad-xyz/file\" && echo x > \"$TMPDIR/left\" && {end}"
            )
        };
        let cases = [
            (1, "exit 0", Some(0)),
            (2, "exit 3", Some(3)),
            (3, "kill -SEGV $$", None),
        ];
        for (seq, end, code) in cases {
            let job = shell_job(&dir, &script(seq, end), seq);
            let answer = run_job(&job, Arc::new(AtomicBool::new(false)));
            assert_eq!(answer.error, None, "{end}");
            assert_eq!(answer.code, code, "{end}");
            assert_eq!(answer.success, code == Some(0), "{end}");
            let written = fs::read_to_string(dir.join(format!("tmpdir-{seq}.txt"))).unwrap();
            let used = PathBuf::from(written.trim());
            assert!(used.starts_with(&base) || used.starts_with(std::env::temp_dir()));
            let name = used.file_name().unwrap().to_string_lossy().into_owned();
            assert!(name.starts_with(scratch::PREFIX), "{name}");
            assert!(!used.exists(), "{end}: {} left", used.display());
        }

        // Stopped while it runs (the runner closed the input: a timeout).
        let job = shell_job(&dir, &script(4, "sleep 30"), 4);
        let ended = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&ended);
        let marker = dir.join("tmpdir-4.txt");
        let watcher = thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(20);
            while !marker.exists() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(50));
            }
            // The folder's contents are written right after the marker.
            thread::sleep(Duration::from_millis(300));
            flag.store(true, Ordering::SeqCst);
        });
        let started = Instant::now();
        let answer = run_job(&job, ended);
        watcher.join().unwrap();
        assert!(answer.stopped, "{answer:?}");
        // Not times MITCAD_TEST_TIME_SCALE (mitcad#2683): below the job's 30 s sleep.
        assert!(started.elapsed() < Duration::from_secs(25));
        let written = fs::read_to_string(dir.join("tmpdir-4.txt")).unwrap();
        let used = PathBuf::from(written.trim());
        assert!(
            used.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(scratch::PREFIX)
        );
        assert!(!used.exists(), "stopped: {} left", used.display());
        let _ = scratch::remove_tree(&dir);
    }

    /// mitcad#5203: a node's job starts in its own working folder without
    /// moving this process, so jobs on parallel threads each start in
    /// theirs (a process-wide move let one job's script write its files into
    /// another job's folder); a relative log is taken from the job's folder.
    #[cfg(unix)]
    #[test]
    fn parallel_jobs_each_start_in_their_own_folder() {
        let here = std::env::current_dir().unwrap();
        let workers: Vec<_> = (0..8u64)
            .map(|n| {
                thread::spawn(move || {
                    let dir = scratch(&format!("own-cwd-{n}"));
                    let real = fs::canonicalize(&dir).unwrap();
                    for round in 0..5u64 {
                        let seq = 520_300 + n * 100 + round;
                        let script = format!("pwd -P > cwd-{seq}.txt");
                        let mut job = shell_job(&dir, &script, seq);
                        job.log = PathBuf::from(format!("job-{seq}.log"));
                        let answer = run_job(&job, Arc::new(AtomicBool::new(false)));
                        assert_eq!(answer.error, None, "{seq}");
                        assert_eq!(answer.code, Some(0), "{seq}");
                        let written =
                            fs::read_to_string(dir.join(format!("cwd-{seq}.txt"))).unwrap();
                        assert_eq!(PathBuf::from(written.trim()), real, "{seq}");
                        assert!(dir.join(format!("job-{seq}.log")).is_file(), "{seq}");
                    }
                    let _ = scratch::remove_tree(&dir);
                })
            })
            .collect();
        for worker in workers {
            worker.join().unwrap();
        }
        // The test process itself never moved.
        assert_eq!(std::env::current_dir().unwrap(), here);
    }

    /// mitcad#5011: a ctest on a node runs with a test folder in the test's
    /// own temporary folder (its `Testing/` there, gone with it), which
    /// reads the build tree's tests; the build tree gets no `Testing/`.
    #[cfg(unix)]
    #[test]
    fn a_nodes_ctest_runs_in_a_test_folder_of_its_own() {
        let dir = scratch("own-test-dir");
        let build = dir.join("build");
        fs::create_dir_all(&build).unwrap();
        fs::write(build.join("DartConfiguration.tcl"), "BuildDirectory: x\n").unwrap();
        // A stand-in for ctest: writes the test folder it was given and
        // what that folder holds, and makes `Testing/Temporary` there as
        // ctest does. Written by a process of its own (mitcad#5265: a child
        // that another test's thread started while `fs::write` held the file
        // open kept it open for writing, and the start failed with `Text
        // file busy`).
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let program = bin.join("ctest");
        let given_file = dir.join("given.txt");
        let given_word = shell_word(&given_file.to_string_lossy());
        crate::test_program::write_program(
            &program,
            &format!(
                "#!/bin/sh\n\
                 echo \"$2\" > {given_word}\n\
                 cat \"$2/CTestTestfile.cmake\" \"$2/DartConfiguration.tcl\" >> {given_word}\n\
                 mkdir -p \"$2/Testing/Temporary\" && echo x > \"$2/Testing/Temporary/CTestCostData.txt\"\n"
            ),
        );
        let job = Job {
            program: program.to_string_lossy().into_owned(),
            args: ctest::run_args("build", None, "x.y"),
            ..shell_job(&dir, "", 1)
        };
        let answer = run_job(&job, Arc::new(AtomicBool::new(false)));
        assert_eq!(answer.error, None);
        assert!(answer.success, "{answer:?}");
        let given = fs::read_to_string(&given_file).unwrap();
        let used = PathBuf::from(given.lines().next().unwrap());
        assert_eq!(
            used.file_name().unwrap().to_string_lossy(),
            ctest::OWN_TEST_DIR
        );
        let folder = used.parent().unwrap();
        assert!(
            folder
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(scratch::PREFIX),
            "{given}"
        );
        assert!(
            given.contains(&format!("subdirs([=[{}]=])", build.display())),
            "{given}"
        );
        assert!(
            given.contains(&format!("BuildDirectory: {}", used.display())),
            "{given}"
        );
        // Gone with the test's temporary folder; nothing in the build tree.
        assert!(!folder.exists(), "{} left", folder.display());
        assert!(!build.join("Testing").exists());
        let _ = scratch::remove_tree(&dir);
    }
}
