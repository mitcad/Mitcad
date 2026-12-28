// SPDX-License-Identifier: MIT
//! Saves on a network share while another program holds the design
//! (mitcad#4218), on the real file system: a design opened from a share
//! (`\\server\share\...`, which Qt hands over as `//server/share/...`) is
//! saved, saved again and saved as another name while a stand-in for a sync
//! client reads the file it just wrote; a save held for longer than its
//! patience names the step that failed.
//!
//! On Windows the design's folder is reached through the drive's loopback
//! share (`//localhost/C$/...`), so the steps go through the SMB server and
//! its sharing rules, and the stand-in opens the file letting others only
//! read it (as a reading program does): the write check and the rename wait
//! for it. `MITCAD_TEST_SHARE_DIR` names another writable folder on a share
//! (a NAS's, one a sync client watches) where the tests make folders of
//! their own; `local` there keeps them in the local temporary folder (a
//! Windows machine without the loopback share). Elsewhere the folder is
//! the local temporary one: a rename there does not wait for an open file,
//! so the same steps simply succeed.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use super::*;
use crate::test_support::block;

/// A folder of the test's own, with the path the application gives the
/// model for it (Qt's: '/' as the separator, also on Windows).
struct SharePlace {
    /// The folder as this process reaches it locally (removed at the end).
    local: PathBuf,
    /// The folder as the application names it: on Windows through a share.
    qt: String,
}

impl SharePlace {
    fn new(name: &str) -> Self {
        let chosen = std::env::var("MITCAD_TEST_SHARE_DIR").unwrap_or_default();
        if !chosen.is_empty() && chosen != "local" {
            let local = Path::new(&chosen).join(format!("mitcad-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&local);
            std::fs::create_dir_all(&local).unwrap_or_else(|e| {
                panic!(
                    "MITCAD_TEST_SHARE_DIR: cannot create {}: {e}",
                    local.display()
                )
            });
            let qt = qt_form(&local);
            return Self { local, qt };
        }
        let local = crate::testing::unique_temp_dir(name);
        let qt = match loopback_share(&local) {
            Some(share) if chosen != "local" => {
                assert!(
                    std::fs::metadata(&share).is_ok_and(|m| m.is_dir()),
                    "the folder {} cannot be reached through the drive's loopback share {share}: \
                     set MITCAD_TEST_SHARE_DIR to a writable folder on a share, or to `local` for \
                     the local temporary folder",
                    local.display()
                );
                share
            }
            _ => qt_form(&local),
        };
        Self { local, qt }
    }

    /// The application's path of `file` in the folder.
    fn path(&self, file: &str) -> PathBuf {
        PathBuf::from(format!("{}/{file}", self.qt))
    }

    /// The names in the folder, sorted.
    fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.local)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for SharePlace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.local);
    }
}

/// `path` as Qt writes it: '/' as the separator on Windows too.
fn qt_form(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.into_owned()
    }
}

/// On Windows the drive's loopback share of a folder `C:\...` as Qt names
/// it: `//localhost/C$/...`. None elsewhere and for another kind of path.
fn loopback_share(local: &Path) -> Option<String> {
    if !cfg!(windows) {
        return None;
    }
    let text = local.to_str()?;
    let mut chars = text.chars();
    let drive = chars.next().filter(char::is_ascii_alphabetic)?;
    if chars.next() != Some(':') || !matches!(chars.next(), Some('\\' | '/')) {
        return None;
    }
    Some(format!(
        "//localhost/{drive}$/{}",
        text[3..].replace('\\', "/")
    ))
}

/// Another program reading a file ([`hold`]).
struct Holder {
    /// Dropped, it ends the hold before its time.
    end: mpsc::Sender<()>,
    thread: std::thread::JoinHandle<()>,
}

impl Holder {
    /// Waits until the file is closed again, after the step it was held
    /// for: on Windows, where the step waits for the file, when the hold's
    /// time is over; elsewhere nothing waits for it, and the hold ends here.
    fn finish(self) {
        if !cfg!(windows) {
            drop(self.end);
        }
        self.thread.join().unwrap();
    }
}

/// Opens `path` as a sync client or a virus scanner reading it does, for
/// `time`, on a thread of its own; returns once the file is open. On
/// Windows others may only read it meanwhile: no write, rename or delete.
fn hold(path: &Path, time: Duration) -> Holder {
    let (opened, open) = mpsc::channel();
    let (end, ended) = mpsc::channel::<()>();
    let path = path.to_path_buf();
    let thread = std::thread::spawn(move || {
        let mut options = std::fs::OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // FILE_SHARE_READ alone.
            options.share_mode(0x1);
        }
        let file = options
            .open(&path)
            .unwrap_or_else(|e| panic!("the holder cannot open {}: {e}", path.display()));
        opened.send(()).unwrap();
        let _ = ended.recv_timeout(time);
        drop(file);
    });
    open.recv().expect("the holder did not open the design");
    Holder { end, thread }
}

