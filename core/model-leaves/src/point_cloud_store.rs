// SPDX-License-Identifier: MIT
//! Point data files (mitcad#3363): every point of a full scan, kept on disk
//! instead of in memory and in the design file, read a chunk at a time.
//!
//! A point cloud inserted with All Points ([`crate::CloudInsert::all_points`])
//! keeps its points in a file of its own, `<id>.mcpoints`, named by a
//! random id that the design file records with the point count, whether it
//! has colours and the file's size ([`StoredPoints`]). The file is written
//! once while the scan is streamed in and never changed:
//!
//! - a header of 128 bytes: `MCPOINTS`, the version (1), the flags (1:
//!   coloured), the point count, the chunk count, the points per chunk, the
//!   box of all points (f64, mm, in the cloud's component before its
//!   placement) and where the display sample starts, its count and step;
//! - the chunks, each of [`CHUNK_POINTS`] points but the last: a chunk
//!   header of 80 bytes (its count, its own origin, the middle of its box,
//!   and its box, f64) then each point from the chunk's origin as three
//!   little-endian f32, then each point's r, g, b bytes when coloured. The
//!   chunk's own origin keeps a scan far from the design's origin as precise
//!   as a small one; the boxes let an operation read only the chunks it
//!   needs ([`StoreReader::for_each_chunk`]);
//! - the display sample: every n-th point (n a power of two, at most the
//!   display points asked for, [`DEFAULT_DISPLAY_POINTS`]) from the middle
//!   of the box of all points, as f32, then its colours: what the view draws
//!   and the sampled tools work on, independent of the points kept.
//!
//! While a design is not saved its files are in MitCad's point data folder
//! ([`data_dir`]: the user's cache folder, or the one the application
//! sets). Saving a design puts each of its clouds' files into the folder
//! beside the design file, `<design name>.points` ([`place_beside`]: a hard
//! link when the file system allows, else a copy), before the design file is
//! written; opening a design finds them there ([`find_beside`]), so the
//! design opens with its points wherever the scan file went. A file that is
//! missing leaves its cloud in the design without points, with a warning.
//! An import that is cancelled or fails removes its unfinished file.
//!
//! **Files no design needs (mitcad#3434).** A scan of gigabytes left in
//! the point data folder by a design closed without saving would keep its
//! disk space for good. Every copy of a record ([`StoredPoints`], in a
//! design, its undo steps or a job's copy) holds its id in this process,
//! and while any copy does, the file in the point data folder stays open
//! with a shared lock ([`File::try_lock_shared`]): in use, for this
//! process and for every other one. When the last copy goes, the id is
//! released. [`sweep`] (at the application's start, after a design was
//! closed or replaced, and at its end) removes the files of the point data
//! folder that no process holds, that no autosaved design of the recovery
//! folder names (work that can still be recovered after a crash), and
//! that this process released or that are older than a grace time (a file
//! another process has just written and not yet opened). A file beside a
//! saved design is never touched: the sweep reads only the point data
//! folder.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::sha256::Sha256;

/// The extension of a point data file.
pub const EXTENSION: &str = "mcpoints";
/// The points of each chunk but the last.
pub const CHUNK_POINTS: usize = 65_536;
/// The points of the display sample unless another number is asked for.
pub const DEFAULT_DISPLAY_POINTS: usize = 2_000_000;
/// The most points of a display sample.
pub const MAX_DISPLAY_POINTS: usize = 5_000_000;
const MAGIC: [u8; 8] = *b"MCPOINTS";
const VERSION: u32 = 1;
const HEADER_BYTES: u64 = 128;
const CHUNK_HEADER_BYTES: u64 = 80;

/// A cloud's point data file as the design file records it. Each copy
/// holds the file in this process while it exists (see the module).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "StoredRecord", into = "StoredRecord")]
pub struct StoredPoints {
    /// The file's id: 32 lowercase hexadecimal digits, its name without
    /// the extension.
    pub id: String,
    /// The points it holds.
    pub count: u64,
    /// Whether each point has a colour.
    pub colored: bool,
    /// The file's size, bytes, checked when it is opened.
    pub bytes: u64,
    /// The lowest and highest coordinates of the points (mm, in the
    /// cloud's component before its placement), as the file's header has
    /// them: the cloud's box without opening the file.
    pub low: [f64; 3],
    pub high: [f64; 3],
    /// The file held in use while this copy exists.
    hold: Hold,
}

/// [`StoredPoints`] as the design file has it.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredRecord {
    id: String,
    count: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    colored: bool,
    bytes: u64,
    low: [f64; 3],
    high: [f64; 3],
}

impl From<StoredRecord> for StoredPoints {
    fn from(record: StoredRecord) -> Self {
        StoredPoints {
            hold: Hold::new(&record.id),
            id: record.id,
            count: record.count,
            colored: record.colored,
            bytes: record.bytes,
            low: record.low,
            high: record.high,
        }
    }
}

impl From<StoredPoints> for StoredRecord {
    fn from(data: StoredPoints) -> Self {
        StoredRecord {
            id: data.id.clone(),
            count: data.count,
            colored: data.colored,
            bytes: data.bytes,
            low: data.low,
            high: data.high,
        }
    }
}

