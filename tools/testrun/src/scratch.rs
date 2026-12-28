// SPDX-License-Identifier: MIT
//! Each test's own temporary folder, and the sweep of what tests left in a
//! node's temporary folder (mitcad#4615, README.md "Temporary folders").
//!
//! The nodes' `/tmp` is a tmpfs: what a test leaves there stays in the
//! node's memory until the node restarts. On 13.12.2026 each node held
//! 70 000+ such entries (`Mitcad-*` of Qt's temporary folders,
//! `mitcad-print-export-*` and others of the crates' tests), 1.0 to 2.1 GiB
//! each, so that no node had the memory the corpus step asks for.
//!
//! - **A folder per test** (`Scratch`): the node's side of a test
//!   (`remote::node_exec`) and, on Linux, the runner for a test it starts
//!   on its own machine make a folder of the test's own in their temporary
//!   folder (`mitcad-test-<pid>-<seq>`, mode 0700), give it to the test as
//!   `TMPDIR`, `TMP` and `TEMP`, and remove it when the test has ended,
//!   however it ended: passed, failed, stopped for its timeout or crashed
//!   (the guard's `Drop`). What the test made in its temporary folder goes
//!   with it.
//! - **The sweep** (`sweep_if_due`): what is left anyway (a node's side
//!   killed before it could remove its folder, a test that writes to `/tmp`
//!   by its literal path, entries older than this change) is removed by
//!   the node's side of a test, at most once an hour per node, in the
//!   background beside its test: the entries named `Mitcad-*` or
//!   `mitcad-*` in the node's temporary folder, of this user, older than 6
//!   hours, that no running process holds (its working folder, an open file
//!   or its program beneath it, `/proc`) and whose owner, for a folder of
//!   this module, no longer runs. The compile gate's state folder
//!   (`mitcad-compile-gate-*`) is never swept.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The start of a test's own temporary folder's name.
pub const PREFIX: &str = "mitcad-test-";
/// How old an entry must be before the sweep removes it.
pub const SWEEP_AGE: Duration = Duration::from_secs(6 * 3600);
/// How often a node is swept at most.
pub const SWEEP_EVERY: Duration = Duration::from_secs(3600);
/// The sweep's stamp in the temporary folder: the time of the last sweep
/// that finished (seconds since the epoch), and its lock. Its name starts
/// with a point, so the sweep never takes it for an entry of a test.
pub const STAMP: &str = ".mitcad-testrun-sweep";
/// Entries the sweep keeps whatever their age: state of the cluster's own
/// tools that outlives a test.
const NEVER_SWEPT: &[&str] = &["mitcad-compile-gate"];

/// A test's own temporary folder, removed with everything in it when the
/// guard is dropped.
#[derive(Debug)]
pub struct Scratch {
    path: PathBuf,
}

impl Scratch {
    /// Makes the folder `mitcad-test-<this process>-<seq>` in `base` (a
    /// number appended where such a folder is there already).
    pub fn make(base: &Path, seq: u64) -> io::Result<Scratch> {
        let stem = format!("{PREFIX}{}-{seq}", std::process::id());
        let mut last = None;
        for n in 0..100 {
            let name = if n == 0 {
                stem.clone()
            } else {
                format!("{stem}-{n}")
            };
            let path = base.join(name);
            match private_dir(&path) {
                Ok(()) => return Ok(Scratch { path }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => last = Some(e),
                Err(e) => return Err(e),
            }
        }
        Err(last.unwrap_or_else(|| io::Error::other("no free name")))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The variables that point a test's temporary files into the folder.
    pub fn vars(&self) -> Vec<(String, String)> {
        let path = self.path.to_string_lossy().into_owned();
        ["TMPDIR", "TMP", "TEMP"]
            .iter()
            .map(|name| ((*name).to_owned(), path.clone()))
            .collect()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = remove_tree(&self.path);
    }
}

/// A folder only this user may enter.
fn private_dir(path: &Path) -> io::Result<()> {
    // Changed only on Unix (its mode); elsewhere the builder is used as made.
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

/// A test's own temporary folder for a test the runner starts on its own
/// machine (Linux, as the nodes; elsewhere none: the test keeps the
/// runner's temporary folder). None when it cannot be made: the test then
/// runs with the runner's.
pub fn for_a_test_here(seq: u64) -> Option<Scratch> {
    if cfg!(target_os = "linux") {
        Scratch::make(&std::env::temp_dir(), seq).ok()
    } else {
        None
    }
}

/// Removes a file or a folder with everything in it; a folder a test made
/// read-only is made writable first. Symbolic links are removed, never
/// followed.
pub fn remove_tree(path: &Path) -> io::Result<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if !meta.is_dir() {
        return fs::remove_file(path);
    }
    match fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => {
            open_up(path);
            fs::remove_dir_all(path)
        }
    }
}

/// Gives this user write access to the folders beneath `dir` (not through
/// symbolic links), so that their entries can be removed.
fn open_up(dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let Ok(meta) = fs::symlink_metadata(dir) else {
            return;
        };
        if !meta.is_dir() {
            return;
        }
        let mut permissions = meta.permissions();
        permissions.set_mode(permissions.mode() | 0o700);
        let _ = fs::set_permissions(dir, permissions);
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                open_up(&entry.path());
            }
        }
    }
    #[cfg(not(unix))]
    let _ = dir;
}

