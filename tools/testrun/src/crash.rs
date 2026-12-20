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
//!   (its folder is the system's, apport keeps it small).

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The variable that tags a test's processes (and so their core dumps).
pub const TAG: &str = "MITCAD_TEST_CORE_TAG";
/// The command line of the test library's call (`command`).
pub const COMMAND: &str = "--crash-backtraces";
/// apport's folder of user core dumps (`APPORT_COREDUMP_DIR` as apport's own).
const APPORT_DIR: &str = "/var/lib/apport/coredump";
/// How long a crash's core dump is waited for after the test ended.
const CORE_WAIT: Duration = Duration::from_secs(15);
/// How long a dump may still grow before it counts as written.
const SETTLE_WAIT: Duration = Duration::from_secs(60);
/// How long gdb may read one dump.
const GDB_WAIT: Duration = Duration::from_secs(120);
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
            let number = name.strip_prefix(&start)?.strip_suffix(".txt")?;
            if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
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
fn settle(path: &Path) {
    let deadline = Instant::now() + SETTLE_WAIT;
    let mut last = None;
    while Instant::now() < deadline {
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

fn read_at(file: &mut File, offset: u64, buffer: &mut [u8]) -> Option<()> {
    use std::io::{Seek, SeekFrom};
    file.seek(SeekFrom::Start(offset)).ok()?;
    file.read_exact(buffer).ok()
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(data: &[u8], at: usize) -> Option<u64> {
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
/// then gdb's output (or why there is none).
fn write_backtrace(core: &Path, out: &Path) -> io::Result<()> {
    let notes = read_notes(core);
    let program = notes.as_ref().and_then(program_of);
    let size = fs::metadata(core).map_or(0, |m| m.len());
    let host = fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    let mut file = File::create(out)?;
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
        host.trim()
    )?;
    writeln!(file)?;
    file.flush()?;
    let mut gdb = Command::new("gdb");
    gdb.args(["-batch", "-nx", "-q"])
        .args(["-ex", "set debuginfod enabled off"])
        .args(["-ex", "set pagination off"])
        .args(["-ex", "set width 0"])
        .args(["-ex", "thread apply all bt"]);
    if let Some(program) = &program {
        gdb.arg(program);
    }
    gdb.arg("-c")
        .arg(core)
        .stdin(Stdio::null())
        .stdout(file.try_clone()?)
        .stderr(file.try_clone()?);
    let mut child = match gdb.spawn() {
        Ok(child) => child,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            writeln!(
                file,
                "No backtrace: gdb is not installed on {}.",
                host.trim()
            )?;
            return Ok(());
        }
        Err(e) => {
            writeln!(file, "No backtrace: gdb did not start: {e}")?;
            return Ok(());
        }
    };
    let deadline = Instant::now() + GDB_WAIT;
    loop {
        if child.try_wait()?.is_some() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            writeln!(
                file,
                "\ngdb did not end in {} s: stopped.",
                GDB_WAIT.as_secs()
            )?;
            return Ok(());
        }
        thread::sleep(Duration::from_millis(200));
    }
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
) -> Vec<PathBuf> {
    collect_with(&handler(), tag, since, dirs, prefix, wait)
}

fn collect_with(
    handler: &Handler,
    tag: &str,
    since: SystemTime,
    dirs: &[PathBuf],
    prefix: &Path,
    wait: bool,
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
            settle(&core);
            if holds(&core, &needle) {
                ours.push(core.clone());
                new = true;
            }
            checked.insert(core);
        }
        // Once one is found, one more look for the test's other crashes.
        if (!ours.is_empty() && !new) || Instant::now() >= deadline {
            break;
        }
        thread::sleep(Duration::from_millis(500));
    }
    let mut written = Vec::new();
    for core in ours {
        let out = next_file(prefix, since);
        if write_backtrace(&core, &out).is_ok() {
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
    for file in collect(&tag, since, &dirs, &out, wait) {
        println!(
            "the backtrace of every thread at a crash: {}",
            file.display()
        );
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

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
    /// of 0) and where gdb is missing (then the file says so).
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
            );
            // apport takes one crash at a time and drops one that comes
            // while it writes another's: once more then.
            if !written.is_empty() || tried == 2 {
                break written;
            }
        };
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