impl StoredPoints {
    /// A record of a file (held from now on, see the module).
    pub fn new(
        id: &str,
        count: u64,
        colored: bool,
        bytes: u64,
        low: [f64; 3],
        high: [f64; 3],
    ) -> Self {
        StoredPoints::from(StoredRecord {
            id: id.to_owned(),
            count,
            colored,
            bytes,
            low,
            high,
        })
    }

    /// Why the record names no point data file, if it does not.
    pub fn check(&self) -> Result<(), String> {
        if self.id.len() != 32
            || !self
                .id
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("its point data's id is not one".to_owned());
        }
        if self.count == 0 {
            return Err("its point data holds no points".to_owned());
        }
        if self.bytes < HEADER_BYTES {
            return Err("its point data's size is not one".to_owned());
        }
        let in_range = |c: &f64| c.is_finite() && c.abs() <= crate::point_cloud_files::MAX_COORD;
        if !self.low.iter().chain(&self.high).all(in_range)
            || (0..3).any(|k| self.low[k] > self.high[k])
        {
            return Err("its point data's box is out of range".to_owned());
        }
        Ok(())
    }

    /// The middle of the points' box: the cloud's origin.
    pub fn origin(&self) -> [f64; 3] {
        middle(&self.low, &self.high)
    }

    /// The file's name: `<id>.mcpoints`.
    pub fn file_name(&self) -> String {
        format!("{}.{EXTENSION}", self.id)
    }
}

static DATA_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
/// Where each id's file was last found or written.
static KNOWN: LazyLock<Mutex<HashMap<String, PathBuf>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Sets the folder new point data files are written to (the application's
/// preference, tests); None: [`data_dir`]'s default.
pub fn set_data_dir(dir: Option<PathBuf>) {
    *DATA_DIR.lock().unwrap_or_else(|e| e.into_inner()) = dir;
}

/// The folder new point data files are written to before their design is
/// saved: the one set ([`set_data_dir`]), else `MITCAD_POINT_DATA_DIR`,
/// else `point-data` in MitCad's folder of the user's cache.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = DATA_DIR.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return dir;
    }
    if let Some(dir) = std::env::var_os("MITCAD_POINT_DATA_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    cache_root().join("point-data")
}

/// MitCad's folder of the user's cache.
fn cache_root() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|d| d.join("MitCad").join("Cache"))
    } else if cfg!(target_os = "macos") {
        home.map(|h| h.join("Library").join("Caches").join("MitCad"))
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .or_else(|| home.map(|h| h.join(".cache")))
            .map(|d| d.join("mitcad"))
    };
    base.unwrap_or_else(|| std::env::temp_dir().join("mitcad"))
}

fn known() -> std::sync::MutexGuard<'static, HashMap<String, PathBuf>> {
    KNOWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Records where an id's file is.
pub fn register(id: &str, path: &Path) {
    known().insert(id.to_owned(), path.to_path_buf());
}

/// Whether `path` is a point data file of the record's size.
fn is_file_of(path: &Path, data: &StoredPoints) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() == data.bytes)
}

/// Where the record's file is: where it was last found or written, else in
/// [`data_dir`]; None when it is in neither.
pub fn locate(data: &StoredPoints) -> Option<PathBuf> {
    let registered = known().get(&data.id).cloned();
    if let Some(path) = registered
        && is_file_of(&path, data)
    {
        return Some(path);
    }
    let path = data_dir().join(data.file_name());
    if is_file_of(&path, data) {
        register(&data.id, &path);
        return Some(path);
    }
    None
}

/// The folder of a design's point data files: `<design name>.points`
/// beside the design file.
pub fn design_folder(design: &Path) -> Option<PathBuf> {
    let stem = design.file_stem()?.to_string_lossy().into_owned();
    let parent = design.parent().unwrap_or_else(|| Path::new(""));
    Some(parent.join(format!("{stem}.points")))
}

/// Finds the files of `records` beside the design file at `design` (in
/// [`design_folder`]), else where they are known to be; returns the
/// records whose file is found nowhere.
pub fn find_beside<'a>(design: &Path, records: &[&'a StoredPoints]) -> Vec<&'a StoredPoints> {
    let folder = design_folder(design);
    records
        .iter()
        .copied()
        .filter(|data| {
            if let Some(folder) = &folder {
                let path = folder.join(data.file_name());
                if is_file_of(&path, data) {
                    register(&data.id, &path);
                    return false;
                }
            }
            locate(data).is_none()
        })
        .collect()
}

/// Puts the record's file into the folder beside the design file at
/// `design` ([`design_folder`]), unless it is there: a hard link to where it
/// is, else a copy (written whole or not at all). Refused when the file is
/// found nowhere.
pub fn place_beside(design: &Path, data: &StoredPoints) -> io::Result<()> {
    let folder = design_folder(design).ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "the design file has no name")
    })?;
    let target = folder.join(data.file_name());
    if is_file_of(&target, data) {
        register(&data.id, &target);
        return Ok(());
    }
    let source = locate(data).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "the point data is not found where it was kept",
        )
    })?;
    fs::create_dir_all(&folder)?;
    if fs::hard_link(&source, &target).is_err() {
        let partial = folder.join(format!("{}.partial", data.file_name()));
        if let Err(error) = fs::copy(&source, &partial).and_then(|_| fs::rename(&partial, &target))
        {
            let _ = fs::remove_file(&partial);
            return Err(error);
        }
    }
    register(&data.id, &target);
    Ok(())
}