/// The process that made a folder of this module, from its name
/// (`mitcad-test-<pid>-<seq>`).
pub fn owner_pid(name: &str) -> Option<u32> {
    let rest = name.strip_prefix(PREFIX)?;
    rest.split('-').next()?.parse().ok()
}

/// What the sweep knows of an entry of the temporary folder.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    /// How long since it was last modified; None when it cannot be told
    /// (or it is newer than now).
    pub age: Option<Duration>,
    /// Owned by this user.
    pub mine: bool,
    /// A running process holds it (`holders`).
    pub held: bool,
}

/// Whether the sweep removes an entry: a test's entry (`Mitcad-*`,
/// `mitcad-*`, not the compile gate's), this user's, at least `age` old,
/// held by no running process and, for a folder of this module, its owner
/// no longer running (`alive`).
pub fn removable(entry: &Entry, age: Duration, alive: &dyn Fn(u32) -> bool) -> bool {
    let name = entry.name.as_str();
    if !(name.starts_with("Mitcad-") || name.starts_with("mitcad-")) {
        return false;
    }
    if NEVER_SWEPT.iter().any(|keep| name.starts_with(keep)) {
        return false;
    }
    if !entry.mine || entry.held {
        return false;
    }
    if owner_pid(name).is_some_and(alive) {
        return false;
    }
    entry.age.is_some_and(|a| a >= age)
}

/// The paths beneath `under` that running processes hold: their working
/// folders, open files and programs (`/proc/<pid>/cwd`, `fd/*`, `exe`).
/// Empty where there is no `/proc`.
pub fn holders(under: &Path) -> Vec<PathBuf> {
    let mut held = Vec::new();
    let Ok(processes) = fs::read_dir("/proc") else {
        return held;
    };
    let mut take = |link: PathBuf| {
        if let Ok(target) = fs::read_link(link)
            && target.starts_with(under)
        {
            held.push(target);
        }
    };
    for process in processes.flatten() {
        let name = process.file_name();
        if !name.to_string_lossy().bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let dir = process.path();
        take(dir.join("cwd"));
        take(dir.join("exe"));
        if let Ok(fds) = fs::read_dir(dir.join("fd")) {
            for fd in fds.flatten() {
                take(fd.path());
            }
        }
    }
    held
}

/// Whether the process `pid` still runs (Linux: its `/proc` entry is
/// there and it is a program of this project).
pub fn running(pid: u32) -> bool {
    match fs::read_to_string(format!("/proc/{pid}/comm")) {
        Ok(comm) => comm.trim().to_ascii_lowercase().starts_with("mitcad"),
        Err(_) => false,
    }
}

/// The user that owns the entries this process makes (Unix), None
/// elsewhere.
fn my_uid() -> Option<u32> {
    #[cfg(unix)]
    {
        // SAFETY: geteuid has no preconditions and cannot fail.
        Some(unsafe { libc::geteuid() })
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// Whether the entry's metadata says this user owns it.
fn owned_by_me(meta: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        my_uid() == Some(meta.uid())
    }
    #[cfg(not(unix))]
    {
        let _ = (meta, my_uid());
        false
    }
}

/// Sweeps `dir` once: removes each entry `removable` takes, with `held`
/// the paths running processes hold (`holders`) and `alive` whether a
/// folder's owner runs. The names removed.
pub fn sweep(
    dir: &Path,
    age: Duration,
    now: SystemTime,
    held: &[PathBuf],
    alive: &dyn Fn(u32) -> bool,
) -> Vec<String> {
    let mut removed = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return removed;
    };
    for item in entries.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        if !(name.starts_with("Mitcad-") || name.starts_with("mitcad-")) {
            continue;
        }
        let path = item.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let entry = Entry {
            age: meta
                .modified()
                .ok()
                .and_then(|m| now.duration_since(m).ok()),
            mine: owned_by_me(&meta),
            held: held.iter().any(|h| h.starts_with(&path)),
            name,
        };
        if removable(&entry, age, alive) && remove_tree(&path).is_ok() {
            removed.push(entry.name);
        }
    }
    removed
}

