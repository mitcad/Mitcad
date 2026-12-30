// SPDX-License-Identifier: MIT
//! Projects and their B-rep store (P12a).
//!
//! A project is a folder with the marker file `.mitcad/project.json`; its
//! designs (`.mitcad` files, in the folder or below it) are written in
//! version 3, which keeps the B-rep data of base features out of the JSON
//! in files of the project's store, `.mitcad/brep/<aa>/<sha256>.brep.zlib`:
//! the data zlib-compressed, named by the SHA-256 of the uncompressed data
//! (`aa` its first two digits). A file is written once and never changed, so
//! a body that does not change is stored once however often the project is
//! saved, and bodies with the same data share a file. The design files stay
//! small and diff line by line, which is what the local version history
//! (P12, git) needs. Outside projects a design is a single file (version
//! 2, the data inside).
//!
//! What is hidden or shown is the design's and in its file (mitcad#7679),
//! but for Isolate, which is per user and not versioned: in a project it
//! goes to `.mitcad/local/display/<path in the project>.json` instead of the
//! design file (`.gitignore` leaves out `.mitcad/local/`).
//!
//! The store is a trait ([`BlobStore`]) so that an older version can be read
//! from elsewhere, e.g. a commit's tree (P12b). Stores keep and return the
//! files' content as it is; compressing and checking the data is the
//! model's (`crate::features::Brep`).

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

use mitcad_drafting::save::{ChunkStore, MemoryChunkStore};

use super::exchange::WriteUnderWay;
use crate::sha256::Sha256;

/// The marker file of a project, relative to its folder.
pub const PROJECT_MARKER: &str = ".mitcad/project.json";
/// The folder of a project's B-rep files, relative to its folder.
pub const BREP_DIR: &str = ".mitcad/brep";
/// The folder of a project's 2D drafting chunk files (mitcad#4734),
/// relative to its folder: `.mitcad/drafting/<aa>/<sha256>.json`.
pub const DRAFTING_DIR: &str = mitcad_drafting::save::CHUNK_DIR;
/// The folder of a project's per-user state, which is not versioned (the
/// recommended `.gitignore` lists it), relative to its folder.
pub const LOCAL_DIR: &str = ".mitcad/local";

/// What [`Project::init`] writes into the marker file.
const MARKER_TEXT: &str = "{\"format\": \"mitcad-project\", \"version\": 1}\n";