/// Removes a file just written in [`data_dir`] that no cloud took (an
/// insert refused after its points were read).
pub fn discard(data: &StoredPoints) {
    let path = data_dir().join(data.file_name());
    if fs::remove_file(&path).is_ok() {
        known().remove(&data.id);
    }
}

/// An id held in this process: how many records hold it, and its file in
/// the point data folder, open with a shared lock while it is held.
struct Held {
    count: usize,
    lock: Option<File>,
}

static HELD: LazyLock<Mutex<HashMap<String, Held>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
/// The ids this process held and let go of: their files may be swept at
/// once, without the grace time.
static RELEASED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

// Locked in this order where both are taken: HELD, then RELEASED.
fn held() -> std::sync::MutexGuard<'static, HashMap<String, Held>> {
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}

fn released() -> std::sync::MutexGuard<'static, HashSet<String>> {
    RELEASED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The file at `path` opened with a shared lock, when it is there and the
/// lock can be taken.
fn lock_shared(path: &Path) -> Option<File> {
    let file = File::open(path).ok()?;
    file.try_lock_shared().ok()?;
    Some(file)
}

/// A record's hold of its file (see the module): taken when the record is
/// made, read or copied, let go of when it is dropped.
struct Hold {
    id: String,
}

impl Hold {
    fn new(id: &str) -> Self {
        let mut held = held();
        let entry = held.entry(id.to_owned()).or_insert(Held {
            count: 0,
            lock: None,
        });
        if entry.count == 0 {
            entry.lock = lock_shared(&data_dir().join(format!("{id}.{EXTENSION}")));
        }
        entry.count += 1;
        released().remove(id);
        Hold { id: id.to_owned() }
    }
}

impl Clone for Hold {
    fn clone(&self) -> Self {
        Hold::new(&self.id)
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        let mut held = held();
        let Some(entry) = held.get_mut(&self.id) else {
            return;
        };
        entry.count = entry.count.saturating_sub(1);
        if entry.count == 0 {
            // Closed: the lock goes with it.
            held.remove(&self.id);
            released().insert(self.id.clone());
        }
    }
}

// The records' fields decide; the hold is not part of what they say.
impl PartialEq for Hold {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for Hold {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Hold")
    }
}

/// Whether a record in this process holds the file of `id`.
pub fn is_held(id: &str) -> bool {
    held().get(id).is_some_and(|h| h.count > 0)
}

/// How long a file of the point data folder that this process did not
/// release is kept unswept after it was last written: another process
/// opens the file it has just written a moment later.
pub const SWEEP_GRACE: Duration = Duration::from_secs(60 * 60);

/// What [`sweep`] did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Swept {
    /// The names of the files removed, and their bytes.
    pub removed: Vec<String>,
    pub bytes: u64,
    /// Files kept: held by this or another process (or whose lock cannot
    /// be told), named by an autosaved design, or written within the grace
    /// time.
    pub in_use: usize,
    pub recoverable: usize,
    pub recent: usize,
}

/// A point data file of the folder: its id, path, size and whether it is
/// an unfinished one.
struct Candidate {
    id: String,
    path: PathBuf,
    bytes: u64,
    partial: bool,
}

/// The id of a point data file's name (`<id>.mcpoints`, or
/// `<id>.mcpoints.partial` while it is written), and whether it is
/// unfinished.
fn id_of(name: &str) -> Option<(&str, bool)> {
    let (rest, partial) = match name.strip_suffix(".partial") {
        Some(rest) => (rest, true),
        None => (name, false),
    };
    let id = rest.strip_suffix(EXTENSION)?.strip_suffix('.')?;
    let hex = id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    hex.then_some((id, partial))
}