/// Whether a sweep is due by the stamp's text (the time of the last sweep
/// that finished, seconds since the epoch): none, unreadable, or at least
/// `every` ago.
pub fn due(stamp: &str, now: SystemTime, every: Duration) -> bool {
    let Ok(last) = stamp.trim().parse::<u64>() else {
        return true;
    };
    let now = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    now.saturating_sub(last) >= every.as_secs()
}

/// Sweeps the temporary folder `dir` when it is due (`SWEEP_EVERY` since
/// the last sweep that finished, `STAMP`) and no other process sweeps it
/// now (the stamp's lock); the number of entries removed, None when it was
/// not due, taken or not possible here (Linux only). A sweep cut short (its
/// process ended) is done again by the next one.
pub fn sweep_if_due(dir: &Path) -> Option<usize> {
    #[cfg(target_os = "linux")]
    {
        use std::io::{Read, Seek, Write};
        use std::os::unix::io::AsRawFd;
        let stamp = dir.join(STAMP);
        if let Ok(text) = fs::read_to_string(&stamp)
            && !due(&text, SystemTime::now(), SWEEP_EVERY)
        {
            return None;
        }
        let mut file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&stamp)
            .ok()?;
        // SAFETY: the descriptor is the open file's own; flock only locks it.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return None;
        }
        let mut text = String::new();
        let _ = file.read_to_string(&mut text);
        if !due(&text, SystemTime::now(), SWEEP_EVERY) {
            return None;
        }
        let base = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_owned());
        let held = holders(&base);
        let removed = sweep(&base, SWEEP_AGE, SystemTime::now(), &held, &running);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let _ = file.set_len(0);
        let _ = file.rewind();
        let _ = writeln!(file, "{now}");
        Some(removed.len())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = dir;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("testrun-scratch-{name}-{}", std::process::id()));
        let _ = remove_tree(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_tests_folder_goes_with_what_it_holds() {
        let base = fresh("goes");
        let path = {
            let scratch = Scratch::make(&base, 7).unwrap();
            let path = scratch.path().to_owned();
            assert!(path.is_dir());
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            assert_eq!(name, format!("mitcad-test-{}-7", std::process::id()));
            assert_eq!(owner_pid(&name), Some(std::process::id()));
            let vars = scratch.vars();
            let names: Vec<&str> = vars.iter().map(|(k, _)| k.as_str()).collect();
            assert_eq!(names, ["TMPDIR", "TMP", "TEMP"]);
            assert!(vars.iter().all(|(_, v)| Path::new(v) == path));
            // What a test leaves: a folder of Qt's, a file, a read-only
            // folder with a file in it.
            fs::create_dir_all(path.join("Mitcad-abc/deep")).unwrap();
            fs::write(path.join("Mitcad-abc/deep/file"), "x").unwrap();
            fs::create_dir(path.join("locked")).unwrap();
            fs::write(path.join("locked/file"), "x").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(path.join("locked"), fs::Permissions::from_mode(0o500))
                    .unwrap();
            }
            // A second folder of the same number gets a name of its own.
            let again = Scratch::make(&base, 7).unwrap();
            assert_ne!(again.path(), path);
            path
        };
        assert!(!path.exists(), "{}", path.display());
        assert_eq!(fs::read_dir(&base).unwrap().count(), 0);
        let _ = remove_tree(&base);
    }

    #[test]
    fn the_sweep_takes_only_old_unheld_entries_of_tests() {
        let hour = Duration::from_secs(3600);
        let old = Some(7 * hour);
        let entry = |name: &str, age: Option<Duration>, mine: bool, held: bool| Entry {
            name: name.to_owned(),
            age,
            mine,
            held,
        };
        let none_run = |_: u32| false;
        let all_run = |_: u32| true;
        let six = SWEEP_AGE;
        assert!(removable(
            &entry("Mitcad-aBc123", old, true, false),
            six,
            &none_run
        ));
        assert!(removable(
            &entry("mitcad-print-export-1-2", old, true, false),
            six,
            &none_run
        ));
        // Young, another user's, held, or not a test's: kept.
        assert!(!removable(
            &entry("Mitcad-aBc123", Some(hour), true, false),
            six,
            &none_run
        ));
        assert!(!removable(
            &entry("Mitcad-aBc123", None, true, false),
            six,
            &none_run
        ));
        assert!(!removable(
            &entry("Mitcad-aBc123", old, false, false),
            six,
            &none_run
        ));
        assert!(!removable(
            &entry("Mitcad-aBc123", old, true, true),
            six,
            &none_run
        ));
        assert!(!removable(
            &entry("other-tool", old, true, false),
            six,
            &none_run
        ));
        assert!(!removable(&entry(STAMP, old, true, false), six, &none_run));
        assert!(!removable(
            &entry("mitcad-compile-gate-1002", old, true, false),
            six,
            &none_run
        ));
        // A test's own folder: kept while its owner runs.
        assert!(!removable(
            &entry("mitcad-test-42-3", old, true, false),
            six,
            &all_run
        ));
        assert!(removable(
            &entry("mitcad-test-42-3", old, true, false),
            six,
            &none_run
        ));
        // Mitcad-* entries name no owner.
        assert!(removable(
            &entry("Mitcad-42-3", old, true, false),
            six,
            &all_run
        ));
    }

    #[test]
    fn a_sweep_is_due_once_an_hour() {
        let now = UNIX_EPOCH + Duration::from_secs(100_000);
        assert!(due("", now, SWEEP_EVERY));
        assert!(due("garbage", now, SWEEP_EVERY));
        assert!(due("96400\n", now, SWEEP_EVERY));
        assert!(!due("96401\n", now, SWEEP_EVERY));
        assert!(!due("99999", now, SWEEP_EVERY));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_sweep_removes_what_finished_tests_left() {
        // Written from a process of its own: a child another test starts
        // while this process has a file open for writing holds a copy of it
        // for a moment, and the sweep keeps what a process holds
        // (mitcad#7040).
        use crate::test_program::write_file;
        let dir = fresh("sweep");
        let make = |name: &str| {
            let path = dir.join(name);
            fs::create_dir_all(path.join("inner")).unwrap();
            write_file(&path.join("inner/file"), "x");
            path
        };
        let left = make("Mitcad-left1");
        let export = make("mitcad-print-export-9-1");
        let dead = make("mitcad-test-4000000000-1");
        let own = make(&format!("mitcad-test-{}-1", std::process::id()));
        let held = make("mitcad-held-1");
        let gate = make("mitcad-compile-gate-1002");
        let other = make("other-tool-1");
        let file = dir.join("mitcad-ui.log.abc");
        write_file(&file, "x");
        // A process of this test holds a file in one of them.
        let open = fs::File::open(held.join("inner/file")).unwrap();
        // Seven hours on: everything is old.
        let later = SystemTime::now() + Duration::from_secs(7 * 3600);
        let base = fs::canonicalize(&dir).unwrap();
        let holding = holders(&base);
        let own_pid = std::process::id();
        let alive = move |pid: u32| pid == own_pid;
        let mut removed = sweep(&base, SWEEP_AGE, later, &holding, &alive);
        removed.sort();
        assert_eq!(
            removed,
            [
                "Mitcad-left1",
                "mitcad-print-export-9-1",
                "mitcad-test-4000000000-1",
                "mitcad-ui.log.abc"
            ],
            "held: {holding:?}"
        );
        for gone in [&left, &export, &dead, &file] {
            assert!(!gone.exists(), "{}", gone.display());
        }
        for kept in [&own, &held, &gate, &other] {
            assert!(kept.exists(), "{}", kept.display());
        }
        // Now: nothing is old enough.
        assert!(sweep(&base, SWEEP_AGE, SystemTime::now(), &[], &|_| false).is_empty());

        // The stamp: a sweep that finished an hour ago is not repeated.
        let stamp = dir.join(STAMP);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        fs::write(&stamp, format!("{now}\n")).unwrap();
        assert_eq!(sweep_if_due(&dir), None);
        fs::write(&stamp, "0\n").unwrap();
        // Due: the young entries stay, the stamp is renewed.
        assert_eq!(sweep_if_due(&dir), Some(0));
        let text = fs::read_to_string(&stamp).unwrap();
        assert!(!due(&text, SystemTime::now(), SWEEP_EVERY), "{text}");
        assert!(stamp.exists() && own.exists() && held.exists());
        drop(open);
        let _ = remove_tree(&dir);
    }
}
