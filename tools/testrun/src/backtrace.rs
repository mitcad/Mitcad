// SPDX-License-Identifier: MIT
//! How gdb reads a crash's core dump without taking the host's memory
//! (README.md "The memory of a crash's backtrace"; `crash` finds the dumps
//! and names the files).
//!
//! gdb indexes all debug information of a program and of every library it
//! had loaded before its first frame: 7.7 GiB for the debug application
//! (755 MiB of `.debug_info`). When a build broke every UI test's end,
//! several such gdbs at once ran hosts out of memory. So a dump is read in
//! two stages:
//!
//! 1. For every crash, at most two at once on a host (`take_slot`): a
//!    program that is small with all its libraries (`need`) by gdb as it is
//!    (that is then the full backtrace); else the large ones of them from
//!    copies without their `.debug_*` sections (`stripped_copy`, made at a
//!    run's first crash): every frame by name, no lines and arguments, in a
//!    fifth of the memory. gdb finds a library's copy through a folder tree
//!    (`objects::Tree`). (gdb's `-readnever` is no way out: it drops the
//!    unwind tables too, and the stack ends at the C library's `abort`. It
//!    is what is left when there is no copy.)
//! 2. For the first crash of each kind in a check (`signature`, `claim`),
//!    the full backtrace, `<log>.crash-full-<kind>.txt`, only where its
//!    memory can be booked. The other crashes' files name that file.
//!
//! The check script gives the folder of the run's marks (`MARKERS`), the
//! machine's own setup the command that books memory (`BOOKING`); on a
//! machine with neither, gdb reads every dump in full, as before.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::objects::{self, Object, Tree, Weight};
use crate::sys;

/// The variable that names the command which books memory for a gdb:
/// `<command> --crash-gdb --mib N --what KEY --timeout S [--slice S] --
/// gdb …` runs it within N MiB (or what it learned of KEY), or exits
/// with `REFUSED` at once and runs nothing.
pub const BOOKING: &str = "MITCAD_CRASH_GDB_GATE";
/// The variable that names the check run's folder of marks. The check
/// makes and removes it; nothing here ever makes it, so a late job of an
/// ended check marks nothing.
pub const MARKERS: &str = "MITCAD_CRASH_GDB_DIR";

/// How long gdb may read one dump.
pub const GDB_WAIT: Duration = Duration::from_secs(120);
/// How long a first stage waits for a slot and for memory.
const SLOT_WAIT: Duration = Duration::from_secs(60);
/// How long a crash waits for the stripped copy another one makes.
const COPY_WAIT: Duration = Duration::from_secs(90);
/// How long a full backtrace on a node asks again for memory.
const FULL_WAIT: Duration = Duration::from_secs(30);
/// How long before the runner gives the test up everything here has ended.
pub const END_MARGIN: Duration = Duration::from_secs(20);
/// A claim older than this is a lost host's.
const CLAIM_AGE: u64 = 30 + 120 + 30;
/// How many full backtraces of one kind of crash are tried in a run.
const TRIES: u32 = 3;
/// First stages at once on a host.
const SLOTS: u32 = 2;

/// The booking command's answers.
const REFUSED: i32 = 75;
const TIMED_OUT: i32 = 124;
const KILLED: i32 = 137;

const MIB: u64 = 1 << 20;
/// A gdb that needs at most this much (MiB, `need`) reads the program and
/// its libraries as they are: two of them stay within 1 GiB, so they are not
/// booked.
const SMALL_CAP: u64 = 512;
/// Of a program or library with more `.debug_*` sections than this a large
/// gdb reads a copy without them. Not `.debug_info` alone: gdb read a
/// browser library with 2 MiB of it, and 1 GiB of the rest, for 35 s and
/// then crashed.
const COPY_DEBUG: u64 = 64 * MIB;
/// A dump is kept for its full backtrace only with this much left where
/// it lies, so that it does not cut the next crash's dump short.
const DUMP_ROOM: u64 = 2048 * MIB;

/// The words of a report's or gdb's frame that is the crash handler's, the
/// signal's or the C++ runtime's way to it, not the crash: as
/// `tools/ui-failure-line.py`'s `HANDLER_FRAME` has them and as gdb writes
/// them. A test compares the two lists.
const HANDLER_WORDS: [(&str, &str); 13] = [
    ("writeReport", "writeReport"),
    ("onSignal", "onSignal"),
    ("onTerminate", "onTerminate"),
    ("__restore_rt", "__restore_rt"),
    ("raise", "=raise"),
    ("abort", "=abort"),
    ("gsignal", "=gsignal"),
    ("pthread_kill", "pthread_kill"),
    ("CrashHandler", "CrashHandler"),
    ("call_signal_handler", "call_signal_handler"),
    ("dispatch_occt_signal", "dispatch_occt_signal"),
    ("_ZSt9terminatev", "std::terminate"),
    ("_ZSt10unexpectedv", "std::unexpected"),
];
/// Frames of these libraries without a name are the way to the handler too.
const HANDLER_LIBRARIES: [&str; 2] = ["libc.so.6", "libstdc++.so.6"];