/// Removes the files of the point data folder ([`data_dir`]) that no design
/// needs (see the module): not held by any process, not named by any file
/// of `recovery` (the autosave's recovery folder; None: none), and released
/// by this process or not written within `grace`. Files beside designs and
/// other names in the folder are left alone; a file that cannot be read or
/// locked is kept.
pub fn sweep(recovery: Option<&Path>, grace: Duration) -> Swept {
    let mut swept = Swept::default();
    let Ok(entries) = fs::read_dir(data_dir()) else {
        return swept;
    };
    let now = SystemTime::now();
    let mut candidates = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some((id, partial)) = name.to_str().and_then(id_of) else {
            continue;
        };
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        if is_held(id) {
            swept.in_use += 1;
            continue;
        }
        let ours = !partial && released().contains(id);
        let recent = meta
            .modified()
            .map(|m| now.duration_since(m).is_ok_and(|age| age < grace) || m > now)
            .unwrap_or(true);
        if !ours && recent {
            swept.recent += 1;
            continue;
        }
        candidates.push(Candidate {
            id: id.to_owned(),
            path: entry.path(),
            bytes: meta.len(),
            partial,
        });
    }
    // Named by an autosaved design: work a crash left, to recover.
    if !candidates.is_empty()
        && let Some(recovery) = recovery
        && let Ok(files) = fs::read_dir(recovery)
    {
        for file in files.flatten() {
            if candidates.is_empty() {
                break;
            }
            if !file.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            let Ok(bytes) = fs::read(file.path()) else {
                continue;
            };
            let text = String::from_utf8_lossy(&bytes);
            let before = candidates.len();
            candidates.retain(|c| c.partial || !text.contains(c.id.as_str()));
            swept.recoverable += before - candidates.len();
        }
    }
    for candidate in candidates {
        // Removed while this process holds it alone: no other process has
        // it open with a lock.
        let Ok(file) = File::open(&candidate.path) else {
            continue;
        };
        if file.try_lock().is_err() {
            swept.in_use += 1;
            continue;
        }
        let removed = fs::remove_file(&candidate.path).is_ok();
        drop(file);
        if removed {
            released().remove(&candidate.id);
            let mut known = known();
            if known.get(&candidate.id) == Some(&candidate.path) {
                known.remove(&candidate.id);
            }
            swept.bytes += candidate.bytes;
            swept.removed.push(
                candidate
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            );
        }
    }
    swept
}

/// A new file's id: 32 hexadecimal digits of a hash of the time, the
/// process and a counter.
fn new_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seed = format!(
        "{nanos}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    Sha256::of(seed.as_bytes()).to_string()[..32].to_owned()
}

fn middle(low: &[f64; 3], high: &[f64; 3]) -> [f64; 3] {
    std::array::from_fn(|k| (low[k] + high[k]) / 2.0)
}

