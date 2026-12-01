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

use std::fs::{self, File};
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::sys::{self, Exit, Spec, Usage};

/// The start of the node's result line.
pub const RESULT: &str = "mitcad-testrun-node-result ";
/// `--on-node`'s exit status when the node was lost before the command
/// ended (EX_TEMPFAIL): the caller runs the command elsewhere.
pub const LOST_EXIT: u8 = 75;
/// After the runner closed a test's input, how long ssh gets to bring the
/// node's answer before it is killed.
const HARD_KILL_AFTER: Duration = Duration::from_secs(15);
/// How often the node's side polls its test.
const POLL: Duration = Duration::from_millis(100);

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
        }
    }

    pub fn line(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn parse(line: &str) -> Result<Job, String> {
        serde_json::from_str(line.trim()).map_err(|e| format!("not a job: {e}"))
    }

    fn spec(&self, cgroup: bool) -> Spec {
        Spec {
            program: self.program.clone(),
            args: self.args.clone(),
            log: self.log.clone(),
            limit: self.limit,
            seq: self.seq,
            cgroup,
            env: self.env.clone(),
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
    #[serde(default)]
    pub error: Option<String>,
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
}

/// The reply ssh brought back (the node's standard output and error and
/// ssh's own messages) and ssh's exit status, as an end: the last result
/// line, else lost with the reply's last line as the reason.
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
                    let text = fs::read_to_string(&self.reply).unwrap_or_default();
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
    let answer = match Job::parse(&line) {
        Ok(job) => run_job(&job, watch_input()),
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
    if let Err(e) = std::env::set_current_dir(&job.cwd) {
        return Answer::error(format!("cannot enter {}: {e}", job.cwd.display()));
    }
    let cgroup = job.cgroup && sys::cgroups_available();
    let mut process = match sys::spawn(&job.spec(cgroup)) {
        Ok(process) => process,
        Err(e) => return Answer::error(format!("cannot start {}: {e}", job.program)),
    };
    let mut stopped = false;
    let exit = loop {
        if let Some(exit) = process.poll() {
            break exit;
        }
        if !stopped && ended.load(Ordering::SeqCst) {
            process.kill();
            stopped = true;
        }
        thread::sleep(POLL);
    };
    let usage = process.usage();
    Answer {
        success: exit.success,
        code: exit.code,
        cpu: usage.cpu,
        peak: usage.peak,
        over_memory: usage.over_memory,
        tree: usage.tree,
        stopped,
        error: None,
    }
}

/// `--on-node ADDRESS --log FILE -- COMMAND...`: runs a command on a node
/// (`tools/check-all.sh`'s UI tests), its output into FILE (on the shared
/// file system), and exits with its status; `LOST_EXIT` when the node was
/// lost before it ended (the caller runs it elsewhere).
pub fn on_node(address: &str, log: &Path, command: &[String]) -> u8 {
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
    let spec = Spec {
        program: program.clone(),
        args: args.to_vec(),
        log: log.clone(),
        limit: None,
        seq: u64::from(std::process::id()),
        cgroup: false,
        env: Vec::new(),
    };
    let job = Job::of(&spec, cwd);
    let mut reply = log.clone().into_os_string();
    reply.push(".node");
    let reply = PathBuf::from(reply);
    let mut remote = match Remote::spawn(address, &job, &reply) {
        Ok(remote) => remote,
        Err(e) => {
            eprintln!("mitcad-testrun --on-node: cannot start ssh: {e}");
            return LOST_EXIT;
        }
    };
    loop {
        if let Some(end) = remote.poll() {
            return match end {
                End::Done { exit, .. } => match exit.code {
                    Some(code) => u8::try_from(code).unwrap_or(1),
                    // Killed by a signal, as a shell reports SIGKILL.
                    None => 137,
                },
                End::Lost(reason) => {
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
/// the shared folder, ssh without questions. Ok or the reason, a node each.
pub fn probe(
    nodes: &[(String, String)],
    program: &str,
    dir: &Path,
    wait: Duration,
) -> Vec<Result<(), String>> {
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
            };
            let job = Job::of(&spec, cwd.clone());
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
                Some(End::Done { exit, .. }) if exit.success => Ok(()),
                Some(End::Done { exit, .. }) => Err(match exit.code {
                    Some(code) => format!("{program} --version failed on the node (exit {code})"),
                    None => format!("{program} --version was killed on the node"),
                }),
                Some(End::Lost(reason)) => Err(reason),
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
        ];
        let kept = forwarded(vars.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        let names: Vec<&str> = kept.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(names, ["PATH", "MITCAD_F3D_CORPUS", "CARGO_BUILD_JOBS"]);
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
        };
        let line = job.line();
        assert!(!line.contains('\n'), "{line}");
        assert_eq!(Job::parse(&line), Ok(job));
        assert!(Job::parse("{").is_err());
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
            error: None,
        };
        let line = format!("{RESULT}{}", serde_json::to_string(&answer).unwrap());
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
    fn shell_words_keep_their_quotes() {
        assert_eq!(shell_word("/a b/c"), "'/a b/c'");
        assert_eq!(shell_word("it's"), r"'it'\''s'");
    }
}