/// Who reads a dump.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The node's side of a test.
    Node,
    /// The runner, for a test that ran beside it.
    Runner,
    /// The UI test library, inside the test's own time limit: never the
    /// full backtrace.
    Library,
}

/// How dumps are read here.
pub struct Reader<'a> {
    pub place: Place,
    pub booking: Option<PathBuf>,
    pub markers: Option<PathBuf>,
    /// When everything must have ended (the runner gives the test up soon
    /// after).
    pub deadline: Option<Instant>,
    /// The runner stopped the test: every wait ends.
    pub ended: &'a AtomicBool,
    tools: Tools,
}

/// The programs and folders of the host (the unit tests' own ones).
#[derive(Clone)]
struct Tools {
    gdb: PathBuf,
    objcopy: PathBuf,
    slots: PathBuf,
    /// Whether programs can run in memory-capped scopes.
    scopes: fn() -> bool,
    /// How long a full backtrace on a node asks again for memory.
    full_wait: Duration,
}

/// Nobody stops the reader.
pub static NEVER: AtomicBool = AtomicBool::new(false);
/// The runner has read one full backtrace: it starts and ends no test
/// meanwhile, so one is what a run spends there.
static FULL_READ_HERE: AtomicBool = AtomicBool::new(false);
static SEQ: AtomicU64 = AtomicU64::new(0);

impl<'a> Reader<'a> {
    /// The reader at `place`, with the test's variables (`get`).
    pub fn new(
        place: Place,
        get: impl Fn(&str) -> Option<String>,
        deadline: Option<Instant>,
        ended: &'a AtomicBool,
    ) -> Reader<'a> {
        let path = |name| get(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        Reader {
            place,
            booking: path(BOOKING),
            markers: path(MARKERS),
            deadline,
            ended,
            tools: Tools {
                gdb: "gdb".into(),
                objcopy: "objcopy".into(),
                // The host's own, whatever TMPDIR a check has: two checks
                // on a host share the slots.
                slots: "/tmp".into(),
                scopes: sys::cgroups_available,
                full_wait: FULL_WAIT,
            },
        }
    }

    /// The reader at `place` with this process's variables.
    pub fn here(place: Place) -> Reader<'static> {
        Reader::new(place, |name| std::env::var(name).ok(), None, &NEVER)
    }

    /// The time left for waits and gdb, None without a deadline.
    fn left(&self) -> Option<Duration> {
        self.deadline
            .map(|at| at.saturating_duration_since(Instant::now()))
    }

    pub fn stopped(&self) -> bool {
        self.ended.load(Ordering::SeqCst) || self.left() == Some(Duration::ZERO)
    }

    /// `want`, or what is left of the time when that is less.
    fn within(&self, want: Duration) -> Duration {
        self.left().map_or(want, |left| left.min(want))
    }
}

/// How a gdb (or objcopy) ended.
#[derive(Debug, PartialEq, Eq)]
enum Ran {
    Ended(Option<i32>),
    /// Killed, not by the runner: at its memory limit, or by a host out
    /// of memory.
    Killed,
    TimedOut,
    /// The runner stopped the test meanwhile.
    Stopped,
    /// No memory for it: nothing ran (why).
    Refused(String),
    NotStarted(String),
}

impl Ran {
    /// Why there is no whole output, for the crash's file.
    fn why(&self) -> Option<String> {
        match self {
            Ran::Ended(Some(_)) => None,
            Ran::Ended(None) => Some("ended on a signal".to_owned()),
            Ran::Killed => Some("was killed for the memory it took".to_owned()),
            Ran::TimedOut => Some(format!("did not end in {} s: stopped", GDB_WAIT.as_secs())),
            Ran::Stopped => Some("stopped with the test".to_owned()),
            Ran::Refused(why) => Some(format!("not run: {why}")),
            Ran::NotStarted(why) => Some(why.clone()),
        }
    }
}

pub fn host() -> String {
    let name = fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    match name.trim() {
        "" => "this machine".to_owned(),
        name => name.to_owned(),
    }
}