fn put_f64s(out: &mut Vec<u8>, values: &[f64]) {
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

/// Writes a point data file while a scan is read: its chunks as the points
/// come, its display sample and header at the end. Dropped before
/// [`StoreWriter::finish`] (a cancel, an error) it removes what it wrote.
pub struct StoreWriter {
    out: Option<BufWriter<File>>,
    partial: PathBuf,
    target: PathBuf,
    id: String,
    colored: bool,
    started: bool,
    chunk: Vec<[f64; 3]>,
    chunk_colors: Vec<[u8; 3]>,
    count: u64,
    chunks: u64,
    /// Bytes written after the header.
    written: u64,
    low: [f64; 3],
    high: [f64; 3],
    display: Vec<[f64; 3]>,
    display_colors: Vec<[u8; 3]>,
    display_step: u64,
    display_limit: usize,
    finished: bool,
}

impl StoreWriter {
    /// A new file in `dir` whose display sample keeps at most
    /// `display_limit` points (at least one).
    pub fn create(dir: &Path, display_limit: usize) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let id = new_id();
        let target = dir.join(format!("{id}.{EXTENSION}"));
        let partial = dir.join(format!("{id}.{EXTENSION}.partial"));
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&partial)?;
        // In use while it is written: a sweep of another process leaves it
        // (where locks are not supported, the sweep's grace time does).
        let _ = file.try_lock();
        let mut writer = Self {
            out: Some(BufWriter::with_capacity(1 << 20, file)),
            partial,
            target,
            id,
            colored: false,
            started: false,
            chunk: Vec::with_capacity(CHUNK_POINTS),
            chunk_colors: Vec::new(),
            count: 0,
            chunks: 0,
            written: 0,
            low: [f64::INFINITY; 3],
            high: [f64::NEG_INFINITY; 3],
            display: Vec::new(),
            display_colors: Vec::new(),
            display_step: 1,
            display_limit: display_limit.max(1),
            finished: false,
        };
        // The header's place; written at the end.
        writer.write(&[0u8; HEADER_BYTES as usize])?;
        writer.written = 0;
        Ok(writer)
    }

    /// The new file's id.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Whether the points have colours; set before the first point.
    pub fn set_colored(&mut self, colored: bool) {
        if !self.started {
            self.colored = colored;
        }
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.out
            .as_mut()
            .ok_or_else(|| io::Error::other("the point data file is closed"))?
            .write_all(bytes)?;
        self.written += bytes.len() as u64;
        Ok(())
    }

    /// Adds a point (finite, mm) and its colour (white when the file has
    /// colours and this point none).
    pub fn push(&mut self, point: [f64; 3], color: Option<[u8; 3]>) -> io::Result<()> {
        self.started = true;
        let color = color.unwrap_or([255; 3]);
        if self.count.is_multiple_of(self.display_step) {
            self.display.push(point);
            if self.colored {
                self.display_colors.push(color);
            }
            if self.display.len() > self.display_limit {
                // Every other one kept: the step doubles.
                self.display_step *= 2;
                let mut k = 0usize;
                self.display.retain(|_| {
                    k += 1;
                    k % 2 == 1
                });
                let mut k = 0usize;
                self.display_colors.retain(|_| {
                    k += 1;
                    k % 2 == 1
                });
            }
        }
        for (k, c) in point.iter().enumerate() {
            self.low[k] = self.low[k].min(*c);
            self.high[k] = self.high[k].max(*c);
        }
        self.chunk.push(point);
        if self.colored {
            self.chunk_colors.push(color);
        }
        self.count += 1;
        if self.chunk.len() == CHUNK_POINTS {
            self.flush_chunk()?;
        }
        Ok(())
    }

    fn flush_chunk(&mut self) -> io::Result<()> {
        let n = self.chunk.len();
        if n == 0 {
            return Ok(());
        }
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for p in &self.chunk {
            for k in 0..3 {
                low[k] = low[k].min(p[k]);
                high[k] = high[k].max(p[k]);
            }
        }
        let origin = middle(&low, &high);
        let mut bytes = Vec::with_capacity(CHUNK_HEADER_BYTES as usize + n * 15);
        // At most CHUNK_POINTS: within a u32.
        bytes.extend_from_slice(&(n as u32).to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        put_f64s(&mut bytes, &origin);
        put_f64s(&mut bytes, &low);
        put_f64s(&mut bytes, &high);
        for p in &self.chunk {
            for k in 0..3 {
                // Within the chunk's half size of its middle.
                bytes.extend_from_slice(&((p[k] - origin[k]) as f32).to_le_bytes());
            }
        }
        if self.colored {
            for c in &self.chunk_colors {
                bytes.extend_from_slice(c);
            }
        }
        self.write(&bytes)?;
        self.chunks += 1;
        self.chunk.clear();
        self.chunk_colors.clear();
        Ok(())
    }

    /// Writes the last chunk, the display sample and the header, and puts
    /// the file in its place; refused for a file without points.
    pub fn finish(mut self) -> io::Result<StoredPoints> {
        self.flush_chunk()?;
        if self.count == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the point cloud has no points",
            ));
        }
        let origin = middle(&self.low, &self.high);
        let display_offset = HEADER_BYTES + self.written;
        let display = std::mem::take(&mut self.display);
        let mut bytes = Vec::with_capacity(display.len() * 15);
        for p in &display {
            for k in 0..3 {
                bytes.extend_from_slice(&((p[k] - origin[k]) as f32).to_le_bytes());
            }
        }
        if self.colored {
            for c in &self.display_colors {
                bytes.extend_from_slice(c);
            }
        }
        self.write(&bytes)?;
        let mut header = Vec::with_capacity(HEADER_BYTES as usize);
        header.extend_from_slice(&MAGIC);
        header.extend_from_slice(&VERSION.to_le_bytes());
        header.extend_from_slice(&u32::from(self.colored).to_le_bytes());
        header.extend_from_slice(&self.count.to_le_bytes());
        header.extend_from_slice(&self.chunks.to_le_bytes());
        header.extend_from_slice(&(CHUNK_POINTS as u64).to_le_bytes());
        put_f64s(&mut header, &self.low);
        put_f64s(&mut header, &self.high);
        header.extend_from_slice(&display_offset.to_le_bytes());
        header.extend_from_slice(&(display.len() as u64).to_le_bytes());
        header.extend_from_slice(&self.display_step.to_le_bytes());
        header.resize(HEADER_BYTES as usize, 0);
        let bytes = HEADER_BYTES + self.written;
        let mut out = self
            .out
            .take()
            .ok_or_else(|| io::Error::other("the point data file is closed"))?;
        out.seek(SeekFrom::Start(0))?;
        out.write_all(&header)?;
        out.flush()?;
        let file = out.into_inner().map_err(|e| e.into_error())?;
        file.sync_all()?;
        // Closed before it is renamed (Windows renames no open file).
        drop(file);
        fs::rename(&self.partial, &self.target)?;
        self.finished = true;
        register(&self.id, &self.target);
        Ok(StoredPoints::new(
            &self.id,
            self.count,
            self.colored,
            bytes,
            self.low,
            self.high,
        ))
    }
}

impl Drop for StoreWriter {
    fn drop(&mut self) {
        if !self.finished {
            // Closed first, then removed: an unfinished import leaves no
            // data behind.
            drop(self.out.take());
            let _ = fs::remove_file(&self.partial);
        }
    }
}

/// What a point data file's header says.
#[derive(Debug, Clone, PartialEq)]
pub struct StoreInfo {
    pub count: u64,
    pub colored: bool,
    pub chunks: u64,
    pub chunk_points: u64,
    pub low: [f64; 3],
    pub high: [f64; 3],
    pub display_offset: u64,
    pub display_count: u64,
    /// The display sample is every `display_step`-th point.
    pub display_step: u64,
}

impl StoreInfo {
    /// The middle of the points' box: the cloud's origin.
    pub fn origin(&self) -> [f64; 3] {
        middle(&self.low, &self.high)
    }

    fn record(&self) -> u64 {
        if self.colored { 15 } else { 12 }
    }

    /// The points of chunk `i`.
    pub fn chunk_count(&self, i: u64) -> u64 {
        if i + 1 < self.chunks {
            self.chunk_points
        } else {
            self.count - self.chunk_points * (self.chunks - 1)
        }
    }

    fn chunk_offset(&self, i: u64) -> u64 {
        HEADER_BYTES + i * (CHUNK_HEADER_BYTES + self.chunk_points * self.record())
    }
}

