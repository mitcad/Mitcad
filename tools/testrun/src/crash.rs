// SPDX-License-Identifier: MIT
//! A crash's backtrace beside the test's log (mitcad#5742, README.md "A
//! crash's backtrace"): when a test program, mitcad-cli or the app ends on a
//! signal that dumps core (SIGSEGV, SIGABRT, SIGBUS, SIGFPE and the rest),
//! the check itself saves the backtrace of every thread as
//! `<log without .log>.crash-<n>.txt`, read by gdb from the core dump on the
//! host where the test ran (this machine, or the node's side of the
//! test), with no run or build of its own.
//!
//! - Each test the runner starts gets a tag of its own in its environment
//!   (`TAG`), which every process of the test inherits; a process started
//!   with it may dump core (`allow_cores`: the soft `RLIMIT_CORE` raised to
//!   the hard one, from the default 0). The test library of the Linux UI
//!   tests does the same for a test that check-all runs on this machine
//!   (`tools/ui-test-lib.sh`, `--crash-backtraces`).
//! - The core dumps go where the system puts them (`core_pattern`):
//!   apport's folder (`/var/lib/apport/coredump`, which apport writes for a
//!   program of no package when the core limit asks for it, owned by the
//!   user, at most five per user), or a plain `core` pattern's folder (the
//!   crashed process's working folder for a relative one). A handler of
//!   another kind (systemd-coredump) is not read.
//! - After a test that failed, the dumps written since it started that
//!   carry its tag (the variable is in the dumped stack, `TAG=<tag>\0`) are
//!   its own; another test's crash meanwhile never counts. When the test's
//!   output names a crash, the dump is waited for (`CORE_WAIT`): the system
//!   writes it after the process has ended.
//! - The program is read from the dump's notes (the mapped files and the
//!   process's name); gdb prints `thread apply all bt` of it into the file,
//!   after a header that names the program and the dump. No gdb: the file
//!   says so. A plain pattern's dump is removed once read; apport's stays
//!   (its folder is the system's, apport keeps it small). How gdb reads it
//!   within the host's memory: `backtrace`.
//! - A relative plain pattern (the nodes' `core`) puts the dump into the
//!   crashed process's working folder: for a ctest its `Working
//!   Directory:` in the test's `-V` output (`working_dirs`, mitcad#5782),
//!   looked in beside the runner's folder and the test's own temporary one.
//!   The test gets that temporary folder's path in `DIR`
//!   (`scratch_vars`): the UI test library starts the application there
//!   when the pattern cannot write the dump where the test runs (the
//!   source tree holds a folder `core/`).
//! - `mitcad-testrun --crash-on-purpose segv|abort` (`on_purpose`,
//!   mitcad#5782) is the child of the crash self-test
//!   (`tools/check-crash-backtraces.sh`): a program of no package with a
//!   second thread, ended by SIGSEGV or SIGABRT in a frame of its own name.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::backtrace::{self, Place, Reader};

/// The variable that tags a test's processes (and so their core dumps).
pub const TAG: &str = "MITCAD_TEST_CORE_TAG";
/// The variable that names the test's own temporary folder, where the
/// runner looks for a relative plain pattern's dump too (mitcad#5782): the
/// UI test library starts the application there when the pattern cannot
/// write the dump where the test runs (`tools/ui-test-lib.sh`,
/// `ui_exec_app`).
pub const DIR: &str = "MITCAD_TEST_CORE_DIR";

/// The variables of a test's temporary folder, `TMPDIR` and the rest, with
/// `DIR`: the folder where its crashes' dumps may go.
pub fn scratch_vars(scratch: &crate::scratch::Scratch) -> Vec<(String, String)> {
    let mut vars = scratch.vars();
    vars.push((
        DIR.to_owned(),
        scratch.path().to_string_lossy().into_owned(),
    ));
    vars
}

/// The command line of the test library's call (`command`).
pub const COMMAND: &str = "--crash-backtraces";
/// apport's folder of user core dumps (`APPORT_COREDUMP_DIR` as apport's own).
const APPORT_DIR: &str = "/var/lib/apport/coredump";
/// How long a crash's core dump is waited for after the test ended.
const CORE_WAIT: Duration = Duration::from_secs(15);
/// How long a dump may still grow before it counts as written.
const SETTLE_WAIT: Duration = Duration::from_secs(60);
/// Older than the test's start by this much still counts (a node's clock,
/// a file system's coarse times).
const MARGIN: Duration = Duration::from_secs(5);

/// A tag of the run's own for its `seq`-th test.
pub fn new_tag(seq: u64) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("{}-{seq}-{nanos}", std::process::id())
}

/// The tag in a test's variables, if any.
pub fn tag_of(env: &[(String, String)]) -> Option<&str> {
    env.iter()
        .rev()
        .find(|(name, _)| name == TAG)
        .map(|(_, value)| value.as_str())
}

