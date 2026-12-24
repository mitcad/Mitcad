// SPDX-License-Identifier: MIT
//! The system's git program, which does Mitcad's network work (fetch,
//! push, clone, `ls-remote`) and updates the work tree after one; objects,
//! trees and commits stay with gix. Component libraries over `https://`
//! need no git program (`https.rs`, mitcad#1224); they use this one only
//! for folders, SSH addresses, and when the preference Use the installed
//! git program is on.
//!
//! The program is the one the application chose in Preferences
//! ([`choose_git`], held under a lock, never written to the process
//! environment: mitcad#6034), else `MITCAD_GIT` when set, else the first
//! `git` on `PATH` (absolute folders only, so
//! a project's own folder never provides one), and on Windows also Git for
//! Windows where it installs itself, or macOS package-manager folders.
//! Apple's git launcher is used only with installed developer tools, so it
//! cannot start the system's installer dialog. It runs without prompts: stdin is
//! closed, `GIT_TERMINAL_PROMPT=0`, on Windows without a console window,
//! and elsewhere in a session of its own, without the terminal Mitcad may
//! have been started from (ssh asks for a key's passphrase or a host key on
//! the terminal, not on stdin), so missing credentials fail at once instead
//! of waiting for an answer nobody sees. Its messages are English (`LC_ALL=C`) so that
//! failures can be classified (`errors.rs`). Only ssh, https, http and
//! local repositories are allowed (`GIT_ALLOW_PROTOCOL`). git converts no
//! line endings of its own accord (`core.autocrlf=false`, `core.eol=lf`,
//! whatever its configuration says: Git for Windows sets `autocrlf`), so
//! the files a clone, a fast-forward or a sync writes are the bytes Mitcad
//! recorded (gix runs no filters); the project's `.gitattributes` still
//! apply. A run can be cancelled and stops when git shows no sign of life
//! for a while; git's progress lines (`Receiving objects:  45% (9/20)`)
//! become the progress of a [`Control`].

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant};

use serde::Serialize;

use super::errors::{ErrorClass, RemoteError, redact};
use super::trust;

/// The oldest git that Mitcad's remote work is tested with; an older one is
/// reported as not supported.
pub const MIN_VERSION: (u32, u32) = (2, 34);
/// How long git may show no sign of life (no output, no progress) before
/// it is stopped: long enough for a sign-in window of a credential helper.
const IDLE_TIMEOUT: Duration = Duration::from_secs(300);
/// How often a run looks at the process and at the cancel request.
const POLL: Duration = Duration::from_millis(20);
/// How long the output of a finished or stopped git is still read: a child
/// it started (ssh) may hold the pipes a little longer.
const DRAIN: Duration = Duration::from_secs(2);
/// How long a stopped git and its children have to end on SIGTERM, removing
/// their lock files, before SIGKILL (`stop`).
#[cfg(unix)]
const TERM_GRACE: Duration = Duration::from_secs(2);
/// The configuration every run has, before git's command: files are
/// checked out as recorded, without line endings converted unless the
/// project's `.gitattributes` asks for it (Mitcad records the bytes it
/// saves; a checkout in CRLF would differ from the version).
const CONFIGURATION: [&str; 4] = ["-c", "core.autocrlf=false", "-c", "core.eol=lf"];
/// Variables that point git at another repository than the project's (set
/// when Mitcad runs from a git hook, for example).
const REPOSITORY_VARIABLES: [&str; 8] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
];

/// The progress of a remote operation and its cancel request, shared by
/// the thread that runs it and the one that shows it.
#[derive(Debug, Default)]
pub struct Control {
    cancelled: AtomicBool,
    progress: Mutex<Progress>,
}

/// What a remote operation is doing: git's phase (`Receiving objects`)
/// and its percentage when git gives one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Progress {
    pub text: String,
    pub percent: Option<u8>,
}

impl Control {
    pub fn new() -> Self {
        Self::default()
    }