/// Why [`StoreReader::for_each_chunk`] stopped: the file could not be
/// read, or the caller's own reason.
#[derive(Debug)]
pub enum ChunkError<E> {
    Io(io::Error),
    Stop(E),
}

impl<E> ChunkError<E> {
    /// The caller's reason, or the file's error made one by `io`.
    pub fn into_stop(self, io: impl FnOnce(io::Error) -> E) -> E {
        match self {
            Self::Io(error) => io(error),
            Self::Stop(stop) => stop,
        }
    }
}

impl ChunkError<()> {
    /// The file's error (a stop without a reason is none).
    fn into_io(self) -> io::Error {
        match self {
            Self::Io(error) => error,
            Self::Stop(()) => io::Error::other("the point data was not read to its end"),
        }
    }
}

/// A chunk's points (mm, in the cloud's component before its placement)
/// and their colours (empty without colours).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Chunk {
    pub points: Vec<[f64; 3]>,
    pub colors: Vec<[u8; 3]>,
}

fn damaged() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "the point data file is damaged")
}

fn f64_at(b: &[u8], at: usize) -> f64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[at..at + 8]);
    f64::from_le_bytes(a)
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[at..at + 8]);
    u64::from_le_bytes(a)
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    let mut a = [0u8; 4];
    a.copy_from_slice(&b[at..at + 4]);
    u32::from_le_bytes(a)
}

fn f32s(bytes: &[u8]) -> impl Iterator<Item = f32> + '_ {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
}

/// A chunk's header: its count, origin and box.
struct ChunkHead {
    count: u64,
    origin: [f64; 3],
    low: [f64; 3],
    high: [f64; 3],
}

/// The display sample's points from the cloud's origin and their colours.
pub type DisplayRead = (Vec<[f32; 3]>, Vec<[u8; 3]>);

/// Every n-th point read from the chunks, with its colour, and the step.
pub type SampleRead = (Vec<[f64; 3]>, Vec<[u8; 3]>, u64);

/// Reads a point data file a chunk at a time.
pub struct StoreReader {
    file: BufReader<File>,
    info: StoreInfo,
}