/// The real file system with a shorter patience, so that a step held for
/// good gives up within the test.
struct ShortPatience(Duration);

impl project::WriteSteps for ShortPatience {
    fn open_existing(&self, path: &Path) -> io::Result<()> {
        project::WriteSteps::open_existing(&project::FileSystem, path)
    }

    fn create_new(&self, path: &Path) -> io::Result<std::fs::File> {
        project::WriteSteps::create_new(&project::FileSystem, path)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        project::WriteSteps::rename(&project::FileSystem, from, to)
    }

    fn patience(&self) -> Duration {
        self.0
    }
}

/// A step another program held waits for it on Windows: at least
/// `at_least` passed since `start` before it was done.
fn assert_waited(start: Instant, at_least: Duration, what: &str) {
    if cfg!(windows) {
        let took = start.elapsed();
        assert!(
            took >= at_least,
            "{what} took {took:?}: it did not wait while another program held the file"
        );
    }
}

#[test]
fn save_and_save_as_on_a_share_wait_while_another_program_reads_the_design() {
    let place = SharePlace::new("share-save");
    let mut doc = block().doc;
    let design = place.path("design.mitcad");
    let stamp = SaveStamp::now();

    // The design written through the share.
    let text = doc.save_file(&design, FileFormat::Auto).unwrap();
    assert_eq!(std::fs::read_to_string(&design).unwrap(), text);

    // Save right after: the stand-in reads the file the save just wrote.
    let holder = hold(&design, Duration::from_millis(1500));
    let start = Instant::now();
    let text = doc
        .save_file_stamped(&design, FileFormat::Auto, &stamp)
        .unwrap();
    assert_waited(start, Duration::from_millis(1000), "the Save");
    holder.finish();
    assert_eq!(std::fs::read_to_string(&design).unwrap(), text);

    // Save As over the same name, held the same way.
    let holder = hold(&design, Duration::from_millis(1500));
    let start = Instant::now();
    let text = doc
        .save_file_as_previewed(&design, &design, FileFormat::Auto, &stamp, None)
        .unwrap();
    assert_waited(
        start,
        Duration::from_millis(1000),
        "the Save As over the same name",
    );
    holder.finish();
    assert_eq!(std::fs::read_to_string(&design).unwrap(), text);

    // Save As another name, then Save of that one while it is read.
    let other = place.path("other.mitcad");
    let text = doc
        .save_file_as_previewed(&design, &other, FileFormat::Auto, &stamp, None)
        .unwrap();
    assert_eq!(std::fs::read_to_string(&other).unwrap(), text);
    let holder = hold(&other, Duration::from_millis(1500));
    let start = Instant::now();
    let text = doc
        .save_file_stamped(&other, FileFormat::Auto, &stamp)
        .unwrap();
    assert_waited(
        start,
        Duration::from_millis(1000),
        "the Save of the new name",
    );
    holder.finish();
    assert_eq!(std::fs::read_to_string(&other).unwrap(), text);

    // Whole files only: no temporary file left beside them.
    assert_eq!(place.files(), ["design.mitcad", "other.mitcad"]);
}

#[test]
fn a_save_held_too_long_on_a_share_names_its_step_and_leaves_the_design_whole() {
    let place = SharePlace::new("share-held");
    let doc = block().doc;
    let design = place.path("design.mitcad");
    let text = doc.save_file(&design, FileFormat::Auto).unwrap();

    // The path the error names: the system's own separators.
    let qt = design.to_string_lossy().into_owned();
    let native = if cfg!(windows) {
        qt.replace('/', "\\")
    } else {
        qt.clone()
    };
    assert_eq!(shown_path(&design), native);

    // Held for longer than the steps' patience.
    let steps = ShortPatience(Duration::from_millis(300));
    let holder = hold(&design, Duration::from_millis(3000));
    let checked = project::check_writable_with(&design, &steps);
    let written = project::write_atomically_with(&design, b"new", &AtomicU64::new(0), &steps);
    if cfg!(windows) {
        let checked = checked.unwrap_err().to_string();
        assert!(
            checked.starts_with("could not open it for writing: ")
                && checked.contains("for more than 1 seconds"),
            "{checked}"
        );
        let written = written.unwrap_err().to_string();
        assert!(
            written.starts_with("could not replace it with the temporary file written beside it: ")
                && written.contains("for more than 1 seconds"),
            "{written}"
        );
        // Whole or not at all: the design as the first save wrote it.
        assert_eq!(std::fs::read_to_string(&design).unwrap(), text);
    } else {
        // A rename here does not wait for an open file.
        checked.unwrap();
        written.unwrap();
        assert_eq!(std::fs::read(&design).unwrap(), b"new");
    }
    holder.finish();
    assert_eq!(place.files(), ["design.mitcad"]);
}