/// The memory (MiB) a gdb needs that reads this much debug information and
/// this many symbols (bytes), with room for more. Measured: 7747 MiB for the
/// application (755 MiB of `.debug_info`, about 340 MiB of symbols), 1521
/// from its copy, 1211 for the browser helper from its library's copy (188
/// MiB of symbols), 1350 as it is.
fn need(debug_info: u64, symbols: u64) -> u64 {
    256 + (9 * debug_info + 6 * symbols).div_ceil(MIB)
}

/// gdb's arguments: the backtrace of every thread of `core`, the libraries
/// from `tree` if any.
fn gdb_args(program: Option<&Path>, tree: Option<&Tree>, core: &Path, never: bool) -> Vec<String> {
    let mut args: Vec<String> = ["-batch", "-nx", "-q"].map(str::to_owned).to_vec();
    if never {
        args.push("-readnever".to_owned());
    }
    // Before gdb loads the program and the dump (`-ex` comes after).
    for setting in [
        "set debuginfod enabled off",
        "set pagination off",
        "set width 0",
    ] {
        args.extend(["-iex".to_owned(), setting.to_owned()]);
    }
    if let Some(tree) = tree {
        let sysroot = format!("set sysroot {}", tree.root().display());
        args.extend(["-iex".to_owned(), sysroot]);
    }
    args.extend(["-ex".to_owned(), "thread apply all bt".to_owned()]);
    args.extend(program.map(|p| p.to_string_lossy().into_owned()));
    args.extend(["-c".to_owned(), core.to_string_lossy().into_owned()]);
    args
}