impl StoreReader {
    /// Opens the file at `path`, its header checked against its size.
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        let mut file = BufReader::with_capacity(1 << 20, file);
        let mut h = [0u8; HEADER_BYTES as usize];
        file.read_exact(&mut h).map_err(|_| damaged())?;
        if h[..8] != MAGIC {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the file is no point data file",
            ));
        }
        if u32_at(&h, 8) != VERSION {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the point data file was written by a newer MitCad",
            ));
        }
        let info = StoreInfo {
            colored: u32_at(&h, 12) & 1 == 1,
            count: u64_at(&h, 16),
            chunks: u64_at(&h, 24),
            chunk_points: u64_at(&h, 32),
            low: std::array::from_fn(|k| f64_at(&h, 40 + 8 * k)),
            high: std::array::from_fn(|k| f64_at(&h, 64 + 8 * k)),
            display_offset: u64_at(&h, 88),
            display_count: u64_at(&h, 96),
            display_step: u64_at(&h, 104),
        };
        let fits = info.chunk_points > 0
            && info.chunk_points <= 1 << 24
            && info.count > 0
            && info.chunks == info.count.div_ceil(info.chunk_points)
            && info.display_step > 0
            && info.display_count <= info.count
            && info.low.iter().chain(&info.high).all(|c| c.is_finite());
        if !fits {
            return Err(damaged());
        }
        // The chunks end where the display sample starts, and it ends with
        // the file.
        let chunk_bytes = info
            .count
            .checked_mul(info.record())
            .and_then(|b| b.checked_add(info.chunks.checked_mul(CHUNK_HEADER_BYTES)?))
            .and_then(|b| b.checked_add(HEADER_BYTES));
        let end = info
            .display_count
            .checked_mul(info.record())
            .and_then(|b| b.checked_add(info.display_offset));
        if chunk_bytes != Some(info.display_offset) || end != Some(len) {
            return Err(damaged());
        }
        Ok(Self { file, info })
    }

    pub fn info(&self) -> &StoreInfo {
        &self.info
    }

    /// Chunk `i`'s count, origin and box.
    fn chunk_head(&mut self, i: u64) -> io::Result<ChunkHead> {
        self.file.seek(SeekFrom::Start(self.info.chunk_offset(i)))?;
        let mut h = [0u8; CHUNK_HEADER_BYTES as usize];
        self.file.read_exact(&mut h).map_err(|_| damaged())?;
        let count = u64::from(u32_at(&h, 0));
        if count != self.info.chunk_count(i) {
            return Err(damaged());
        }
        let origin = std::array::from_fn(|k| f64_at(&h, 8 + 8 * k));
        let low = std::array::from_fn(|k| f64_at(&h, 32 + 8 * k));
        let high = std::array::from_fn(|k| f64_at(&h, 56 + 8 * k));
        Ok(ChunkHead {
            count,
            origin,
            low,
            high,
        })
    }

    /// Reads chunk `i` into `out`; its points must be finite.
    pub fn read_chunk(&mut self, i: u64, out: &mut Chunk) -> io::Result<()> {
        if i >= self.info.chunks {
            return Err(damaged());
        }
        let head = self.chunk_head(i)?;
        self.read_body(head.count, head.origin, out)
    }

    /// The points of a chunk whose header was just read.
    fn read_body(&mut self, count: u64, origin: [f64; 3], out: &mut Chunk) -> io::Result<()> {
        // At most chunk_points (checked to 2^24) points.
        let n = count as usize;
        let mut bytes = vec![0u8; n * 12];
        self.file.read_exact(&mut bytes).map_err(|_| damaged())?;
        out.points.clear();
        out.points.reserve(n);
        let mut values = f32s(&bytes);
        for _ in 0..n {
            let p: [f64; 3] =
                std::array::from_fn(|k| origin[k] + f64::from(values.next().unwrap_or(f32::NAN)));
            if !p.iter().all(|c| c.is_finite()) {
                return Err(damaged());
            }
            out.points.push(p);
        }
        out.colors.clear();
        if self.info.colored {
            let mut bytes = vec![0u8; n * 3];
            self.file.read_exact(&mut bytes).map_err(|_| damaged())?;
            out.colors.extend(bytes.as_chunks::<3>().0.iter().copied());
        }
        Ok(())
    }

    /// Gives `each` every chunk in order (the index of its first point and
    /// its points), or only those whose box meets `within` (lowest and
    /// highest corner, in the cloud's component before its placement);
    /// `each` returns false to stop, or its own error.
    pub fn for_each_chunk<E>(
        &mut self,
        within: Option<([f64; 3], [f64; 3])>,
        mut each: impl FnMut(u64, &Chunk) -> Result<bool, E>,
    ) -> Result<(), ChunkError<E>> {
        let mut chunk = Chunk::default();
        for i in 0..self.info.chunks {
            let head = self.chunk_head(i).map_err(ChunkError::Io)?;
            if let Some((min, max)) = &within
                && (0..3).any(|k| head.high[k] < min[k] || head.low[k] > max[k])
            {
                continue;
            }
            self.read_body(head.count, head.origin, &mut chunk)
                .map_err(ChunkError::Io)?;
            if !each(i * self.info.chunk_points, &chunk).map_err(ChunkError::Stop)? {
                break;
            }
        }
        Ok(())
    }

    /// The display sample: its points from the cloud's origin
    /// ([`StoreInfo::origin`]) and their colours (empty without colours).
    pub fn display(&mut self) -> io::Result<DisplayRead> {
        self.file.seek(SeekFrom::Start(self.info.display_offset))?;
        // At most the count of a display sample written (checked to the
        // file's size).
        let n = self.info.display_count as usize;
        let mut bytes = vec![0u8; n * 12];
        self.file.read_exact(&mut bytes).map_err(|_| damaged())?;
        let mut values = f32s(&bytes);
        let mut points = Vec::with_capacity(n);
        for _ in 0..n {
            let p: [f32; 3] = std::array::from_fn(|_| values.next().unwrap_or(f32::NAN));
            if !p.iter().all(|c| c.is_finite()) {
                return Err(damaged());
            }
            points.push(p);
        }
        let mut colors = Vec::new();
        if self.info.colored {
            let mut bytes = vec![0u8; n * 3];
            self.file.read_exact(&mut bytes).map_err(|_| damaged())?;
            colors.extend(bytes.as_chunks::<3>().0.iter().copied());
        }
        Ok((points, colors))
    }

    /// Every `step`-th point (the step that keeps at most `max`), read
    /// chunk by chunk, with its colour; and the step.
    pub fn sample(&mut self, max: usize) -> io::Result<SampleRead> {
        let step = self.info.count.div_ceil(max.max(1) as u64).max(1);
        let mut points = Vec::new();
        let mut colors = Vec::new();
        self.for_each_chunk(None, |first, chunk: &Chunk| -> Result<bool, ()> {
            // The first index of this chunk that is a multiple of the step.
            let start = (step - first % step) % step;
            let mut j = start;
            while (j as usize) < chunk.points.len() {
                points.push(chunk.points[j as usize]);
                if let Some(c) = chunk.colors.get(j as usize) {
                    colors.push(*c);
                }
                j += step;
            }
            Ok(true)
        })
        .map_err(|e| e.into_io())?;
        Ok((points, colors, step))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempFolder;

    #[test]
    fn a_file_keeps_every_point_and_colour_in_chunks() {
        let dir = TempFolder::new("point-store-round-trip");
        let mut writer = StoreWriter::create(&dir, 1000).unwrap();
        writer.set_colored(true);
        // Far from the origin: a survey's coordinates, a millimetre apart.
        let base = [4.0e8, -3.0e8, 1.2e5];
        let count = CHUNK_POINTS * 2 + 17;
        let point = |i: usize| {
            let t = i as f64;
            [
                base[0] + t,
                base[1] + (t * 0.37) % 1000.0,
                base[2] + (t * 0.11) % 50.0,
            ]
        };
        let color = |i: usize| [(i % 256) as u8, (i / 256 % 256) as u8, 7];
        for i in 0..count {
            writer.push(point(i), Some(color(i))).unwrap();
        }
        let stored = writer.finish().unwrap();
        assert_eq!(stored.count, count as u64);
        assert!(stored.colored);
        stored.check().unwrap();
        let path = locate(&stored).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().len(), stored.bytes);
        let mut reader = StoreReader::open(&path).unwrap();
        assert_eq!(reader.info().chunks, 3);
        let mut seen = 0usize;
        reader
            .for_each_chunk(None, |first, chunk| -> Result<bool, ()> {
                for (k, p) in chunk.points.iter().enumerate() {
                    let i = first as usize + k;
                    let want = point(i);
                    // Single precision from the chunk's own middle: well
                    // within a micrometre per 65 m of the chunk.
                    for c in 0..3 {
                        assert!((p[c] - want[c]).abs() < 1e-2, "{i}: {p:?} {want:?}");
                    }
                    assert_eq!(chunk.colors[k], color(i));
                }
                seen += chunk.points.len();
                Ok(true)
            })
            .unwrap();
        assert_eq!(seen, count);
        // The display sample: at most 1000, every n-th (a power of two).
        let (display, colors) = reader.display().unwrap();
        let step = reader.info().display_step;
        assert!(
            display.len() <= 1000 && display.len() > 500,
            "{}",
            display.len()
        );
        assert!(step.is_power_of_two());
        let origin = reader.info().origin();
        let back: [f64; 3] = std::array::from_fn(|k| origin[k] + f64::from(display[3][k]));
        let want = point(3 * step as usize);
        assert!(
            (0..3).all(|k| (back[k] - want[k]).abs() < 0.1),
            "{back:?} {want:?}"
        );
        assert_eq!(colors[3], color(3 * step as usize));
        // A sample read from the chunks.
        let (sample, _, step) = reader.sample(10).unwrap();
        assert_eq!(step, (count as u64).div_ceil(10));
        assert_eq!(sample.len(), count.div_ceil(step as usize));
        // Only the chunks whose box meets the region.
        let mut read = Vec::new();
        reader
            .for_each_chunk(
                Some(([base[0] - 1.0, -1e9, -1e9], [base[0] + 10.0, 1e9, 1e9])),
                |first, _| -> Result<bool, ()> {
                    read.push(first);
                    Ok(true)
                },
            )
            .unwrap();
        assert_eq!(read, vec![0]);
    }

    #[test]
    fn an_unfinished_file_is_removed() {
        let dir = TempFolder::new("point-store-unfinished");
        let mut writer = StoreWriter::create(&dir, 10).unwrap();
        writer.push([1.0, 2.0, 3.0], None).unwrap();
        let partial = dir.join(format!("{}.{EXTENSION}.partial", writer.id()));
        assert!(partial.is_file());
        drop(writer);
        assert!(!partial.exists());
        // No points: refused, nothing left.
        let writer = StoreWriter::create(&dir, 10).unwrap();
        let partial = dir.join(format!("{}.{EXTENSION}.partial", writer.id()));
        assert!(writer.finish().is_err());
        assert!(!partial.exists());
    }

    #[test]
    fn a_damaged_file_is_refused() {
        let dir = TempFolder::new("point-store-damaged");
        let mut writer = StoreWriter::create(&dir, 10).unwrap();
        for i in 0..100 {
            writer.push([f64::from(i), 0.0, 0.0], None).unwrap();
        }
        let stored = writer.finish().unwrap();
        let path = locate(&stored).unwrap();
        let bytes = fs::read(&path).unwrap();
        let other = dir.join("other.mcpoints");
        let refused = |bytes: &[u8]| {
            fs::write(&other, bytes).unwrap();
            match StoreReader::open(&other) {
                Ok(_) => panic!("a wrong file was opened"),
                Err(error) => error.to_string(),
            }
        };
        // One byte short.
        let error = refused(&bytes[..bytes.len() - 1]);
        assert!(error.contains("is damaged"), "{error}");
        // Whole, but by its first bytes another kind of file.
        let mut foreign = bytes.clone();
        foreign[..8].copy_from_slice(b"FOREIGN!");
        let error = refused(&foreign);
        assert!(error.contains("is no point data file"), "{error}");
    }

    #[test]
    fn a_file_is_placed_beside_its_design_and_found_there() {
        let dir = TempFolder::new("point-store-beside");
        let mut writer = StoreWriter::create(&dir.join("cache"), 10).unwrap();
        for i in 0..10 {
            writer.push([f64::from(i), 1.0, 2.0], None).unwrap();
        }
        let stored = writer.finish().unwrap();
        let design = dir.join("Survey.mitcad");
        place_beside(&design, &stored).unwrap();
        let beside = dir.join("Survey.points").join(stored.file_name());
        assert!(beside.is_file());
        // Placed again: nothing to do.
        place_beside(&design, &stored).unwrap();
        assert!(find_beside(&design, &[&stored]).is_empty());
        assert_eq!(locate(&stored), Some(beside));
        let missing = StoredPoints::new(
            "0123456789abcdef0123456789abcdef",
            3,
            false,
            200,
            [0.0; 3],
            [1.0; 3],
        );
        assert_eq!(find_beside(&design, &[&missing]).len(), 1);
        assert!(place_beside(&design, &missing).is_err());
    }
}