/// Lets this process and its children dump core: the soft core limit
/// raised to the hard one. Called between fork and exec (`sys::spawn`, a
/// tagged test), so only system calls.
#[cfg(target_os = "linux")]
pub fn allow_cores() {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: getrlimit and setrlimit only read and write the given struct.
    unsafe {
        if libc::getrlimit(libc::RLIMIT_CORE, &mut limit) == 0 && limit.rlim_cur != limit.rlim_max {
            limit.rlim_cur = limit.rlim_max;
            libc::setrlimit(libc::RLIMIT_CORE, &limit);
        }
    }
}

/// Whether a test's output names a crash (ctest's `Exception`, a shell's
/// or the app's own line), so that its core dump is waited for.
pub fn names_a_crash(output: &str) -> bool {
    const SIGNS: [&str; 12] = [
        "***Exception:",
        "Segmentation fault",
        "SegFault",
        "SIGSEGV",
        "SIGABRT",
        "SIGBUS",
        "SIGFPE",
        "Bus error",
        "Floating point exception",
        "core dumped",
        "Child aborted",
        "MitCad crashed:",
    ];
    SIGNS.iter().any(|sign| output.contains(sign))
}

/// The working folders a ctest's `-V` output names (`<n>: Working
/// Directory: <folder>`, absolute ones), each once: where a relative plain
/// pattern puts a crashed test program's core dump (mitcad#5782: on the
/// nodes `core_pattern` is `core`, and a ctest runs in its folder of the
/// build tree, not in the runner's).
pub fn working_dirs(output: &str) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for line in output.lines() {
        let Some((_, rest)) = line.split_once("Working Directory:") else {
            continue;
        };
        let dir = PathBuf::from(rest.trim());
        if dir.is_absolute() && !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// `<log without .log>`: where a test's backtraces go, `<that>.crash-<n>.txt`.
pub fn prefix_of(log: &Path) -> PathBuf {
    match log.to_str().and_then(|text| text.strip_suffix(".log")) {
        Some(stem) => PathBuf::from(stem),
        None => log.to_owned(),
    }
}

/// The backtrace files of `prefix` written since `since` (by this process
/// or a node's side), oldest first.
pub fn written_since(prefix: &Path, since: SystemTime) -> Vec<PathBuf> {
    let (Some(dir), Some(stem)) = (prefix.parent(), prefix.file_name().and_then(|n| n.to_str()))
    else {
        return Vec::new();
    };
    let start = format!("{stem}.crash-");
    let since = since.checked_sub(MARGIN * 12).unwrap_or(UNIX_EPOCH);
    let mut found: Vec<(SystemTime, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let which = name.strip_prefix(&start)?.strip_suffix(".txt")?;
            // A number, or the full backtrace of a crash (`backtrace`).
            let known = match which.strip_prefix("full-") {
                Some(kind) => kind.bytes().all(|b| b.is_ascii_hexdigit()),
                None => which.bytes().all(|b| b.is_ascii_digit()),
            };
            if which.is_empty() || !known {
                return None;
            }
            let modified = entry.metadata().ok()?.modified().ok()?;
            (modified >= since).then(|| (modified, entry.path()))
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, path)| path).collect()
}

/// Where this system puts core dumps (`/proc/sys/kernel/core_pattern`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Handler {
    /// apport's folder.
    Apport(PathBuf),
    /// A plain pattern: its folder (None: the crashed process's working
    /// folder) and the start of its file names.
    Plain { dir: Option<PathBuf>, start: String },
    /// Another handler (the pattern), not read.
    Other(String),
}

/// The handler of a `core_pattern` text.
pub fn handler_of(pattern: &str) -> Handler {
    let pattern = pattern.trim();
    if let Some(program) = pattern.strip_prefix('|') {
        if program.contains("apport") {
            let dir = std::env::var_os("APPORT_COREDUMP_DIR")
                .map_or_else(|| PathBuf::from(APPORT_DIR), PathBuf::from);
            return Handler::Apport(dir);
        }
        return Handler::Other(pattern.to_owned());
    }
    if pattern.is_empty() {
        return Handler::Other(String::new());
    }
    let path = Path::new(pattern);
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("core");
    let start = name.split('%').next().unwrap_or("").to_owned();
    let start = if start.is_empty() {
        "core".to_owned()
    } else {
        start
    };
    // A kernel pattern is absolute when it starts with '/' (Path::is_absolute
    // asks for a drive on Windows, where the unit tests read the same texts).
    let dir = path
        .parent()
        .filter(|dir| pattern.starts_with('/') && !dir.as_os_str().is_empty())
        .map(Path::to_owned);
    Handler::Plain { dir, start }
}

/// This system's handler.
pub fn handler() -> Handler {
    match fs::read_to_string("/proc/sys/kernel/core_pattern") {
        Ok(pattern) => handler_of(&pattern),
        Err(_) => Handler::Other("no core_pattern".to_owned()),
    }
}

/// The link of the initial PID namespace (`PROC_PID_INIT_INO`), the
/// one apport runs in.
const INIT_PID_NS: &str = "pid:[4026531836]";