    /// Asks the operation to stop: git is ended, and the operation fails
    /// as cancelled. A control stays cancelled.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub fn progress(&self) -> Progress {
        self.progress.lock().expect("not poisoned").clone()
    }

    /// Sets what the operation is doing (also for MitCad Cloud's
    /// transfers, `mitcad_cloud`).
    pub fn report(&self, text: &str, percent: Option<u8>) {
        *self.progress.lock().expect("not poisoned") = Progress {
            text: text.to_owned(),
            percent,
        };
    }
}

/// git's version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GitVersion {
    /// As git gives it, without `git version` (`2.45.1.windows.1`).
    pub text: String,
    pub major: u32,
    pub minor: u32,
}

impl GitVersion {
    /// Reads `git --version` (`git version 2.43.0`).
    pub fn parse(output: &str) -> Option<Self> {
        let text = output.trim().strip_prefix("git version ")?.trim();
        let mut numbers = text.split('.').map(|part| {
            let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<u32>().ok()
        });
        let major = numbers.next()??;
        let minor = numbers.next()??;
        Some(Self {
            text: text.to_owned(),
            major,
            minor,
        })
    }

    /// Whether it is [`MIN_VERSION`] or newer.
    pub fn supported(&self) -> bool {
        (self.major, self.minor) >= MIN_VERSION
    }
}

/// What a git run printed and how it ended.
#[derive(Debug, Clone)]
pub(crate) struct GitOutput {
    pub success: bool,
    pub code: Option<i32>,
    pub stdout: String,
    /// The lines of the error output; progress updates (lines ended by a
    /// carriage return) are left out.
    pub stderr: String,
}

/// The git program and how it is run.
#[derive(Debug, Clone)]
pub struct GitCli {
    program: PathBuf,
    /// More environment for git (tests: a fake SSH command).
    env: Vec<(OsString, OsString)>,
    idle_timeout: Duration,
    /// The environment taken beforehand ([`GitEnvironment`]); None: the
    /// process's own, read at each run.
    taken: Option<GitEnvironment>,
}

/// The process's environment and temporary folder, taken on the thread
/// that sets the environment (Preferences' check, mitcad#5518): a run with
/// it reads nothing of the process's environment, so that another thread
/// may set a variable meanwhile (`setenv` while another thread reads the
/// environment is undefined behaviour in C).
#[derive(Debug, Clone, Default)]
pub struct GitEnvironment {
    pub variables: Vec<(OsString, OsString)>,
    /// Where `git --version` and `git lfs version` run.
    pub temp: PathBuf,
}

impl GitEnvironment {
    fn get(&self, name: &str) -> Option<OsString> {
        self.variables
            .iter()
            .find(|(key, _)| {
                if cfg!(windows) {
                    key.eq_ignore_ascii_case(name)
                } else {
                    key == name
                }
            })
            .map(|(_, value)| value.clone())
    }
}

/// The git program chosen in the application (Preferences › Git), held
/// under a lock instead of in the process environment (mitcad#6034): the
/// UI thread changes it while remote work on other threads looks git up,
/// and `setenv` while another thread reads the environment is undefined
/// behaviour in C. A lookup takes the path once; a [`GitCli`] found keeps
/// it, so a run goes on with the program it was started with.
#[derive(Debug, Default)]
pub struct GitChoice(RwLock<Option<PathBuf>>);

impl GitChoice {
    pub const fn new() -> Self {
        Self(RwLock::new(None))
    }

    /// Chooses `program`; None or an empty path: none, git is looked up as
    /// without the application (`MITCAD_GIT`, else `PATH`).
    pub fn set(&self, program: Option<PathBuf>) {
        let program = program.filter(|program| !program.as_os_str().is_empty());
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = program;
    }

