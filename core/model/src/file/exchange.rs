// SPDX-License-Identifier: MIT
//! Replacing or removing a file only while it is still the one that was
//! looked at (mitcad#6889): an update of a MitCad Cloud project compares a
//! design's file with the version it recorded and then puts a newer one in
//! its place, while a window may save the same design.
//!
//! Every [`write_atomically`](super::write_atomically) of this process
//! notes its file here from before it writes the temporary file until the
//! file is replaced. A [`FileExchange`] watches its file from before it is
//! read, and neither replaces nor removes it once a write of it is under
//! way or done: the writer's content is the file then. Nobody waits for
//! more than one rename: the note is taken for a moment, never while a file
//! is read or written.
//!
//! Writes of other processes, and those that do not go through
//! `write_atomically`, are seen only until the file is read.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::project::{
    FileSystem, SHARE_PATIENCE, folder_of, is_transient_lock, retrying, write_whole,
};

/// A file somebody writes or watches.
struct Noted {
    id: u64,
    place: PathBuf,
    /// Of a watched file: a write of it is under way or done.
    written: bool,
}

struct Notes {
    next: u64,
    writes: Vec<Noted>,
    watched: Vec<Noted>,
}

static NOTES: Mutex<Notes> = Mutex::new(Notes {
    next: 0,
    writes: Vec::new(),
    watched: Vec::new(),
});

fn notes() -> MutexGuard<'static, Notes> {
    NOTES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The same for every way to name a file: its folder resolved, its name
/// without regard to case (on a disk that tells case apart, two files that
/// differ only in it count as one, which at most leaves one unreplaced).
fn place_of(path: &Path) -> PathBuf {
    let folder = folder_of(path);
    let folder = fs::canonicalize(folder)
        .or_else(|_| std::path::absolute(folder))
        .unwrap_or_else(|_| folder.to_path_buf());
    match path.file_name() {
        Some(name) => folder.join(name.to_string_lossy().to_lowercase()),
        None => folder,
    }
}

/// A write of a file, noted until this is dropped.
pub(super) struct WriteUnderWay(u64);

impl WriteUnderWay {
    /// Notes a write of `path`, whose folder exists, before it begins.
    pub(super) fn begin(path: &Path) -> Self {
        let place = place_of(path);
        let mut notes = notes();
        let id = notes.next;
        notes.next += 1;
        for watched in &mut notes.watched {
            watched.written |= watched.place == place;
        }
        notes.writes.push(Noted {
            id,
            place,
            written: false,
        });
        Self(id)
    }
}

impl Drop for WriteUnderWay {
    fn drop(&mut self) {
        notes().writes.retain(|write| write.id != self.0);
    }
}

/// A file looked at to be replaced or removed, as long as nobody writes it
/// meanwhile. Dropped without either, it leaves the file as it is.
pub struct FileExchange {
    path: PathBuf,
    id: u64,
    current: Option<Vec<u8>>,
}

impl FileExchange {
    /// Watches `path` from now on and reads it.
    pub fn begin(path: &Path) -> io::Result<Self> {
        let place = place_of(path);
        let id = {
            let mut notes = notes();
            let id = notes.next;
            notes.next += 1;
            let written = notes.writes.iter().any(|write| write.place == place);
            notes.watched.push(Noted { id, place, written });
            id
        };
        // From here on dropping it ends the watch.
        let mut exchange = Self {
            path: path.to_path_buf(),
            id,
            current: None,
        };
        exchange.current = match retrying(|| fs::read(path), is_transient_lock, SHARE_PATIENCE) {
            Ok(data) => Some(data),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };
        Ok(exchange)
    }

    /// The file's content as it was read (None: there was no file).
    pub fn current(&self) -> Option<&[u8]> {
        self.current.as_deref()
    }