/// The mount ID of the root mount in a `mountinfo` text (the first line
/// whose mount point is `/`).
pub fn root_mount_id(mountinfo: &str) -> Option<u64> {
    mountinfo.lines().find_map(|line| {
        let mut fields = line.split(' ');
        let id = fields.next()?;
        if fields.nth(3)? == "/" {
            id.parse().ok()
        } else {
            None
        }
    })
}

/// Why apport keeps no dump of a process that crashes here, by apport's
/// own rule (`_check_global_pid_and_forward` in
/// `/usr/share/apport/apport`), or None when it may keep one or that
/// cannot be told. apport runs in the system's first namespaces. A crash
/// in a PID namespace of its own goes to that namespace's apport, through
/// its `/run/apport.socket`; without one nothing is kept. A crash in the
/// first PID namespace but another mount namespace (the build root,
/// `tools/dev-env/build-root.sh`: bwrap makes a mount namespace and no PID
/// namespace) is logged "crashed in a separate mount namespace, ignoring"
/// and not kept. `pid_ns`: this process's `/proc/self/ns/pid` link;
/// `socket`: `/run/apport.socket` is there; `own_root` and `init_root`:
/// the root mount's ID in this process's and in process 1's mountinfo
/// (the same in the same mount namespace, different copies in another).
pub fn apport_ignores(
    pid_ns: Option<&str>,
    socket: bool,
    own_root: Option<u64>,
    init_root: Option<u64>,
) -> Option<String> {
    if let Some(ns) = pid_ns.filter(|ns| *ns != INIT_PID_NS) {
        return (!socket).then(|| {
            format!(
                "this process is in a PID namespace of its own ({ns}): apport hands its \
                 crash to that namespace's apport, and there is none (no /run/apport.socket)"
            )
        });
    }
    match (own_root, init_root) {
        (Some(own), Some(init)) if own != init => Some(
            "this process is in a mount namespace other than apport's (a build root's \
             bwrap): apport ignores a crash there (\"crashed in a separate mount \
             namespace, ignoring\")"
                .to_owned(),
        ),
        _ => None,
    }
}

/// Why `handler` keeps no dump of a process that crashes here (apport's
/// rule, `apport_ignores`, read from this process's /proc), or None.
pub fn kept_nowhere(handler: &Handler) -> Option<String> {
    if !matches!(handler, Handler::Apport(_)) {
        return None;
    }
    let pid_ns = fs::read_link("/proc/self/ns/pid")
        .ok()
        .map(|link| link.to_string_lossy().into_owned());
    let root_of = |path: &str| {
        fs::read_to_string(path)
            .ok()
            .and_then(|text| root_mount_id(&text))
    };
    apport_ignores(
        pid_ns.as_deref(),
        Path::new("/run/apport.socket").exists(),
        root_of("/proc/self/mountinfo"),
        root_of("/proc/1/mountinfo"),
    )
}

/// The dumps the handler may have written since `since`: files of its
/// folder (or of `dirs`, a relative plain pattern's) of its names.
fn candidates(handler: &Handler, dirs: &[PathBuf], since: SystemTime) -> Vec<PathBuf> {
    let (folders, start): (Vec<PathBuf>, &str) = match handler {
        Handler::Apport(dir) => (vec![dir.clone()], "core."),
        Handler::Plain {
            dir: Some(dir),
            start,
        } => (vec![dir.clone()], start.as_str()),
        Handler::Plain { dir: None, start } => (dirs.to_vec(), start.as_str()),
        Handler::Other(_) => return Vec::new(),
    };
    let since = since.checked_sub(MARGIN).unwrap_or(UNIX_EPOCH);
    let mut found: Vec<(SystemTime, PathBuf)> = Vec::new();
    for folder in folders {
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if !name.starts_with(start) || name.ends_with(".txt") {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            let Ok(modified) = meta.modified() else {
                continue;
            };
            if meta.is_file() && modified >= since {
                found.push((modified, entry.path()));
            }
        }
    }
    found.sort();
    found.dedup_by(|a, b| a.1 == b.1);
    found.into_iter().map(|(_, path)| path).collect()
}

/// Waits until a dump stops growing (the handler writes it after the
/// process ended): its size the same twice, half a second apart.
fn settle(path: &Path, reader: &Reader) {
    let deadline = Instant::now() + SETTLE_WAIT;
    let mut last = None;
    while Instant::now() < deadline && !reader.stopped() {
        let size = fs::metadata(path).map(|m| m.len()).ok();
        if size.is_some() && size == last {
            return;
        }
        last = size;
        thread::sleep(Duration::from_millis(500));
    }
}

/// Whether the file holds `needle` (read in blocks, a needle across two
/// blocks found too). False when it cannot be read (another user's dump).
fn holds(path: &Path, needle: &[u8]) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut block = vec![0u8; 8 << 20];
    let mut carry: Vec<u8> = Vec::new();
    loop {
        let read = match file.read(&mut block) {
            Ok(0) | Err(_) => return false,
            Ok(read) => read,
        };
        let mut window = std::mem::take(&mut carry);
        window.extend_from_slice(&block[..read]);
        if window.windows(needle.len()).any(|w| w == needle) {
            return true;
        }
        let keep = needle.len().saturating_sub(1).min(window.len());
        carry = window[window.len() - keep..].to_vec();
    }
}