/// Runs `command`, its output at the end of `out`, for at most `limit`.
fn wait_for(mut command: Command, out: &File, limit: Duration, reader: &Reader) -> io::Result<Ran> {
    command
        .stdin(Stdio::null())
        .stdout(out.try_clone()?)
        .stderr(out.try_clone()?);
    // A runner that is killed leaves no gdb behind, whose slot would be
    // free already.
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: the hook runs between fork and exec and makes only the
        // prctl system call.
        unsafe {
            command.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL as libc::c_ulong);
                Ok(())
            });
        }
    }
    let name = command.get_program().to_string_lossy().into_owned();
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(Ran::NotStarted(format!(
                "{name} is not installed on {}",
                host()
            )));
        }
        Err(e) => return Ok(Ran::NotStarted(format!("{name} did not start: {e}"))),
    };
    let end = Instant::now() + limit;
    loop {
        if let Some(status) = child.try_wait()? {
            #[cfg(unix)]
            if std::os::unix::process::ExitStatusExt::signal(&status) == Some(libc::SIGKILL) {
                return Ok(Ran::Killed);
            }
            return Ok(Ran::Ended(status.code()));
        }
        let ended = reader.ended.load(Ordering::SeqCst);
        if ended || Instant::now() >= end {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(if ended { Ran::Stopped } else { Ran::TimedOut });
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Runs a program within `mib` MiB in a scope of its own, beside the
/// runner in its slice (whose ceiling then holds it too); as it is where
/// there are no scopes. On a node without them it does not run: nothing
/// there may take memory without a limit.
fn capped(
    program: &Path,
    args: &[String],
    mib: u64,
    out: &File,
    limit: Duration,
    reader: &Reader,
) -> io::Result<Ran> {
    if !(reader.tools.scopes)() {
        if reader.place == Place::Node {
            return Ok(Ran::Refused(format!(
                "systemd-run --user starts no scope on {}, and without one it has no memory limit",
                host()
            )));
        }
        let mut plain = Command::new(program);
        plain.args(args);
        return wait_for(plain, out, limit, reader);
    }
    let mut scoped = Command::new("systemd-run");
    scoped.args(["--user", "--scope", "--quiet", "--collect"]);
    scoped.arg(format!(
        "--unit=mitcad-gdb1-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::SeqCst)
    ));
    if let Some(slice) = sys::own_slice() {
        scoped.arg(format!("--slice={slice}"));
    }
    scoped
        .arg(format!("--property=MemoryMax={mib}M"))
        .arg("--property=MemorySwapMax=0")
        .arg("--")
        .arg(program)
        .args(args);
    // systemd-run becomes the program, so its end is the program's.
    wait_for(scoped, out, limit, reader)
}

/// Runs a program through the booking command: now, or `Refused`, and then
/// its reason is taken out of `out` again.
fn booked(
    booking: &Path,
    (mib, what): (u64, &str),
    program: &Path,
    args: &[String],
    out: &mut File,
    reader: &Reader,
) -> io::Result<Ran> {
    let start = out.seek(SeekFrom::End(0))?;
    let limit = reader.within(GDB_WAIT);
    let mut command = Command::new(booking);
    command
        .arg("--crash-gdb")
        .args(["--mib", &mib.to_string(), "--what", what])
        .args(["--timeout", &limit.as_secs().max(1).to_string()]);
    if let Some(slice) = sys::own_slice() {
        command.args(["--slice", slice]);
    }
    command.arg("--").arg(program).args(args);
    // It stops the program itself; a little later it is stuck.
    let ran = wait_for(command, out, limit + Duration::from_secs(10), reader)?;
    Ok(match ran {
        Ran::Ended(Some(REFUSED)) => {
            let said = text_from(out, start)?;
            out.set_len(start)?;
            let why = said.trim().trim_start_matches("refused: ");
            Ran::Refused(if why.is_empty() {
                "no memory for it".to_owned()
            } else {
                why.to_owned()
            })
        }
        Ran::Ended(Some(TIMED_OUT)) => Ran::TimedOut,
        Ran::Ended(Some(KILLED)) => Ran::Killed,
        ran => ran,
    })
}

/// `run` again every 2 s while it is refused, for at most `wait`.
fn retried(
    wait: Duration,
    reader: &Reader,
    mut run: impl FnMut() -> io::Result<Ran>,
) -> io::Result<Ran> {
    let end = Instant::now() + wait;
    loop {
        let ran = run()?;
        if !matches!(ran, Ran::Refused(_)) || Instant::now() >= end || reader.stopped() {
            return Ok(ran);
        }
        thread::sleep(Duration::from_secs(2).min(end.saturating_duration_since(Instant::now())));
    }
}

/// One of the host's slots, free again when it is dropped or the process
/// ends. It is unlocked, not only closed: a program another thread starts
/// has a copy of every open file until its exec, and the lock would last as
/// long as the last copy.
struct Slot(File);

impl Drop for Slot {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// One of the host's slots for a first stage, held until it is dropped
/// (also when the process is killed); None when none was free for `wait`.
fn take_slot(dir: &Path, wait: Duration, reader: &Reader) -> Option<Slot> {
    let end = Instant::now() + wait;
    loop {
        for n in 0..SLOTS {
            let path = dir.join(format!("mitcad-crash-gdb1.slot-{n}"));
            // Another user's file can be read and locked, not created again.
            // Read as well as append: Windows locks no file opened only for
            // appending.
            let slot = File::open(&path).or_else(|_| {
                OpenOptions::new()
                    .read(true)
                    .append(true)
                    .create(true)
                    .open(&path)
            });
            if let Ok(slot) = slot
                && slot.try_lock().is_ok()
            {
                return Some(Slot(slot));
            }
        }
        if Instant::now() >= end || reader.stopped() {
            return None;
        }
        thread::sleep(Duration::from_millis(500).min(wait));
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// The copy of a large program or library without its `.debug_*` sections,
/// in the run's folder: the first crash with it makes the copy, the others
/// wait for it. Err: there is none (why).
fn stripped_copy(program: &Path, markers: &Path, reader: &Reader) -> Result<PathBuf, String> {
    let meta = fs::metadata(program).map_err(|e| format!("cannot read the program: {e}"))?;
    // The program as it is now: one linked again meanwhile gets its own.
    let modified = meta
        .modified()
        .ok()
        .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let key = crate::fingerprint::digest(
        format!("{}\0{}\0{modified}", program.display(), meta.len()).as_bytes(),
    );
    let copy = markers.join(format!("{}-{}.nodebug", file_name(program), &key[..16]));
    let making = copy.with_extension("making");
    let end = Instant::now() + reader.within(COPY_WAIT);
    loop {
        if copy.exists() {
            return Ok(copy);
        }
        match OpenOptions::new()
            .read(true)
            .append(true)
            .create_new(true)
            .open(&making)
        {
            Ok(mut log) => {
                let part = copy.with_extension("part");
                let ran = make_copy(program, meta.len(), &part, &mut log, reader)
                    .map_err(|e| format!("the copy was not made: {e}"))?;
                if ran == Ran::Ended(Some(0)) && fs::rename(&part, &copy).is_ok() {
                    return Ok(copy);
                }
                let _ = fs::remove_file(&part);
                let why = ran.why().unwrap_or_else(|| "objcopy failed".to_owned());
                if matches!(ran, Ran::Refused(_) | Ran::Stopped) {
                    // Another host may have the room.
                    let _ = fs::remove_file(&making);
                } else {
                    let _ = writeln!(log, "failed: {why}");
                }
                return Err(format!("the copy was not made: {why}"));
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                let said = fs::read_to_string(&making).unwrap_or_default();
                if let Some((_, why)) = said.split_once("failed: ") {
                    return Err(format!("the copy was not made: {}", why.trim()));
                }
            }
            Err(e) => return Err(format!("the check's folder takes no copy: {e}")),
        }
        if Instant::now() >= end || reader.stopped() {
            return Err("the copy another crash makes was not ready in time".to_owned());
        }
        thread::sleep(Duration::from_millis(500));
    }
}

fn make_copy(
    program: &Path,
    size: u64,
    part: &Path,
    log: &mut File,
    reader: &Reader,
) -> io::Result<Ran> {
    let Some(_slot) = take_slot(&reader.tools.slots, reader.within(SLOT_WAIT), reader) else {
        return Ok(Ran::Refused(no_slot()));
    };
    let args = [
        "--strip-debug".to_owned(),
        program.to_string_lossy().into_owned(),
        part.to_string_lossy().into_owned(),
    ];
    // 887 MiB for a program of 2015 MiB.
    let mib = 256 + size / MIB / 2;
    let what = format!("objcopy-{}", file_name(program));
    light(&reader.tools.objcopy, &args, (mib, &what), log, reader)
}

fn no_slot() -> String {
    format!(
        "{SLOTS} others already ran on {} for {} s",
        host(),
        SLOT_WAIT.as_secs()
    )
}

/// Runs a large program's first stage: booked on a node; elsewhere, and
/// where nothing books, in a capped scope (a check's own machine leaves
/// its tests the memory for two).
fn light(
    program: &Path,
    args: &[String],
    (mib, what): (u64, &str),
    out: &mut File,
    reader: &Reader,
) -> io::Result<Ran> {
    match &reader.booking {
        Some(booking) if reader.place == Place::Node => {
            retried(reader.within(SLOT_WAIT), reader, || {
                booked(booking, (mib, what), program, args, out, reader)
            })
        }
        _ => capped(program, args, mib, out, reader.within(GDB_WAIT), reader),
    }
}

/// Reads `core` into `out` (its header written) and, for the first crash
/// of its kind, in full into `<prefix>.crash-full-<kind>.txt`. `files`: what
/// the dump says was mapped, the libraries among them. The dump may go when
/// this returns.
pub fn read(
    program: Option<&Path>,
    files: &[String],
    core: &Path,
    out: &mut File,
    prefix: &Path,
    reader: &Reader,
) -> io::Result<()> {
    let gdb = &reader.tools.gdb;
    let own_machine =
        reader.place != Place::Node && reader.booking.is_none() && reader.markers.is_none();
    if own_machine {
        // Nothing shares the machine's memory out here.
        let mut command = Command::new(gdb);
        command.args(gdb_args(program, None, core, false));
        let ran = wait_for(command, out, reader.within(GDB_WAIT), reader)?;
        return note(out, "gdb", &ran);
    }
    let objects = objects::loaded(program, files);
    let all = objects::weight_of(&objects);
    let whole = need(all.debug_info, all.symbols);
    let (large, rest): (Vec<&Object>, Vec<&Object>) = objects
        .iter()
        .partition(|object| object.weight.debug > COPY_DEBUG);
    let rest = objects::weight_of(rest);
    let what = format!(
        "gdb1-{}",
        program.map_or_else(|| "unknown".to_owned(), file_name)
    );
    if whole <= SMALL_CAP || large.is_empty() {
        let Some(_slot) = take_slot(&reader.tools.slots, reader.within(SLOT_WAIT), reader) else {
            return writeln!(out, "No backtrace: gdb was not run: {}.", no_slot());
        };
        let args = gdb_args(program, None, core, false);
        let ran = if whole <= SMALL_CAP {
            let limit = reader.within(GDB_WAIT);
            capped(gdb, &args, SMALL_CAP, out, limit, reader)?
        } else {
            light(gdb, &args, (whole, &what), out, reader)?
        };
        return note(out, "gdb", &ran);
    }
    let Some(program) = program else {
        return Ok(());
    };
    let copies = copies(program, &objects, &large, reader);
    let names: Vec<String> = large.iter().map(|object| file_name(&object.path)).collect();
    match &copies {
        Ok(_) => writeln!(
            out,
            "Every frame by its symbol's name, without lines and arguments in what gdb read from \
             copies without debug information: {}.\n",
            names.join(", ")
        )?,
        Err(why) => writeln!(
            out,
            "Names only and without unwind tables, so the stack may end early or be wrong ({why}).\n"
        )?,
    }
    let start = out.seek(SeekFrom::End(0))?;
    let ran = {
        let Some(_slot) = take_slot(&reader.tools.slots, reader.within(SLOT_WAIT), reader) else {
            return writeln!(out, "No backtrace: gdb was not run: {}.", no_slot());
        };
        let (args, debug_info) = match &copies {
            Ok(copies) => (
                gdb_args(Some(&copies.program), copies.tree.as_ref(), core, false),
                rest.debug_info,
            ),
            Err(_) => (gdb_args(Some(program), None, core, true), 0),
        };
        let mib = need(debug_info, all.symbols);
        light(gdb, &args, (mib, &what), out, reader)?
    };
    if let Ok(copies) = &copies {
        copies.name_the_files(out, start)?;
    }
    note(out, "gdb", &ran)?;
    let text = text_from(out, start)?;
    let said = if copies.is_err() || ran.why().is_some() {
        "not run: no whole backtrace by names to tell the crash's kind from".to_owned()
    } else if newer(program, core) || large.iter().any(|object| newer(&object.path, core)) {
        "not run: the program was linked again after the crash".to_owned()
    } else {
        match signature(&file_name(program), &text) {
            None => "not run: no named frame tells the crash's kind".to_owned(),
            Some(kind) => full(program, core, all, &kind, prefix, reader)?,
        }
    };
    writeln!(
        out,
        "\nThe full backtrace, with lines and arguments: {said}."
    )
}

/// What a large crash's first stage reads instead of the files themselves.
struct Copies {
    /// The program, or its copy.
    program: PathBuf,
    /// Where gdb finds the libraries, when one of them has a copy.
    tree: Option<Tree>,
    /// Each file and its copy.
    made: Vec<(PathBuf, PathBuf)>,
}

impl Copies {
    /// gdb's output in `out` from `start` on names the libraries by their
    /// places in the tree, which goes with this crash: by their own paths.
    fn name_the_files(&self, out: &mut File, start: u64) -> io::Result<()> {
        let mut text = text_from(out, start)?;
        if let Some(tree) = &self.tree {
            text = text.replace(&*tree.root().to_string_lossy(), "");
        }
        for (file, copy) in &self.made {
            text = text.replace(&*copy.to_string_lossy(), &file.to_string_lossy());
        }
        out.set_len(start)?;
        out.seek(SeekFrom::End(0))?;
        out.write_all(text.as_bytes())
    }
}

/// The copies of the `large` ones of a crash's `objects` in the check's
/// folder. Err: one is missing (why).
fn copies(
    program: &Path,
    objects: &[Object],
    large: &[&Object],
    reader: &Reader,
) -> Result<Copies, String> {
    let Some(markers) = &reader.markers else {
        return Err("no folder of the check's for the copy".to_owned());
    };
    let mut made = Vec::new();
    for object in large {
        let copy = stripped_copy(&object.path, markers, reader)?;
        made.push((object.path.clone(), copy));
    }
    let own = fs::canonicalize(program).unwrap_or_else(|_| program.to_owned());
    let copy_of_program = made.iter().find(|(file, _)| *file == own);
    let tree = if made.iter().any(|(file, _)| *file != own) {
        let root = markers.join(format!(
            "tree-{}-{}-{}",
            host().replace(char::is_whitespace, "-"),
            std::process::id(),
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        let files: Vec<PathBuf> = objects.iter().map(|object| object.path.clone()).collect();
        let tree = Tree::make(&root, &files, &made)
            .map_err(|e| format!("the folder of the libraries' copies was not made: {e}"))?;
        Some(tree)
    } else {
        None
    };
    Ok(Copies {
        program: copy_of_program.map_or_else(|| program.to_owned(), |(_, copy)| copy.clone()),
        tree,
        made,
    })
}

/// What `file` holds from `start` on (lossily: a frame may hold any byte).
fn text_from(file: &mut File, start: u64) -> io::Result<String> {
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(start))?;
    file.read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Whether the program is newer than its crash.
fn newer(program: &Path, core: &Path) -> bool {
    let modified = |path: &Path| fs::metadata(path).and_then(|m| m.modified()).ok();
    match (modified(program), modified(core)) {
        (Some(program), Some(core)) => program > core,
        _ => false,
    }
}

fn note(out: &mut File, name: &str, ran: &Ran) -> io::Result<()> {
    match ran {
        Ran::NotStarted(why) | Ran::Refused(why) => writeln!(out, "No backtrace: {why}."),
        _ => match ran.why() {
            Some(why) => writeln!(out, "\n{name} {why}."),
            None => Ok(()),
        },
    }
}

/// The full backtrace of a crash of the kind `kind`, unless another crash
/// of it has one: what the crash's file says of it.
fn full(
    program: &Path,
    core: &Path,
    weight: Weight,
    kind: &str,
    prefix: &Path,
    reader: &Reader,
) -> io::Result<String> {
    let Some(markers) = &reader.markers else {
        return Ok("not run: no folder of the check's to mark it in".to_owned());
    };
    // What needs no claim: the crash's next test may do better.
    match reader.place {
        Place::Library => {
            return Ok("not run inside a test's own time limit".to_owned());
        }
        Place::Node if reader.booking.is_none() => {
            return Ok("not run: nothing books its memory here".to_owned());
        }
        Place::Runner if FULL_READ_HERE.load(Ordering::SeqCst) => {
            return Ok("not run: the runner reads one a run".to_owned());
        }
        _ => {}
    }
    if let Some(left) = reader.left()
        && left < GDB_WAIT
    {
        return Ok("not run: too near the test's time limit".to_owned());
    }
    let room = core.parent().and_then(sys::disk_free);
    if reader.place == Place::Node && room.is_some_and(|room| room < DUMP_ROOM) {
        return Ok(format!(
            "not run: too little room for the next dumps on {}",
            host()
        ));
    }
    let mut name = prefix.as_os_str().to_owned();
    name.push(format!(".crash-full-{}.txt", &kind[kind.len() - 16..]));
    let path = PathBuf::from(name);
    let claim = match claim(markers, kind, &host(), &path, now()) {
        Claim::Taken(claim) => claim,
        Claim::Other(said) => return Ok(said),
    };
    let mut out = OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .open(&path)?;
    out.set_len(0)?;
    writeln!(
        out,
        "The full backtrace of every thread at a crash, read by gdb from its core dump on {}.\n\
         program: {}\n",
        host(),
        program.display()
    )?;
    let args = gdb_args(Some(program), None, core, false);
    let gdb = &reader.tools.gdb;
    let ran = match &reader.booking {
        Some(booking) => {
            let mib = need(weight.debug_info, weight.symbols);
            let what = format!(
                "gdb-{}#{}",
                file_name(program),
                (weight.debug_info / MIB).div_ceil(64) * 64
            );
            // On a node the wait holds only this test; the runner's holds
            // every test.
            let wait = match reader.place {
                Place::Node => {
                    let wait = reader.tools.full_wait;
                    reader
                        .left()
                        .map_or(wait, |left| left.saturating_sub(GDB_WAIT).min(wait))
                }
                _ => Duration::ZERO,
            };
            retried(wait, reader, || {
                booked(booking, (mib, &what), gdb, &args, &mut out, reader)
            })?
        }
        None => {
            let mut command = Command::new(gdb);
            command.args(&args);
            wait_for(command, &out, reader.within(GDB_WAIT), reader)?
        }
    };
    if reader.place == Place::Runner && !matches!(ran, Ran::Refused(_)) {
        FULL_READ_HERE.store(true, Ordering::SeqCst);
    }
    note(&mut out, "gdb", &ran)?;
    if let Some(why) = ran.why() {
        claim.failed(&why);
        if matches!(ran, Ran::Refused(_) | Ran::NotStarted(_)) {
            let _ = fs::remove_file(&path);
            return Ok(format!("{} on {}", why, host()));
        }
        return Ok(format!("{} (gdb {why} on {})", path.display(), host()));
    }
    if !text_from(&mut out, 0)?.contains("\n#0 ") {
        claim.failed("gdb printed no frame");
        return Ok(format!("{} (gdb printed no frame)", path.display()));
    }
    claim.done(&path);
    Ok(path.display().to_string())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Whose the full backtrace of a kind of crash is.
#[derive(Debug)]
enum Claim {
    /// This crash's.
    Taken(Mark),
    /// Another's, or nobody's any more (what the crash's file says).
    Other(String),
}

/// A try at the full backtrace, `<kind>.try-<n>` in the run's folder:
/// `running`, the time, the host and the file with tabs between them (a
/// host's name and a path may hold spaces), then `failed <why>`; the kind's
/// `<kind>.done` names the file once it is whole.
#[derive(Debug)]
struct Mark {
    path: PathBuf,
    done: PathBuf,
}

impl Mark {
    fn failed(&self, why: &str) {
        let _ = fs::write(&self.path, format!("failed {why}\n"));
    }

    fn done(&self, file: &Path) {
        let _ = fs::write(&self.done, format!("{}\n", file.display()));
    }
}

/// Claims the full backtrace of `kind`, read on `host`, for `file`. The
/// next try is free only after the one before failed or its host was lost:
/// crashes of one kind that come together do not read the same thing side
/// by side. A mark is made whole or not at all, also on a shared file
/// system (exclusive creation), and never waited for.
fn claim(markers: &Path, kind: &str, host: &str, file: &Path, now: u64) -> Claim {
    let done = markers.join(format!("{kind}.done"));
    if let Ok(said) = fs::read_to_string(&done) {
        return Claim::Other(match said.trim() {
            "" => "another test's of the same crash".to_owned(),
            file => format!("{file} (the same crash)"),
        });
    }
    for n in 1..=TRIES {
        let path = markers.join(format!("{kind}.try-{n}"));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut mark) => {
                let _ = writeln!(mark, "running\t{now}\t{host}\t{}", file.display());
                return Claim::Taken(Mark { path, done });
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                let said = fs::read_to_string(&path).unwrap_or_default();
                if said.starts_with("failed") {
                    continue;
                }
                let mut words = said.trim().splitn(4, '\t').skip(1);
                // Not written yet: made this moment.
                let since = words.next().and_then(|s| s.parse().ok()).unwrap_or(now);
                if now.saturating_sub(since) > CLAIM_AGE {
                    continue;
                }
                return Claim::Other(match (words.next(), words.next()) {
                    (Some(host), Some(file)) => {
                        format!("{file} (the same crash, being read on {host})")
                    }
                    _ => "another test's of the same crash, being read".to_owned(),
                });
            }
            Err(e) => {
                return Claim::Other(format!("not run: the check's folder takes no mark: {e}"));
            }
        }
    }
    Claim::Other(format!("not run: {TRIES} tries of this crash failed"))
}

/// A frame of gdb's: its function (`?` when it has no name) and the file
/// it is in, a library's or a source file, when gdb names one.
fn frame(line: &str) -> Option<(String, Option<String>)> {
    let rest = line.strip_prefix('#')?;
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    let mut rest = rest.trim_start();
    if rest.starts_with("0x") {
        rest = rest.split_once(" in ")?.1;
    }
    if rest.starts_with("<signal handler called>") {
        return Some(("<signal handler called>".to_owned(), None));
    }
    let place = [") from ", ") at "]
        .iter()
        .filter_map(|sep| rest.rfind(sep).map(|at| (at + 1, at + sep.len())))
        .max();
    let (call, file) = match place {
        Some((end, file)) => (&rest[..end], Some(rest[file..].trim().to_owned())),
        None => (rest.trim_end(), None),
    };
    // A symbol's name holds its parameters' types: `f(int) ()`.
    let name = match call.strip_suffix(" ()") {
        Some(name) => name,
        None => call.split_once(" (").map_or(call, |(name, _)| name),
    };
    let name = if name.is_empty() || name.bytes().all(|b| b == b'?') {
        "?"
    } else {
        name.strip_prefix("__GI_").unwrap_or(name)
    };
    Some((name.to_owned(), file))
}

/// The kind of a crash, `<program>-<16 hex digits>`: of the crashing
/// thread's (gdb's thread 1) first frames, after the crash handler's and
/// the signal's own (`HANDLER_WORDS`), up to and including MitCad's first
/// one, at most five, as the check script tells crashes apart. By name, so
/// the same on every host and in every run. None when no frame in it has a
/// name: a guess would hide one crash behind another.
fn signature(program: &str, text: &str) -> Option<String> {
    let thread = text
        .split_inclusive('\n')
        .skip_while(|line| !line.starts_with("Thread 1 "))
        .skip(1)
        .take_while(|line| !line.starts_with("Thread "));
    let mut frames: Vec<String> = Vec::new();
    for (name, file) in thread.filter_map(frame) {
        let library = file
            .as_deref()
            .and_then(|f| f.rsplit('/').next())
            .unwrap_or_default();
        if frames.is_empty() && is_handler(&name, library) {
            continue;
        }
        let own =
            file.is_none() || library.starts_with("mitcad") || library.starts_with("libmitcad");
        if name == "?" {
            // The stack is lost where not even a library is known.
            if library.is_empty() {
                break;
            }
            frames.push(format!("? in {library}"));
        } else {
            frames.push(name);
            if own {
                break;
            }
        }
        if frames.len() == 5 {
            break;
        }
    }
    if frames.iter().all(|frame| frame.starts_with("? in ")) {
        return None;
    }
    let key = crate::fingerprint::digest(format!("{program}\n{}", frames.join("\n")).as_bytes());
    let program: String = program
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    Some(format!("{program}-{}", &key[..16]))
}

fn is_handler(name: &str, library: &str) -> bool {
    if name == "<signal handler called>" {
        return true;
    }
    if name == "?" {
        return HANDLER_LIBRARIES.contains(&library);
    }
    HANDLER_WORDS
        .iter()
        .any(|(_, word)| match word.strip_prefix('=') {
            Some(whole) => name == whole,
            None => name.contains(word),
        })
}

// Not on Windows: gdb reads crashes on Linux alone, and the stand-ins are
// shell scripts.
#[cfg(all(test, unix))]
#[path = "backtrace_tests.rs"]
mod tests;