    /// Puts `data` in the file's place, whole or not at all as
    /// [`write_atomically`](super::write_atomically) does. False: the file
    /// was written since it was looked at, or is being written; it stays.
    pub fn replace(self, data: &[u8]) -> io::Result<bool> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        fs::create_dir_all(folder_of(&self.path))?;
        write_whole(&self.path, data, &NEXT, &FileSystem, &mut |from, to| {
            self.unless_written(|| fs::rename(from, to))
        })
    }

    /// Removes the file; one that is not there is removed already. False:
    /// it was written since it was looked at, or is being written; it stays.
    pub fn remove(self) -> io::Result<bool> {
        self.unless_written(|| match fs::remove_file(&self.path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        })
    }

    /// Runs `step`, which no write of the file can begin beside, unless one
    /// began since the file was looked at; whether it ran.
    fn unless_written(&self, step: impl FnOnce() -> io::Result<()>) -> io::Result<bool> {
        let notes = notes();
        let written = notes
            .watched
            .iter()
            .any(|watched| watched.id == self.id && watched.written);
        if !written {
            step()?;
        }
        Ok(!written)
    }
}

impl Drop for FileExchange {
    fn drop(&mut self) {
        notes().watched.retain(|watched| watched.id != self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::write_atomically;

    /// A folder of the test's own with the file `design.mitcad` in it.
    fn design(name: &str) -> (PathBuf, PathBuf) {
        let folder =
            std::env::temp_dir().join(format!("mitcad-exchange-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("design.mitcad");
        fs::write(&path, b"one").unwrap();
        (folder, path)
    }

    /// The files of `folder`, temporary ones too.
    fn files_in(folder: &Path) -> usize {
        fs::read_dir(folder).unwrap().count()
    }

    #[test]
    fn a_file_nobody_writes_is_replaced_and_removed() {
        let (folder, path) = design("quiet");
        let exchange = FileExchange::begin(&path).unwrap();
        assert_eq!(exchange.current(), Some(&b"one"[..]));
        // A write of another file of the folder is none of this one's.
        write_atomically(&folder.join("other.mitcad"), b"other").unwrap();
        assert!(exchange.replace(b"two").unwrap());
        assert_eq!(fs::read(&path).unwrap(), b"two");
        assert!(FileExchange::begin(&path).unwrap().remove().unwrap());
        assert!(!path.exists());
        // One that is not there is made, or removed already.
        let exchange = FileExchange::begin(&path).unwrap();
        assert_eq!(exchange.current(), None);
        assert!(exchange.remove().unwrap());
        assert!(
            FileExchange::begin(&path)
                .unwrap()
                .replace(b"three")
                .unwrap()
        );
        assert_eq!(fs::read(&path).unwrap(), b"three");
        assert_eq!(files_in(&folder), 2);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_file_written_since_it_was_looked_at_stays() {
        let (folder, path) = design("written");
        // Named another way, it is the same file.
        let other_way = folder.join(".").join("design.mitcad");
        let exchange = FileExchange::begin(&path).unwrap();
        write_atomically(&other_way, b"saved").unwrap();
        assert!(!exchange.replace(b"two").unwrap());
        assert_eq!(fs::read(&path).unwrap(), b"saved");
        let exchange = FileExchange::begin(&path).unwrap();
        write_atomically(&path, b"saved again").unwrap();
        assert!(!exchange.remove().unwrap());
        assert_eq!(fs::read(&path).unwrap(), b"saved again");
        // No temporary file is left, and the next look is a new one.
        assert_eq!(files_in(&folder), 1);
        let exchange = FileExchange::begin(&path).unwrap();
        assert!(exchange.replace(b"two").unwrap());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_write_under_way_keeps_the_file_until_it_ends() {
        let (folder, path) = design("under-way");
        let before = WriteUnderWay::begin(&path);
        assert!(!FileExchange::begin(&path).unwrap().replace(b"two").unwrap());
        drop(before);
        let exchange = FileExchange::begin(&path).unwrap();
        let meanwhile = WriteUnderWay::begin(&path);
        assert!(!exchange.remove().unwrap());
        drop(meanwhile);
        assert_eq!(fs::read(&path).unwrap(), b"one");
        assert!(FileExchange::begin(&path).unwrap().replace(b"two").unwrap());
        fs::remove_dir_all(folder).unwrap();
    }
}