/// What a core dump's notes say of its process: the mapped files (the
/// program first, as it is mapped lowest) and the process's name.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Notes {
    pub files: Vec<String>,
    pub name: String,
}

/// The notes of a 64-bit little-endian ELF core dump (x86-64, AArch64);
/// None when it is not one.
pub fn read_notes(path: &Path) -> Option<Notes> {
    let mut file = File::open(path).ok()?;
    let mut header = [0u8; 64];
    file.read_exact(&mut header).ok()?;
    // ELF, 64-bit, little-endian, a core file (ET_CORE 4).
    if &header[..4] != b"\x7fELF" || header[4] != 2 || header[5] != 1 || u16_at(&header, 16)? != 4 {
        return None;
    }
    let phoff = u64_at(&header, 32)?;
    let phentsize = u64::from(u16_at(&header, 54)?);
    let phnum = u64::from(u16_at(&header, 56)?);
    let mut notes = Notes::default();
    for i in 0..phnum.min(1 << 16) {
        let mut entry = vec![0u8; usize::try_from(phentsize).ok()?.max(56)];
        read_at(&mut file, phoff + i * phentsize, &mut entry)?;
        // PT_NOTE 4: its offset and size.
        if u32_at(&entry, 0)? != 4 {
            continue;
        }
        let size = usize::try_from(u64_at(&entry, 32)?).ok()?.min(64 << 20);
        let mut data = vec![0u8; size];
        read_at(&mut file, u64_at(&entry, 8)?, &mut data)?;
        parse_notes(&data, &mut notes);
    }
    Some(notes)
}

fn parse_notes(data: &[u8], notes: &mut Notes) {
    let align = |n: usize| n.div_ceil(4) * 4;
    let mut at = 0;
    while at + 12 <= data.len() {
        let (Some(namesz), Some(descsz), Some(kind)) =
            (u32_at(data, at), u32_at(data, at + 4), u32_at(data, at + 8))
        else {
            return;
        };
        let desc = at + 12 + align(namesz as usize);
        let end = desc + descsz as usize;
        if end > data.len() {
            return;
        }
        let desc = &data[desc..end];
        match kind {
            // NT_PRPSINFO: the process's name (pr_fname) at 40, 16 bytes.
            3 if desc.len() >= 56 => {
                let name = &desc[40..56];
                let name = &name[..name.iter().position(|&b| b == 0).unwrap_or(name.len())];
                notes.name = String::from_utf8_lossy(name).into_owned();
            }
            // NT_FILE: count, page size, count (start, end, offset) and
            // the names.
            0x4649_4c45 => {
                if let Some(count) = u64_at(desc, 0).and_then(|c| usize::try_from(c).ok()) {
                    let names = 16usize.saturating_add(count.saturating_mul(24));
                    if names <= desc.len() {
                        notes.files = desc[names..]
                            .split(|&b| b == 0)
                            .filter(|name| !name.is_empty())
                            .map(|name| String::from_utf8_lossy(name).into_owned())
                            .collect();
                    }
                }
            }
            _ => {}
        }
        at = end.div_ceil(4) * 4;
    }
}

/// The program of a dump: the mapped file whose name begins as the
/// process's name, else the first one.
pub fn program_of(notes: &Notes) -> Option<PathBuf> {
    let named = notes.files.iter().find(|file| {
        !notes.name.is_empty()
            && Path::new(file)
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|base| base.starts_with(&notes.name))
    });
    named.or(notes.files.first()).map(PathBuf::from)
}

pub(crate) fn read_at(file: &mut File, offset: u64, buffer: &mut [u8]) -> Option<()> {
    use std::io::{Seek, SeekFrom};
    file.seek(SeekFrom::Start(offset)).ok()?;
    file.read_exact(buffer).ok()
}

pub(crate) fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

pub(crate) fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

pub(crate) fn u64_at(data: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(data.get(at..at + 8)?.try_into().ok()?))
}

/// The next backtrace file of `prefix`: the first number without a file
/// of this test's run (one older than `since` is an earlier run's, replaced).
fn next_file(prefix: &Path, since: SystemTime) -> PathBuf {
    let since = since.checked_sub(MARGIN).unwrap_or(UNIX_EPOCH);
    let mut n = 1;
    loop {
        let mut name = prefix.as_os_str().to_owned();
        name.push(format!(".crash-{n}.txt"));
        let path = PathBuf::from(name);
        let ours = fs::metadata(&path)
            .and_then(|m| m.modified())
            .is_ok_and(|modified| modified >= since);
        if !ours {
            return path;
        }
        n += 1;
    }
}