/// The recommended `.gitattributes` of a project: design files are text
/// with LF line ends on every platform (Mitcad writes LF, and a checkout on
/// Windows with `core.autocrlf` must not change them) that git merges only
/// as whole files (`merge=binary`: a line-by-line merge could make valid
/// JSON of a broken design; Mitcad's sync lets the user choose a file's
/// version instead), B-rep files are binary.
pub const GITATTRIBUTES: &str = "\
# Mitcad design files are text with LF line ends on every platform; git
# merges them only as whole files.
*.mitcad text eol=lf merge=binary
# B-rep data of base features: content-addressed, never changed.
.mitcad/brep/** binary
# 2D drafting chunks of drawings: content-addressed, never changed.
.mitcad/drafting/** binary
";

/// The recommended `.gitignore` of a project: what is not part of a
/// version (caches, per-user state, temporary files of an interrupted
/// save, and the point data folders of survey scans beside their designs,
/// `<design>.points`, which can hold gigabytes: mitcad#3434).
pub const GITIGNORE: &str = "\
# Mitcad: caches, per-user state and temporary files of interrupted saves.
.mitcad/cache/
.mitcad/local/
.*.tmp
# Mitcad: the point data of survey scans beside their designs.
*.points/
";

/// Where the B-rep files of version 3 design files are kept, by the
/// SHA-256 of their uncompressed data. A store keeps a file's content as it
/// is given (zlib-compressed data); compressing, decompressing and checking
/// the data is the model's.
pub trait BlobStore {
    /// The content of the file of `sha256`, or None when the store does not
    /// have it.
    fn get(&self, sha256: &Sha256) -> io::Result<Option<Vec<u8>>>;
    /// Whether the store has the file of `sha256`, so saving does not
    /// compress data again that is stored already.
    fn contains(&self, sha256: &Sha256) -> io::Result<bool>;
    /// Stores the content of the file of `sha256`, whole or not at all. A
    /// file that exists is left as it is (same name, same data).
    fn put(&self, sha256: &Sha256, content: &[u8]) -> io::Result<()>;

    /// The store of the drawings' 2D drafting chunk files beside it
    /// (mitcad#4734): a project's `.mitcad/drafting`. None (the default)
    /// keeps a drawing's entities in the design file.
    fn drafting_chunks(&self) -> Option<&dyn ChunkStore> {
        None
    }
}

/// The path of the B-rep file of `sha256` relative to a project's folder:
/// `.mitcad/brep/<aa>/<sha256>.brep.zlib`.
pub fn brep_path(sha256: &Sha256) -> String {
    let name = sha256.to_string();
    format!("{BREP_DIR}/{}/{name}.brep.zlib", &name[..2])
}

/// A store in a folder: a project's `.mitcad/brep`, or its
/// `.mitcad/drafting` (mitcad#4734).
#[derive(Debug, Clone)]
pub struct FsStore {
    dir: PathBuf,
    /// Its files' name after their SHA-256.
    suffix: &'static str,
    /// The drafting chunks' store beside a project's `.mitcad/brep`.
    drafting: Option<Box<FsStore>>,
}

impl FsStore {
    /// The store in `dir` (created when the first file is written); in a
    /// project's `.mitcad/brep`, with the drafting chunks' store beside it
    /// ([`BlobStore::drafting_chunks`]).
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        let dir: PathBuf = dir.into();
        let drafting = dir
            .parent()
            .filter(|p| dir.ends_with("brep") && p.file_name().is_some_and(|n| n == ".mitcad"))
            .map(|p| Box::new(Self::drafting_in(p.join("drafting"))));
        Self {
            dir,
            suffix: ".brep.zlib",
            drafting,
        }
    }

    /// The store of 2D drafting chunk files in `dir`, a project's
    /// `.mitcad/drafting` (mitcad#4734).
    pub fn drafting_in(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            suffix: ".json",
            drafting: None,
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The drafting chunks' store beside a project's `.mitcad/brep`.
    pub(crate) fn drafting_store(&self) -> Option<&FsStore> {
        self.drafting.as_deref()
    }

    /// The file of `sha256`.
    pub fn path(&self, sha256: &Sha256) -> PathBuf {
        let name = sha256.to_string();
        self.dir
            .join(&name[..2])
            .join(format!("{name}{}", self.suffix))
    }

    /// Never follow a link in a store supplied by another project participant.
    fn checked_path(&self, sha256: &Sha256) -> io::Result<PathBuf> {
        let path = self.path(sha256);
        let shard = path.parent().expect("a store file has a parent");
        let marker = self
            .dir
            .parent()
            .filter(|p| p.file_name().is_some_and(|n| n == ".mitcad"));
        for at in marker
            .into_iter()
            .chain([self.dir.as_path(), shard, path.as_path()])
        {
            match fs::symlink_metadata(at) {
                Ok(metadata)
                    if metadata.file_type().is_symlink()
                        || (at != path && !metadata.is_dir())
                        || (at == path && !metadata.is_file()) =>
                {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!(
                            "the store path {} is not a regular file or folder",
                            at.display()
                        ),
                    ));
                }
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        Ok(path)
    }
}

impl BlobStore for FsStore {
    fn get(&self, sha256: &Sha256) -> io::Result<Option<Vec<u8>>> {
        match fs::read(self.checked_path(sha256)?) {
            Ok(content) => Ok(Some(content)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn contains(&self, sha256: &Sha256) -> io::Result<bool> {
        Ok(self.checked_path(sha256)?.is_file())
    }

    fn put(&self, sha256: &Sha256, content: &[u8]) -> io::Result<()> {
        let path = self.checked_path(sha256)?;
        if path.is_file() {
            return Ok(());
        }
        match write_atomically(&path, content) {
            // Another process may have written it in the meantime.
            Err(_) if path.is_file() => Ok(()),
            result => result,
        }
    }

    fn drafting_chunks(&self) -> Option<&dyn ChunkStore> {
        self.drafting.as_deref().map(|s| s as &dyn ChunkStore)
    }
}

impl ChunkStore for FsStore {
    fn get(&self, sha256: &Sha256) -> io::Result<Option<Vec<u8>>> {
        BlobStore::get(self, sha256)
    }

    fn contains(&self, sha256: &Sha256) -> io::Result<bool> {
        BlobStore::contains(self, sha256)
    }

    fn put(&self, sha256: &Sha256, content: &[u8]) -> io::Result<()> {
        BlobStore::put(self, sha256, content)
    }
}

/// A store in memory: tests, and B-rep data read from elsewhere; with the
/// drafting chunks' store of its own (mitcad#4734).
#[derive(Debug, Default)]
pub struct MemoryStore {
    files: Mutex<HashMap<Sha256, Vec<u8>>>,
    puts: AtomicU64,
    drafting: MemoryChunkStore,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// The number of files.
    pub fn len(&self) -> usize {
        self.files.lock().expect("not poisoned").len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// How many files [`BlobStore::put`] has written (not counting those
    /// that were there).
    pub fn writes(&self) -> u64 {
        self.puts.load(Ordering::Relaxed)
    }

    /// Replaces a file's content, e.g. to damage it in a test.
    pub fn replace(&self, sha256: Sha256, content: Vec<u8>) {
        self.files
            .lock()
            .expect("not poisoned")
            .insert(sha256, content);
    }

    /// Removes a file.
    pub fn remove(&self, sha256: &Sha256) {
        self.files.lock().expect("not poisoned").remove(sha256);
    }
}

impl BlobStore for MemoryStore {
    fn get(&self, sha256: &Sha256) -> io::Result<Option<Vec<u8>>> {
        Ok(self
            .files
            .lock()
            .expect("not poisoned")
            .get(sha256)
            .cloned())
    }

    fn contains(&self, sha256: &Sha256) -> io::Result<bool> {
        Ok(self
            .files
            .lock()
            .expect("not poisoned")
            .contains_key(sha256))
    }

    fn put(&self, sha256: &Sha256, content: &[u8]) -> io::Result<()> {
        let mut files = self.files.lock().expect("not poisoned");
        if !files.contains_key(sha256) {
            files.insert(*sha256, content.to_vec());
            self.puts.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    }

    fn drafting_chunks(&self) -> Option<&dyn ChunkStore> {
        Some(&self.drafting)
    }
}

impl MemoryStore {
    /// Its drafting chunks' store (mitcad#4734).
    pub fn drafting(&self) -> &MemoryChunkStore {
        &self.drafting
    }
}

/// A project: a folder with the marker file `.mitcad/project.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    root: PathBuf,
}

impl Project {
    /// The project a file is in: the nearest folder, from the file's own
    /// upwards, that has the marker. The file need not exist.
    pub fn find(file: &Path) -> Option<Project> {
        let file = absolute(file).ok()?;
        file.ancestors()
            .skip(1)
            .find(|dir| dir.join(PROJECT_MARKER).is_file())
            .map(|dir| Project {
                root: dir.to_path_buf(),
            })
    }

    /// The project in folder `dir`, when it has the marker.
    pub fn open(dir: &Path) -> Option<Project> {
        let root = absolute(dir).ok()?;
        root.join(PROJECT_MARKER)
            .is_file()
            .then_some(Project { root })
    }

    /// Makes folder `dir` (created if needed) a project: writes the marker,
    /// and the recommended `.gitattributes` and `.gitignore` lines that are
    /// missing (a file there keeps its own lines; an attributes line of an
    /// older recommendation is brought up to date in place). Returns the
    /// project and the files written or extended, relative to `dir`. A
    /// folder that is a project already stays one.
    pub fn init(dir: &Path) -> io::Result<(Project, Vec<String>)> {
        let root = absolute(dir)?;
        fs::create_dir_all(&root)?;
        let mut written = Vec::new();
        let marker = root.join(PROJECT_MARKER);
        if !marker.is_file() {
            write_atomically(&marker, MARKER_TEXT.as_bytes())?;
            written.push(PROJECT_MARKER.to_owned());
        }
        if add_attribute_lines(&root.join(".gitattributes"), GITATTRIBUTES)? {
            written.push(".gitattributes".to_owned());
        }
        if add_missing_lines(&root.join(".gitignore"), GITIGNORE)? {
            written.push(".gitignore".to_owned());
        }
        Ok((Project { root }, written))
    }

    /// The project's folder (absolute).
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The project's B-rep store.
    pub fn store(&self) -> FsStore {
        FsStore::new(self.root.join(BREP_DIR))
    }

    /// The file of a design's per-user state, which the project does
    /// not version: `.mitcad/local/display/<path in the project>.json`.
    /// None for a file outside the project.
    pub fn local_state_path(&self, file: &Path) -> Option<PathBuf> {
        let file = absolute(file).ok()?;
        let relative = file.strip_prefix(&self.root).ok()?;
        let mut path = self.root.join(LOCAL_DIR).join("display").join(relative);
        let mut name = path.file_name()?.to_os_string();
        name.push(".json");
        path.set_file_name(name);
        Some(path)
    }

    /// A design of this project was renamed or moved from `from` to
    /// `to` (both in the project): its per-user state follows, unless `to`
    /// has one of its own already (then `from`'s goes). True when a state
    /// was moved.
    pub fn move_local_state(&self, from: &Path, to: &Path) -> io::Result<bool> {
        let (Some(old), Some(new)) = (self.local_state_path(from), self.local_state_path(to))
        else {
            return Ok(false);
        };
        if old == new || !old.is_file() {
            return Ok(false);
        }
        if new.is_file() {
            fs::remove_file(&old)?;
            return Ok(false);
        }
        if let Some(dir) = new.parent() {
            fs::create_dir_all(dir)?;
        }
        rename_retrying(&old, &new)?;
        Ok(true)
    }

    /// A design of this project is gone: its per-user state goes too.
    /// True when there was one.
    pub fn remove_local_state(&self, file: &Path) -> io::Result<bool> {
        let Some(local) = self.local_state_path(file) else {
            return Ok(false);
        };
        match fs::remove_file(local) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }
}

/// The absolute form of a path with `.` and `..` folded away lexically, so
/// that walking up from `../parts/a.mitcad` visits the folders that really
/// hold it.
fn absolute(path: &Path) -> io::Result<PathBuf> {
    use std::path::Component;
    let mut out = PathBuf::new();
    for component in std::path::absolute(path)?.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    Ok(out)
}

/// The pattern and the attributes of a `.gitattributes` line (empty for a
/// comment or a blank line).
fn attribute_words(line: &str) -> Vec<&str> {
    if line.trim_start().starts_with('#') {
        return Vec::new();
    }
    line.split_whitespace().collect()
}

/// Adds the attribute lines of `text` that `path` lacks (comments only to a
/// new file): a line for the same pattern whose attributes the new line all
/// has (an older recommendation, `*.mitcad text eol=lf`) is replaced in
/// place, others are appended; the file's own lines stay. True when the
/// file was written.
fn add_attribute_lines(path: &Path, text: &str) -> io::Result<bool> {
    let existing = match fs::read_to_string(path) {
        Ok(existing) => existing,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            write_atomically(path, text.as_bytes())?;
            return Ok(true);
        }
        Err(e) => return Err(e),
    };
    let mut lines: Vec<String> = existing.lines().map(str::to_owned).collect();
    let mut changed = false;
    for line in text.lines() {
        let words = attribute_words(line);
        let Some((pattern, attributes)) = words.split_first() else {
            continue;
        };
        if lines.iter().any(|have| attribute_words(have) == words) {
            continue;
        }
        let older = lines.iter_mut().find(|have| {
            let have = attribute_words(have);
            have.first() == Some(pattern) && have[1..].iter().all(|a| attributes.contains(a))
        });
        match older {
            Some(older) => *older = line.to_owned(),
            None => lines.push(line.to_owned()),
        }
        changed = true;
    }
    if !changed {
        return Ok(false);
    }
    let mut out = lines.join("\n");
    out.push('\n');
    write_atomically(path, out.as_bytes())?;
    Ok(true)
}

/// Appends the lines of `text` that `path` lacks (comments only to a new
/// file); true when the file was written.
fn add_missing_lines(path: &Path, text: &str) -> io::Result<bool> {
    let existing = match fs::read_to_string(path) {
        Ok(existing) => existing,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            write_atomically(path, text.as_bytes())?;
            return Ok(true);
        }
        Err(e) => return Err(e),
    };
    let have: Vec<&str> = existing.lines().map(str::trim).collect();
    let missing: Vec<&str> = text
        .lines()
        .filter(|line| !line.starts_with('#') && !have.contains(&line.trim()))
        .collect();
    if missing.is_empty() {
        return Ok(false);
    }
    let mut out = existing.clone();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    for line in missing {
        out.push_str(line);
        out.push('\n');
    }
    write_atomically(path, out.as_bytes())?;
    Ok(true)
}

/// Writes a file whole or not at all: a temporary file next to it (named
/// `.<name>.<process>.<n>.tmp`, which a project's `.gitignore` leaves out),
/// flushed to disk, then renamed over it. The folder is created if needed.
/// On Unix a new file starts with owner-only access, and a replacement
/// keeps the permissions of the regular file it replaces.
///
/// On Windows the temporary file's create and the rename are tried again
/// for [`SHARE_PATIENCE`] while another program holds the file or its
/// folder (a sync client, a virus scanner, an indexer: "access denied",
/// sharing and lock violations; mitcad#4218), and a read-only file is
/// refused at once. A failure says which step failed and why in plain
/// words, the file itself being "it" (the caller names it).
pub fn write_atomically(path: &Path, data: &[u8]) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    write_atomically_numbered(path, data, &NEXT)
}

pub(super) fn write_atomically_numbered(
    path: &Path,
    data: &[u8],
    next: &AtomicU64,
) -> io::Result<()> {
    write_atomically_with(path, data, next, &FileSystem)
}

/// Checks that `path`, when it exists, can be written: replacing a
/// directory entry can succeed even when the file itself is read-only. On
/// Windows tried again while another program holds the file, as
/// [`write_atomically`]'s steps are, and a read-only file is named so.
pub fn check_writable(path: &Path) -> io::Result<()> {
    check_writable_with(path, &FileSystem)
}

/// The file system steps of [`write_atomically`] and [`check_writable`]:
/// the real ones ([`FileSystem`]), or a test's that fail as Windows does.
pub(super) trait WriteSteps {
    /// Opens the existing file `path` for writing.
    fn open_existing(&self, path: &Path) -> io::Result<()>;
    /// Creates `path`, which must not exist yet, for writing.
    fn create_new(&self, path: &Path) -> io::Result<fs::File>;
    /// Renames `from` over `to`.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// Whether Windows' errors apply: those another program's open handle
    /// causes are tried again, a read-only file is refused at once.
    fn windows(&self) -> bool {
        cfg!(windows)
    }
    /// How long a step another program holds is tried again.
    fn patience(&self) -> Duration {
        SHARE_PATIENCE
    }
}

/// The real file system.
pub(super) struct FileSystem;

impl WriteSteps for FileSystem {
    fn open_existing(&self, path: &Path) -> io::Result<()> {
        fs::OpenOptions::new().write(true).open(path).map(drop)
    }

    fn create_new(&self, path: &Path) -> io::Result<fs::File> {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        options.open(path)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)
    }
}

pub(super) fn write_atomically_with(
    path: &Path,
    data: &[u8],
    next: &AtomicU64,
    steps: &dyn WriteSteps,
) -> io::Result<()> {
    fs::create_dir_all(folder_of(path))?;
    // Noted until the file is replaced, so that an update leaves it as it
    // is then (mitcad#6889).
    let _write = WriteUnderWay::begin(path);
    write_whole(path, data, next, steps, &mut |from, to| {
        steps.rename(from, to).map(|()| true)
    })
    .map(drop)
}

/// The folder `path` is in.
pub(super) fn folder_of(path: &Path) -> &Path {
    match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    }
}

/// [`write_atomically`]'s work in a folder that exists: the temporary file
/// written, then `rename` run from it to `path`, which answers whether it
/// did rename; the temporary file goes when it did not.
pub(super) fn write_whole(
    path: &Path,
    data: &[u8],
    next: &AtomicU64,
    steps: &dyn WriteSteps,
    rename: &mut dyn FnMut(&Path, &Path) -> io::Result<bool>,
) -> io::Result<bool> {
    let dir = folder_of(path);
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a file path"))?
        .to_string_lossy();
    let windows = steps.windows();
    let transient = move |error: &io::Error| is_transient_lock_on(error, windows);
    let (temporary, mut file) = retrying(
        || loop {
            let number = next.fetch_add(1, Ordering::Relaxed);
            let temporary = dir.join(format!(".{name}.{}.{number}.tmp", std::process::id()));
            match steps.create_new(&temporary) {
                Ok(file) => return Ok((temporary, file)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        },
        transient,
        steps.patience(),
    )
    .map_err(|error| write_step_error(WriteStep::Create, &error, steps))?;
    let written = (|| {
        use std::io::Write;
        file.write_all(data)?;
        #[cfg(unix)]
        match fs::symlink_metadata(path) {
            Ok(metadata) if metadata.is_file() => file.set_permissions(metadata.permissions())?,
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        file.sync_all()
    })()
    .map_err(|error| write_step_error(WriteStep::Write, &error, steps));
    drop(file);
    let written = written.and_then(|()| {
        let step = match fs::symlink_metadata(path) {
            Ok(_) => WriteStep::Replace,
            Err(_) => WriteStep::Rename,
        };
        if windows && is_read_only(path) {
            return Err(write_step_error(step, &read_only_error(), steps));
        }
        retrying(|| rename(&temporary, path), transient, steps.patience())
            .map_err(|error| write_step_error(step, &error, steps))
    });
    if !matches!(written, Ok(true)) {
        let _ = fs::remove_file(&temporary);
    }
    written
}

pub(super) fn check_writable_with(path: &Path, steps: &dyn WriteSteps) -> io::Result<()> {
    let windows = steps.windows();
    if windows && is_read_only(path) {
        return Err(write_step_error(WriteStep::Open, &read_only_error(), steps));
    }
    match retrying(
        || steps.open_existing(path),
        move |error: &io::Error| is_transient_lock_on(error, windows),
        steps.patience(),
    ) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(write_step_error(WriteStep::Open, &error, steps)),
    }
}

/// A step of [`write_atomically`] or [`check_writable`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum WriteStep {
    /// Opening the existing file for writing.
    Open,
    /// Creating the temporary file.
    Create,
    /// Writing the temporary file and flushing it to disk.
    Write,
    /// Renaming the temporary file over the existing file.
    Replace,
    /// Renaming the temporary file to the name of a new file.
    Rename,
}

/// Whether `path` is a file marked read-only (Windows' attribute).
fn is_read_only(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|metadata| metadata.is_file() && metadata.permissions().readonly())
}

fn read_only_error() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "the file is read-only")
}

/// `error` of `step` as the user reads it: the step and the cause in plain
/// words, the system's own text kept (mitcad#4218). Its kind stays.
fn write_step_error(step: WriteStep, error: &io::Error, steps: &dyn WriteSteps) -> io::Error {
    let cause = plain_cause(step, error, steps.windows(), steps.patience());
    let text = match step {
        WriteStep::Open => format!("could not open it for writing: {cause}"),
        WriteStep::Create => format!("could not create the temporary file beside it: {cause}"),
        WriteStep::Write => format!("could not write the temporary file beside it: {cause}"),
        WriteStep::Replace => {
            format!("could not replace it with the temporary file written beside it: {cause}")
        }
        WriteStep::Rename => {
            format!("could not give the temporary file written beside it its name: {cause}")
        }
    };
    io::Error::new(error.kind(), text)
}

/// Why `step` failed: for an error that was tried again until `patience`
/// passed (Windows), what holds it in plain words; else the system's text.
fn plain_cause(step: WriteStep, error: &io::Error, windows: bool, patience: Duration) -> String {
    if step == WriteStep::Write || !is_transient_lock_on(error, windows) {
        return error.to_string();
    }
    let seconds = patience.as_secs().max(1);
    if error.raw_os_error() != Some(5) {
        return format!(
            "another program held the file open for more than {seconds} seconds ({error})"
        );
    }
    match step {
        WriteStep::Create => format!(
            "access was denied for more than {seconds} seconds: the folder may not allow new \
             files in it ({error})"
        ),
        WriteStep::Open => format!(
            "access was denied for more than {seconds} seconds: another program, such as a sync \
             client or a virus scanner, may hold the file open, or its permissions may not allow \
             writing it ({error})"
        ),
        _ => format!(
            "access was denied for more than {seconds} seconds: another program, such as a sync \
             client or a virus scanner, may hold the file open, or the folder's permissions may \
             not allow replacing it ({error})"
        ),
    }
}

/// `path` as the user's system writes paths: on Windows with its own
/// separators (Qt hands over '/' paths: `//server/share/...` is shown as
/// `\\server\share\...`, mitcad#4218), elsewhere as it is.
pub fn shown_path(path: &Path) -> String {
    native_separators(&path.display().to_string(), cfg!(windows))
}

pub(super) fn native_separators(text: &str, windows: bool) -> String {
    // A verbatim path (`\\?\`) takes '/' as a character of a name.
    if windows && !text.starts_with(r"\\?\") {
        text.replace('/', "\\")
    } else {
        text.to_owned()
    }
}

/// How long a step another program holds is tried again in all: a sync
/// client (OneDrive, a NAS's sync, mitcad#4218) or a virus scanner can keep
/// a file just written open for some seconds.
pub(super) const SHARE_PATIENCE: Duration = Duration::from_secs(10);

/// Renames `from` over `to`, trying again for a while when another program
/// holds `to` (or `from`) open: on Windows a virus scanner, an indexer or a
/// sync client that just opened the file makes the rename fail with "access
/// denied" or a sharing violation for a moment.
pub fn rename_retrying(from: &Path, to: &Path) -> io::Result<()> {
    retrying(|| fs::rename(from, to), is_transient_lock, SHARE_PATIENCE)
}

/// An error another program's open handle causes for a moment (Windows:
/// access denied, sharing and lock violations). Never on other systems,
/// where a rename does not fail for an open file.
pub(super) fn is_transient_lock(error: &io::Error) -> bool {
    is_transient_lock_on(error, cfg!(windows))
}

pub(super) fn is_transient_lock_on(error: &io::Error, windows: bool) -> bool {
    windows && matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

/// Runs `operation` until it succeeds, fails with an error `transient` does
/// not accept, or `patience` has passed, waiting longer each time (10 ms,
/// 20 ms, ... up to 200 ms).
pub(crate) fn retrying<T>(
    mut operation: impl FnMut() -> io::Result<T>,
    transient: impl Fn(&io::Error) -> bool,
    patience: Duration,
) -> io::Result<T> {
    let start = std::time::Instant::now();
    let mut wait = Duration::from_millis(10);
    loop {
        match operation() {
            Err(error) if transient(&error) && start.elapsed() + wait <= patience => {
                std::thread::sleep(wait);
                wait = (wait * 2).min(Duration::from_millis(200));
            }
            result => return result,
        }
    }
}