    /// The program chosen, or None.
    pub fn get(&self) -> Option<PathBuf> {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// The application's choice, which [`GitCli::find`] reads.
static CHOSEN: GitChoice = GitChoice::new();

/// Sets the git program remote work uses from now on (the application's
/// preference; None: the one `MITCAD_GIT` or `PATH` gives). Runs already
/// going keep theirs. Writes nothing to the process environment.
pub fn choose_git(program: Option<PathBuf>) {
    CHOSEN.set(program);
}

impl GitCli {
    /// The git program: the application's choice ([`choose_git`]), else
    /// `MITCAD_GIT`, else `PATH`, else (Windows) where Git for Windows
    /// installs itself.
    pub fn find() -> Result<Self, RemoteError> {
        Self::find_with(&CHOSEN)
    }

    /// As [`GitCli::find`] with `choice` as the application's choice.
    pub fn find_with(choice: &GitChoice) -> Result<Self, RemoteError> {
        let setting = choice
            .get()
            .map(PathBuf::into_os_string)
            .or_else(|| std::env::var_os("MITCAD_GIT"));
        locate(setting, std::env::var_os("PATH"), None).map(Self::at)
    }

    /// As [`GitCli::find`] in `taken` instead of the process's environment,
    /// which git then runs with too.
    pub fn find_in(taken: &GitEnvironment) -> Result<Self, RemoteError> {
        let setting = CHOSEN
            .get()
            .map(PathBuf::into_os_string)
            .or_else(|| taken.get("MITCAD_GIT"));
        locate(setting, taken.get("PATH"), Some(taken))
            .map(|program| Self::at(program).with_environment(taken.clone()))
    }

    /// The git program at `program`.
    pub fn at(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            env: Vec::new(),
            idle_timeout: IDLE_TIMEOUT,
            taken: None,
        }
    }

    /// git runs with `taken` alone (and the variables of `with_env`), in
    /// its temporary folder; nothing of the process's environment is read.
    pub fn with_environment(mut self, taken: GitEnvironment) -> Self {
        self.taken = Some(taken);
        self
    }

    /// The temporary folder: the taken one, else the process's.
    fn temp_dir(&self) -> PathBuf {
        self.taken
            .as_ref()
            .map_or_else(std::env::temp_dir, |taken| taken.temp.clone())
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    /// git runs with this variable set too.
    pub fn with_env(mut self, key: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    /// git is stopped after showing no sign of life for this long (default
    /// 5 minutes).
    pub fn with_idle_timeout(mut self, timeout: Duration) -> Self {
        self.idle_timeout = timeout;
        self
    }

    /// `git --version`.
    pub fn version(&self) -> Result<GitVersion, RemoteError> {
        let output = self.run(Some(&self.temp_dir()), &["--version"], None)?;
        GitVersion::parse(&output.stdout).ok_or_else(|| {
            RemoteError::new(
                ErrorClass::GitMissing,
                format!(
                    "{} is not a git program: it answered “{}” to --version",
                    self.program.display(),
                    output.stdout.trim()
                ),
            )
        })
    }

    /// The version of git-lfs (`3.4.1`), or None without it; an error when
    /// it did not answer within the idle timeout (mitcad#5518), so that a
    /// slow git-lfs is not taken for a missing one.
    pub fn lfs_version(&self) -> Result<Option<String>, RemoteError> {
        // In the temporary folder, not where MitCad was started: no
        // repository's configuration there (an alias named lfs).
        let output = match self.run(Some(&self.temp_dir()), &["lfs", "version"], None) {
            Ok(output) => output,
            Err(error) if error.class == ErrorClass::TimedOut => return Err(error),
            Err(_) => return Ok(None),
        };
        let version = output
            .stdout
            .trim()
            .strip_prefix("git-lfs/")
            .and_then(|version| version.split_whitespace().next());
        Ok(version
            .filter(|_| output.success)
            .map(|version| version.to_owned()))
    }

    /// Runs git with `args` in `dir` (None: the current folder). A failed
    /// command is an output that is not a success; an error is git that
    /// could not be started, was cancelled or timed out.
    pub(crate) fn run(
        &self,
        dir: Option<&Path>,
        args: &[&str],
        control: Option<&Control>,
    ) -> Result<GitOutput, RemoteError> {
        if control.is_some_and(Control::is_cancelled) {
            return Err(cancelled());
        }
        // The repository's own configuration is untrusted (mitcad#920), and
        // so is a remote in a folder, whose git runs here (mitcad#940).
        let checked = trust::check_run(dir, args)?;
        let args = checked.arguments(args);
        let args = args.as_slice();
        let mut command = Command::new(&self.program);
        if let Some(taken) = &self.taken {
            // A cleared environment is not read from the process's.
            command
                .env_clear()
                .envs(taken.variables.iter().map(|(k, v)| (k, v)));
        }
        command
            .args(CONFIGURATION)
            .args(trust::NEUTRAL)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("LC_ALL", "C")
            .env("LANGUAGE", "")
            .env("GIT_ALLOW_PROTOCOL", "ssh:https:http:file");
        for variable in REPOSITORY_VARIABLES {
            command.env_remove(variable);
        }
        command.envs(self.env.iter().map(|(k, v)| (k, v)));
        if let Some(dir) = dir {
            command.current_dir(dir);
        }
        #[cfg(windows)]
        {
            // No console window flashes up for git (or the ssh it starts)
            // from the application.
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        #[cfg(unix)]
        {
            // A session of its own: no controlling terminal, so the ssh git
            // starts cannot ask on the terminal Mitcad was started from
            // (where nobody looks) and fails instead, or asks with the
            // desktop's askpass program; and its process group is git's,
            // which a cancel ends as a whole (stop).
            use std::os::unix::process::CommandExt;
            // SAFETY: the closure runs in the child between fork and exec
            // and only calls setsid(), which is async-signal-safe.
            unsafe {
                command.pre_exec(|| {
                    libc::setsid();
                    Ok(())
                });
            }
        }
        let mut child = command.spawn().map_err(|e| {
            RemoteError::new(
                ErrorClass::GitMissing,
                format!("cannot run git ({}): {e}", self.program.display()),
            )
        })?;
        let (sender, events) = mpsc::channel();
        read_in_background(child.stdout.take().expect("piped"), Stream::Out, &sender);
        read_in_background(child.stderr.take().expect("piped"), Stream::Err, &sender);
        drop(sender);

        let mut stdout = Vec::new();
        let mut stderr = ErrorOutput::default();
        let mut open = 2;
        let mut last_sign = Instant::now();
        let mut exited: Option<(std::process::ExitStatus, Instant)> = None;
        loop {
            match events.recv_timeout(POLL) {
                Ok(Event::Data(Stream::Out, bytes)) => {
                    stdout.extend_from_slice(&bytes);
                    last_sign = Instant::now();
                }
                Ok(Event::Data(Stream::Err, bytes)) => {
                    stderr.feed(&bytes, control);
                    last_sign = Instant::now();
                }
                Ok(Event::Closed) => open -= 1,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => open = 0,
            }
            if exited.is_none() {
                let status = child.try_wait().map_err(|e| {
                    RemoteError::new(ErrorClass::Other, format!("cannot wait for git: {e}"))
                })?;
                exited = status.map(|status| (status, Instant::now()));
            }
            match exited {
                Some((_, at)) if open == 0 || at.elapsed() > DRAIN => break,
                Some(_) => {}
                None if control.is_some_and(Control::is_cancelled) => {
                    stop(&mut child);
                    return Err(cancelled());
                }
                None if last_sign.elapsed() > self.idle_timeout => {
                    stop(&mut child);
                    let mut error = RemoteError::new(
                        ErrorClass::TimedOut,
                        format!(
                            "git {} showed no progress for {} s and was stopped",
                            args.first().copied().unwrap_or_default(),
                            self.idle_timeout.as_secs()
                        ),
                    );
                    error.detail = redact(stderr.text.trim());
                    return Err(error);
                }
                None => {}
            }
        }
        let (status, _) = exited.expect("exited");
        stderr.finish();
        Ok(GitOutput {
            success: status.success(),
            code: status.code(),
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: stderr.text,
        })
    }
}

fn cancelled() -> RemoteError {
    RemoteError::new(ErrorClass::Cancelled, "cancelled")
}

/// Ends git. On Windows the `git.exe` of Git for Windows' `cmd` folder
/// starts the real git as a child, so the whole tree is ended; elsewhere
/// git leads a process group of its own (a session, `run`), which is ended
/// with the children git started (ssh, a remote helper, the
/// `git-receive-pack` of a remote in a folder): SIGTERM first, on which git
/// removes the lock files it holds (a ref's `<ref>.lock`, `index.lock`),
/// and SIGKILL only for what is left after [`TERM_GRACE`]. SIGKILL alone
/// left the lock file of a ref that a folder remote's `git-receive-pack`
/// was writing when an edit lock's refresh was cancelled, and every later
/// push of that ref failed ("reference already exists") until someone
/// removed the file by hand (mitcad#2189).
fn stop(child: &mut std::process::Child) {
    #[cfg(unix)]
    if let Ok(group) = libc::pid_t::try_from(child.id()) {
        // SAFETY: kill() with the negative id of the group git leads.
        unsafe {
            libc::kill(-group, libc::SIGTERM);
        }
        let deadline = Instant::now() + TERM_GRACE;
        let mut leader_ended = false;
        let mut group_ended = false;
        while Instant::now() < deadline {
            leader_ended = leader_ended || matches!(child.try_wait(), Ok(Some(_)));
            // The group is empty once its leader is reaped and no other
            // process of it is left (kill() with signal 0 only checks; the
            // id names no group while the leader is unreaped or a member
            // lives, so it cannot be another's here).
            // SAFETY: as above, with no signal sent.
            if leader_ended && unsafe { libc::kill(-group, 0) } != 0 {
                group_ended = true;
                break;
            }
            std::thread::sleep(POLL);
        }
        if !group_ended {
            // SAFETY: as above: what did not end on SIGTERM.
            unsafe {
                libc::kill(-group, libc::SIGKILL);
            }
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let system = std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from);
        let _ = Command::new(system.join("System32").join("taskkill.exe"))
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[derive(Debug, Clone, Copy)]
enum Stream {
    Out,
    Err,
}

enum Event {
    Data(Stream, Vec<u8>),
    Closed,
}

/// Reads a pipe on a thread of its own until it closes. The thread is not
/// joined: a child of git that outlives it may keep the pipe open a while.
fn read_in_background(
    mut pipe: impl Read + Send + 'static,
    stream: Stream,
    sender: &mpsc::Sender<Event>,
) {
    let sender = sender.clone();
    std::thread::spawn(move || {
        let mut buffer = [0_u8; 8192];
        loop {
            match pipe.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if sender
                        .send(Event::Data(stream, buffer[..n].to_vec()))
                        .is_err()
                    {
                        return;
                    }
                }
            }
        }
        let _ = sender.send(Event::Closed);
    });
}

/// git's error output: its lines, and its progress updates reported to a
/// control.
#[derive(Default)]
struct ErrorOutput {
    text: String,
    pending: Vec<u8>,
}

impl ErrorOutput {
    fn feed(&mut self, bytes: &[u8], control: Option<&Control>) {
        for &byte in bytes {
            if byte == b'\n' || byte == b'\r' {
                let line = String::from_utf8_lossy(&self.pending).into_owned();
                self.pending.clear();
                if let Some(control) = control
                    && let Some((text, percent)) = progress_of(&line)
                {
                    control.report(&text, percent);
                }
                if byte == b'\n' {
                    self.text.push_str(&line);
                    self.text.push('\n');
                }
            } else {
                self.pending.push(byte);
            }
        }
    }

    fn finish(&mut self) {
        if !self.pending.is_empty() {
            self.text.push_str(&String::from_utf8_lossy(&self.pending));
            self.pending.clear();
        }
    }
}

/// The phase and percentage of a progress line of git
/// (`remote: Counting objects: 100% (5/5), done.`, `Receiving objects:  45%
/// (9/20)`), None for another line.
pub(crate) fn progress_of(line: &str) -> Option<(String, Option<u8>)> {
    let line = line.trim();
    let line = line.strip_prefix("remote:").map_or(line, str::trim);
    let (phase, rest) = line.split_once(':')?;
    let phase = phase.trim();
    if phase.is_empty()
        || !phase
            .chars()
            .all(|c| c.is_ascii_alphabetic() || c == ' ' || c == '-')
    {
        return None;
    }
    let percent = rest.split_once('%').and_then(|(number, _)| {
        number
            .trim()
            .parse::<u8>()
            .ok()
            .filter(|percent| *percent <= 100)
    });
    let counted = percent.is_some() || rest.trim_start().starts_with(|c: char| c.is_ascii_digit());
    counted.then(|| (phase.to_owned(), percent))
}

/// Finds the git program: `setting` (`MITCAD_GIT`) when given, else the
/// first `git` in the absolute folders of `path`, else (Windows) Git for
/// Windows/macOS in their usual installation folders.
pub(crate) fn locate(
    setting: Option<OsString>,
    path: Option<OsString>,
    taken: Option<&GitEnvironment>,
) -> Result<PathBuf, RemoteError> {
    let variable_of = |name: &str| match taken {
        Some(taken) => taken.get(name),
        None => std::env::var_os(name),
    };
    let mut extra = Vec::new();
    if cfg!(windows) {
        for (variable, folder) in [
            ("ProgramFiles", "Git\\cmd"),
            ("ProgramW6432", "Git\\cmd"),
            ("LOCALAPPDATA", "Programs\\Git\\cmd"),
        ] {
            if let Some(base) = variable_of(variable) {
                extra.push(PathBuf::from(base).join(folder));
            }
        }
    }
    #[cfg(target_os = "macos")]
    let apple_git = {
        extra.extend(["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"].map(PathBuf::from));
        // xcode-select -p only reads the selected directory; unlike the
        // /usr/bin/git launcher it never offers to install developer tools.
        let mut select = Command::new("/usr/bin/xcode-select");
        if let Some(taken) = taken {
            select
                .env_clear()
                .envs(taken.variables.iter().map(|(k, v)| (k, v)));
        }
        let installed = select
            .arg("-p")
            .output()
            .ok()
            .filter(|output| output.status.success())
            .is_some_and(|output| {
                Path::new(String::from_utf8_lossy(&output.stdout).trim())
                    .join("usr/bin/git")
                    .is_file()
            });
        Some((Path::new("/usr/bin/git"), installed))
    };
    #[cfg(not(target_os = "macos"))]
    let apple_git = None;
    locate_in(setting, path, &extra, apple_git)
}

// File-system locations are explicit so lookup and the Apple-launcher
// refusal can be tested with a fake layout without running any git program.
pub(crate) fn locate_in(
    setting: Option<OsString>,
    path: Option<OsString>,
    extra: &[PathBuf],
    apple_git: Option<(&Path, bool)>,
) -> Result<PathBuf, RemoteError> {
    let usable = |program: &Path| {
        program.is_file()
            && apple_git.is_none_or(|(launcher, installed)| {
                installed
                    || (program != launcher
                        && program.canonicalize().ok() != launcher.canonicalize().ok())
            })
    };
    if let Some(setting) = setting.filter(|s| !s.is_empty()) {
        let program = PathBuf::from(&setting);
        return if usable(&program) {
            Ok(program)
        } else {
            Err(RemoteError::new(
                ErrorClass::GitMissing,
                format!(
                    "the git program set for Mitcad (MITCAD_GIT) is unavailable: {} \
                     (Apple's launcher requires installed Command Line Tools or Xcode)",
                    program.display()
                ),
            ))
        };
    }
    let name = if cfg!(windows) { "git.exe" } else { "git" };
    let mut candidates: Vec<PathBuf> = path
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    candidates.extend_from_slice(extra);
    candidates
        .into_iter()
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(name))
        .find(|program| usable(program))
        .ok_or_else(|| {
            RemoteError::new(
                ErrorClass::GitMissing,
                "git is not installed: Cloud projects need the git program (on Windows, \
                 Git for Windows from https://git-scm.com; on macOS, Homebrew or MacPorts git, \
                 or Apple's Command Line Tools). Set its path in MITCAD_GIT when it \
                 is not on PATH. The local version history and component libraries over \
                 https:// work without it.",
            )
        })
}