/// Writes the backtrace of every thread of `core` into `out`: a header,
/// then gdb's output (or why there is none, `backtrace::read`).
fn write_backtrace(core: &Path, out: &Path, prefix: &Path, reader: &Reader) -> io::Result<()> {
    let notes = read_notes(core);
    let program = notes.as_ref().and_then(program_of);
    let size = fs::metadata(core).map_or(0, |m| m.len());
    File::create(out)?;
    // Appended to, by gdb and by this process in turn.
    let mut file = OpenOptions::new().read(true).append(true).open(out)?;
    writeln!(
        file,
        "The backtrace of every thread at a crash (mitcad#5742), read by gdb from its core dump."
    )?;
    match &program {
        Some(program) => writeln!(file, "program: {}", program.display())?,
        None => writeln!(file, "program: not named in the core dump")?,
    }
    writeln!(
        file,
        "core dump: {} ({} MB) on {}",
        core.display(),
        size.div_ceil(1 << 20),
        backtrace::host()
    )?;
    writeln!(file)?;
    file.flush()?;
    let files = notes.map(|notes| notes.files).unwrap_or_default();
    backtrace::read(program.as_deref(), &files, core, &mut file, prefix, reader)
}

/// The backtraces of the core dumps the test tagged `tag` left since
/// `since`, written as `<prefix>.crash-<n>.txt` (`dirs`: where a relative
/// plain pattern puts them, the test's working folders). `wait`: the test's
/// output names a crash, so its dump is waited for. Prints nothing (a
/// node's side answers on its standard output).
pub fn collect(
    tag: &str,
    since: SystemTime,
    dirs: &[PathBuf],
    prefix: &Path,
    wait: bool,
    reader: &Reader,
) -> Vec<PathBuf> {
    collect_with(&handler(), tag, since, dirs, prefix, wait, reader)
}

fn collect_with(
    handler: &Handler,
    tag: &str,
    since: SystemTime,
    dirs: &[PathBuf],
    prefix: &Path,
    wait: bool,
    reader: &Reader,
) -> Vec<PathBuf> {
    if tag.is_empty() || matches!(handler, Handler::Other(_)) {
        return Vec::new();
    }
    let needle = format!("{TAG}={tag}\0").into_bytes();
    let deadline = Instant::now() + if wait { CORE_WAIT } else { Duration::ZERO };
    let mut checked: HashSet<PathBuf> = HashSet::new();
    let mut ours: Vec<PathBuf> = Vec::new();
    loop {
        let mut new = false;
        for core in candidates(handler, dirs, since) {
            if checked.contains(&core) {
                continue;
            }
            settle(&core, reader);
            if holds(&core, &needle) {
                ours.push(core.clone());
                new = true;
            }
            checked.insert(core);
        }
        // Once one is found, one more look for the test's other crashes.
        if (!ours.is_empty() && !new) || Instant::now() >= deadline || reader.stopped() {
            break;
        }
        thread::sleep(Duration::from_millis(500));
    }
    let mut written = Vec::new();
    for core in ours {
        let out = next_file(prefix, since);
        if write_backtrace(&core, &out, prefix, reader).is_ok() {
            written.push(out);
        }
        // A plain pattern's dump is the test's own file: gone once read.
        if matches!(handler, Handler::Plain { .. }) {
            let _ = fs::remove_file(&core);
        }
    }
    written
}

/// `mitcad-testrun --crash-backtraces --tag TAG --since SECONDS --out PREFIX
/// [--dir DIR]... [--log FILE]...`: the test library's call
/// (`tools/ui-test-lib.sh`, a failed UI test that check-all runs on this
/// machine). The dumps of the processes tagged TAG since SECONDS (since the
/// epoch) as PREFIX.crash-<n>.txt; the dump waited for when a --log names a
/// crash. Prints each file's place.
pub fn command(args: &[String]) -> u8 {
    let mut tag = None;
    let mut since = None;
    let mut out = None;
    let mut dirs = Vec::new();
    let mut logs = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let Some(value) = args.get(i + 1) else {
            eprintln!("mitcad-testrun {COMMAND}: {} needs a value", args[i]);
            return 2;
        };
        match args[i].as_str() {
            "--tag" => tag = Some(value.clone()),
            "--since" => since = value.parse::<u64>().ok(),
            "--out" => out = Some(PathBuf::from(value)),
            "--dir" => dirs.push(PathBuf::from(value)),
            "--log" => logs.push(PathBuf::from(value)),
            other => {
                eprintln!("mitcad-testrun {COMMAND}: unknown option {other}");
                return 2;
            }
        }
        i += 2;
    }
    let (Some(tag), Some(since), Some(out)) = (tag, since, out) else {
        eprintln!("mitcad-testrun {COMMAND}: needs --tag, --since (seconds) and --out");
        return 2;
    };
    let wait = logs
        .iter()
        .any(|log| names_a_crash(&String::from_utf8_lossy(&fs::read(log).unwrap_or_default())));
    let since = UNIX_EPOCH + Duration::from_secs(since);
    for file in collect(
        &tag,
        since,
        &dirs,
        &out,
        wait,
        &Reader::here(Place::Library),
    ) {
        println!(
            "the backtrace of every thread at a crash: {}",
            file.display()
        );
    }
    0
}

/// The command line of the crash self-test's child (`on_purpose`).
pub const ON_PURPOSE: &str = "--crash-on-purpose";

/// `mitcad-testrun --crash-on-purpose segv|abort` (mitcad#5782): the child
/// of the crash self-test (`tools/check-crash-backtraces.sh`), which the
/// self-test runs as the check runs a ctest and a UI test, here and on the
/// nodes. It starts a second thread, which waits in
/// `crash_on_purpose_waiting`, prints a line that names the signal (so
/// that the runner waits for the core dump, `names_a_crash`), and ends by
/// SIGSEGV in `crash_on_purpose_segv` or SIGABRT in
/// `crash_on_purpose_abort`: the backtrace file then holds both threads
/// and the crashing frame by its name. 2 for anything else; it never
/// returns otherwise.
pub fn on_purpose(args: &[String]) -> u8 {
    let segv = match args {
        [kind] if kind == "segv" => true,
        [kind] if kind == "abort" => false,
        _ => {
            eprintln!("mitcad-testrun {ON_PURPOSE}: needs segv or abort");
            return 2;
        }
    };
    let ready = Arc::new(Barrier::new(2));
    let theirs = Arc::clone(&ready);
    let waiting = thread::Builder::new()
        .name("crash-waiting".to_owned())
        .spawn(move || crash_on_purpose_waiting(&theirs));
    if let Err(e) = waiting {
        eprintln!("mitcad-testrun {ON_PURPOSE}: the second thread did not start: {e}");
        return 2;
    }
    ready.wait();
    let signal = if segv { "SIGSEGV" } else { "SIGABRT" };
    println!("mitcad-testrun {ON_PURPOSE}: {signal} on purpose, a second thread waiting");
    let _ = io::stdout().flush();
    if segv {
        crash_on_purpose_segv()
    } else {
        crash_on_purpose_abort()
    }
}

/// The self-test child's second thread: waits until the process ends.
#[inline(never)]
fn crash_on_purpose_waiting(ready: &Barrier) {
    ready.wait();
    loop {
        thread::park();
    }
}

/// Ends the process by SIGSEGV in this frame: a write to an address in the
/// first page, which no process maps. (std's own SIGSEGV handler, there
/// for stack overflows, gives a fault outside a guard page back to the
/// default action, which dumps core.)
#[inline(never)]
fn crash_on_purpose_segv() -> ! {
    let address = std::ptr::without_provenance_mut::<u8>(std::hint::black_box(16));
    // SAFETY: none is wanted: the write faults on purpose and the process
    // ends here.
    unsafe { address.write_volatile(1) };
    std::process::abort()
}

/// Ends the process by SIGABRT raised in this frame (std's abort after it,
/// should the signal ever return).
#[inline(never)]
fn crash_on_purpose_abort() -> ! {
    // SAFETY: raise only sends this process the signal.
    #[cfg(unix)]
    unsafe {
        libc::raise(libc::SIGABRT);
    }
    std::process::abort()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")]
    use std::process::Command;

    /// A machine without a check's variables, whatever this test runs in.
    fn plain_reader() -> Reader<'static> {
        Reader::new(Place::Runner, |_| None, None, &backtrace::NEVER)
    }

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mitcad-testrun-crash-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn core_patterns_name_their_folders() {
        assert!(matches!(
            handler_of("|/usr/share/apport/apport -p%p -s%s -c%c -d%d -P%P -u%u -g%g -F%F -- %E\n"),
            Handler::Apport(_)
        ));
        assert_eq!(
            handler_of("core"),
            Handler::Plain {
                dir: None,
                start: "core".into()
            }
        );
        assert_eq!(
            handler_of("/var/cores/core.%e.%p"),
            Handler::Plain {
                dir: Some(PathBuf::from("/var/cores")),
                start: "core.".into()
            }
        );
        assert!(matches!(
            handler_of("|/usr/lib/systemd/systemd-coredump %P %u %g %s %t %c %h"),
            Handler::Other(_)
        ));
    }

    #[test]
    fn apport_keeps_no_dump_of_another_namespaces_crash() {
        let host = "42 1 8:2 / / rw,relatime shared:1 - ext4 /dev/sda2 rw\n\
                    41 42 0:7 / /dev rw,nosuid shared:2 - devtmpfs devtmpfs rw\n";
        let root = "1203 1180 0:91 / / rw,nosuid,nodev - tmpfs tmpfs rw\n\
                    1204 1203 8:2 /usr /usr ro,relatime - ext4 /dev/sda2 rw\n";
        assert_eq!(root_mount_id(host), Some(42));
        assert_eq!(root_mount_id(root), Some(1203));
        assert_eq!(root_mount_id("garbage\n"), None);
        let init = Some(INIT_PID_NS);
        // The host's own run: the same namespaces as apport's, kept.
        assert_eq!(apport_ignores(init, false, Some(42), Some(42)), None);
        // Process 1's mounts unreadable: not told, so not skipped.
        assert_eq!(apport_ignores(init, false, Some(1203), None), None);
        assert_eq!(apport_ignores(None, false, None, None), None);
        // The build root: a mount namespace of its own, the first PID one.
        let why = apport_ignores(init, false, Some(1203), Some(42)).unwrap();
        assert!(why.contains("mount namespace"), "{why}");
        // A PID namespace of its own: kept only by that namespace's apport.
        let why = apport_ignores(Some("pid:[4026532999]"), false, None, None).unwrap();
        assert!(why.contains("/run/apport.socket"), "{why}");
        assert_eq!(
            apport_ignores(Some("pid:[4026532999]"), true, None, None),
            None
        );
        // Another handler is not apport's case.
        let plain = Handler::Plain {
            dir: None,
            start: "core".to_owned(),
        };
        assert_eq!(kept_nowhere(&plain), None);
    }

    #[test]
    fn a_crash_is_named_by_ctest_a_shell_or_the_app() {
        assert!(names_a_crash(
            "1/1 Test #1: core.x ...***Exception: SegFault  0.10 sec"
        ));
        assert!(names_a_crash(
            "line 3: 123 Segmentation fault (core dumped) mitcad-cli run"
        ));
        assert!(names_a_crash("MitCad crashed: SIGABRT; crash report: /x"));
        assert!(!names_a_crash("1/1 Test #1: core.x ...***Failed  0.10 sec"));
    }

    // Unix paths (absolute there; core dumps are read on Linux only).
    #[cfg(unix)]
    #[test]
    fn a_ctests_working_folders_are_read_from_its_verbose_output() {
        // mitcad#5782: on the nodes a relative `core` pattern puts the
        // dump into the test's folder of the build tree.
        let log = "Test project /b\n\
                   444: Test command: /b/geometry/test_x\n\
                   444: Working Directory: /b/geometry\n\
                   444: Environment variables: \n\
                   445: Working Directory: /b/geometry\n\
                   446: Working Directory: relative/one\n\
                   447: Working Directory: /b/app\n\
                   1/1 Test #444: x ...***Exception: SegFault  0.10 sec\n";
        assert_eq!(
            working_dirs(log),
            [PathBuf::from("/b/geometry"), PathBuf::from("/b/app")]
        );
        assert!(working_dirs("no such line\n").is_empty());
    }

    #[test]
    fn the_crash_child_takes_only_segv_or_abort() {
        assert_eq!(on_purpose(&[]), 2);
        assert_eq!(on_purpose(&["bus".to_owned()]), 2);
        assert_eq!(on_purpose(&["segv".to_owned(), "x".to_owned()]), 2);
    }

    #[test]
    fn a_test_is_told_the_folder_where_its_dumps_are_read() {
        let base = dir("scratch-vars");
        let scratch = crate::scratch::Scratch::make(&base, 3).unwrap();
        let vars = scratch_vars(&scratch);
        let path = scratch.path().to_string_lossy().into_owned();
        assert_eq!(vars.last(), Some(&(DIR.to_owned(), path.clone())));
        assert!(vars.iter().any(|(k, v)| k == "TMPDIR" && *v == path));
    }

    #[test]
    fn the_test_owns_only_the_dumps_with_its_tag() {
        let dir = dir("tags");
        // A plain pattern's dumps in the test's folder: its own (the tag's
        // variable as in a dumped stack, across a block's end too) and
        // another test's.
        let mut own = vec![b'x'; (8 << 20) - 10];
        own.extend_from_slice(format!("PATH=/usr/bin\0{TAG}=7-1-5\0HOME=/h\0").as_bytes());
        fs::write(dir.join("core.101"), &own).unwrap();
        fs::write(dir.join("core.102"), format!("{TAG}=7-1-50\0").as_bytes()).unwrap();
        fs::write(dir.join("core.103"), format!("{TAG}=8-1-5\0").as_bytes()).unwrap();
        let handler = Handler::Plain {
            dir: None,
            start: "core".into(),
        };
        let since = SystemTime::now() - Duration::from_secs(1);
        let written = collect_with(
            &handler,
            "7-1-5",
            since,
            std::slice::from_ref(&dir),
            &dir.join("unit"),
            false,
            &plain_reader(),
        );
        assert_eq!(written, vec![dir.join("unit.crash-1.txt")]);
        let text = fs::read_to_string(&written[0]).unwrap();
        assert!(text.contains("core.101"), "{text}");
        assert!(
            text.contains("program: not named in the core dump"),
            "{text}"
        );
        // Read once, the test's own dump is gone; the others stay.
        assert!(!dir.join("core.101").exists());
        assert!(dir.join("core.102").exists() && dir.join("core.103").exists());
        assert_eq!(written_since(&dir.join("unit"), since), written);
        assert!(written_since(&dir.join("other"), since).is_empty());
        // The full backtrace of one of them is named too, nothing else.
        let full = dir.join("unit.crash-full-0123456789abcdef.txt");
        fs::write(&full, "x").unwrap();
        fs::write(dir.join("unit.crash-notes.txt"), "x").unwrap();
        let named = written_since(&dir.join("unit"), since);
        assert_eq!(named.len(), 2, "{named:?}");
        assert!(named.contains(&full), "{named:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_dumps_notes_name_its_program() {
        let mut notes = Notes::default();
        let mut data = Vec::new();
        // NT_PRPSINFO with the name "mitcad-cli" at 40.
        let mut info = vec![0u8; 136];
        info[40..50].copy_from_slice(b"mitcad-cli");
        data.extend_from_slice(&5u32.to_le_bytes());
        data.extend_from_slice(&(info.len() as u32).to_le_bytes());
        data.extend_from_slice(&3u32.to_le_bytes());
        data.extend_from_slice(b"CORE\0\0\0\0");
        data.extend_from_slice(&info);
        // NT_FILE of two mappings: a library first, then the program.
        let mut files = Vec::new();
        files.extend_from_slice(&2u64.to_le_bytes());
        files.extend_from_slice(&4096u64.to_le_bytes());
        files.extend_from_slice(&[0u8; 48]);
        files.extend_from_slice(b"/lib/libc.so.6\0/build/tools/cli/mitcad-cli\0");
        while files.len() % 4 != 0 {
            files.push(0);
        }
        data.extend_from_slice(&5u32.to_le_bytes());
        data.extend_from_slice(&(files.len() as u32).to_le_bytes());
        data.extend_from_slice(&0x4649_4c45u32.to_le_bytes());
        data.extend_from_slice(b"CORE\0\0\0\0");
        data.extend_from_slice(&files);
        parse_notes(&data, &mut notes);
        assert_eq!(notes.name, "mitcad-cli");
        assert_eq!(
            notes.files,
            ["/lib/libc.so.6", "/build/tools/cli/mitcad-cli"]
        );
        assert_eq!(
            program_of(&notes),
            Some(PathBuf::from("/build/tools/cli/mitcad-cli"))
        );
    }

    /// The whole way on this system (mitcad#5742): a program of no package
    /// (a copy of `sleep`) started tagged as the runner starts a test, then
    /// ended by SIGSEGV, leaves the backtrace of its threads beside the
    /// test's log, read by gdb from its core dump. Skipped where the system
    /// keeps no dump the runner reads (another handler, a hard core limit
    /// of 0, or, once the crash left nothing, apport that keeps no dump of
    /// a crash in this process's namespaces: the build root,
    /// `kept_nowhere`) and where gdb is missing (then the file says so).
    #[cfg(target_os = "linux")]
    #[test]
    fn a_crashed_test_program_leaves_its_backtrace() {
        let handler = handler();
        if matches!(handler, Handler::Other(_)) {
            eprintln!("skipped: core dumps go to a handler the runner does not read ({handler:?})");
            return;
        }
        let mut hard = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: getrlimit only writes the given struct.
        if unsafe { libc::getrlimit(libc::RLIMIT_CORE, &mut hard) } != 0 || hard.rlim_max == 0 {
            eprintln!("skipped: the hard core limit is 0");
            return;
        }
        let dir = dir("sleep");
        let program = dir.join("crashing-sleep");
        // Copied by a process of its own (crate::test_program: no write
        // descriptor of this process when it starts).
        let copied = Command::new("cp")
            .arg("/bin/sleep")
            .arg(&program)
            .status()
            .unwrap();
        assert!(copied.success());
        let mut tried = 0;
        let written = loop {
            tried += 1;
            let tag = new_tag(tried);
            let since = SystemTime::now();
            let spec = crate::sys::Spec {
                program: "sh".into(),
                args: vec![
                    "-c".into(),
                    "./crashing-sleep 30 & p=$!; sleep 0.3; kill -SEGV $p; wait $p".into(),
                ],
                log: dir.join("test.log"),
                limit: None,
                seq: tried,
                cgroup: false,
                env: vec![(TAG.into(), tag.clone())],
                cwd: Some(dir.clone()),
            };
            let mut process = crate::sys::spawn(&spec).unwrap();
            let start = Instant::now();
            while process.poll().is_none() {
                assert!(
                    start.elapsed() < Duration::from_secs(30),
                    "the test program did not end"
                );
                thread::sleep(Duration::from_millis(50));
            }
            let written = collect(
                &tag,
                since,
                std::slice::from_ref(&dir),
                &dir.join("test"),
                true,
                &plain_reader(),
            );
            // apport takes one crash at a time and drops one that comes
            // while it writes another's: once more then.
            if !written.is_empty() || tried == 2 {
                break written;
            }
        };
        // Told only after the crash left nothing, and only by apport's own
        // rule: a host where apport may keep the dump still fails below.
        if written.is_empty()
            && let Some(reason) = kept_nowhere(&handler)
        {
            eprintln!("skipped: apport keeps no core dump of a crash here: {reason}");
            let _ = fs::remove_dir_all(&dir);
            return;
        }
        assert_eq!(
            written.len(),
            1,
            "no backtrace beside the log ({handler:?})"
        );
        let text = fs::read_to_string(&written[0]).unwrap();
        assert!(text.contains("crashing-sleep"), "{text}");
        if !text.contains("gdb is not installed") {
            assert!(text.contains("SIGSEGV") && text.contains("#0"), "{text}");
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
