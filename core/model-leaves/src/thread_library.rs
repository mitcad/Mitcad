// SPDX-License-Identifier: MIT
//! Thread libraries of one's own (mitcad#4520, GitHub mitcad/Mitcad#1548):
//! thread sizes kept apart from any design, in My library (the user's,
//! [`ThreadPlace::User`]) and This project ([`ThreadPlace::Project`]),
//! beside the built-in sizes (`thread_table`, unchanged and locked).
//!
//! - **Lists in files.** A place's sizes are lists, each a JSON file in the
//!   place's folder of threads (`threads/` of the user's library folder,
//!   [`crate::print_library::user_library`], or of the project's library
//!   folder, [`crate::print_library::project_library`]): the file's
//!   `format` ([`LIST_FORMAT`]) and `schema` version ([`SCHEMA`]), the
//!   list's `name` and its `sizes` ([`ListFile`]). A file of a newer schema
//!   is not loaded and is reported.
//! - **A size** ([`LibrarySize`]) has an id unique among all lists of its
//!   place (independent of the file's name and of the designation), a
//!   version, a basis (part A's [`ThreadBasis`]), a designation required
//!   and unique within its list, a major diameter as exactly one of `mm`
//!   or `in`, and a pitch as exactly one of `mm`, `in` or `tpi` (threads
//!   per inch): fixed numbers, straight, one start, leaving the basis's
//!   profile a core ([`ThreadData::custom_on`]).
//! - **Loading** ([`load_place`]): a list loads whole or not at all; a
//!   failing list is reported with its file and record and adds no sizes,
//!   the others load. An id used in two lists of a place makes every list
//!   that holds it invalid, each reported; unrelated lists load.
//! - **Shadowing**: where My library and This project hold the same id, the
//!   project's size is offered and the user's is shadowed; the same
//!   designation alone never shadows.
//! - **Conflicts**: a size whose place, id and version were seen earlier in
//!   this session with other normalized content ([`SizeContent`]: basis,
//!   designation, major diameter and pitch in mm; other units of the same
//!   values are no conflict) is conflicting ([`remember`]); so is one that
//!   differs from a design's saved copy of the same version (the
//!   document's). A conflicting size cannot be chosen or taken as an
//!   update until its id or version is corrected.
//! - **Import** ([`plan_import`]): a list file read into a place, checked
//!   whole first; clashing ids by one choice ([`ClashChoice`]).
//!
//! A design never refers to a library to rebuild: a feature that uses a
//! library size is a named custom thread with the size's values and its
//! origin (`ThreadOrigin`). The commands that write the files, each an
//! undo step, are the document's (`document/thread_library.rs`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::features::thread_table::{self, ThreadBasis, ThreadData, ThreadStandard};

/// The folder of thread lists in the user's and in a project's library.
pub const THREADS_DIR: &str = "threads";
/// The `format` of a list file.
pub const LIST_FORMAT: &str = "mitcad-thread-list";
/// The schema version this MitCad writes and reads up to.
pub const SCHEMA: u32 = 1;
/// The largest list file read.
pub const MAX_LIST_FILE: u64 = 4 << 20;
/// The most characters a list's name may have.
pub const MAX_LIST_NAME: usize = 100;
/// The most characters a size's id may have.
pub const MAX_ID: usize = 64;
/// Millimetres per inch.
pub const MM_PER_INCH: f64 = 25.4;

/// Where a library size is: My library or This project. (The built-in
/// sizes are `built_in`, never a place of these.)
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ThreadPlace {
    User,
    Project,
}

impl ThreadPlace {
    pub const ALL: [ThreadPlace; 2] = [ThreadPlace::User, ThreadPlace::Project];

    /// Its name in commands, queries and origins: `user`, `project`.
    pub fn id(self) -> &'static str {
        match self {
            ThreadPlace::User => "user",
            ThreadPlace::Project => "project",
        }
    }

    /// The place a command names.
    pub fn parse(text: &str) -> Result<ThreadPlace, String> {
        match text.trim() {
            "user" => Ok(ThreadPlace::User),
            "project" => Ok(ThreadPlace::Project),
            "built_in" => Err(
                "the built-in thread sizes are MitCad's and cannot change: duplicate a size \
                 into My library or This project"
                    .to_owned(),
            ),
            _ => Err(
                "a thread library is My library (`user`) or This project (`project`)".to_owned(),
            ),
        }
    }

    /// Its title in the interface.
    pub fn title(self) -> &'static str {
        match self {
            ThreadPlace::User => "My library",
            ThreadPlace::Project => "This project",
        }
    }
}

/// A major diameter as a list stores it: exactly one of `{"mm": 10}` or
/// `{"in": 0.8}`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Major {
    #[serde(rename = "mm")]
    Mm(f64),
    #[serde(rename = "in")]
    In(f64),
}

impl Major {
    /// In millimetres.
    pub fn mm(self) -> f64 {
        match self {
            Major::Mm(mm) => mm,
            Major::In(inches) => inches * MM_PER_INCH,
        }
    }

    fn stored(self) -> f64 {
        match self {
            Major::Mm(v) | Major::In(v) => v,
        }
    }
}

/// A pitch as a list stores it: exactly one of `{"mm": 0.5}`, `{"in":
/// 0.05}` or `{"tpi": 36}` (threads per inch).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Pitch {
    #[serde(rename = "mm")]
    Mm(f64),
    #[serde(rename = "in")]
    In(f64),
    #[serde(rename = "tpi")]
    Tpi(f64),
}

impl Pitch {
    /// In millimetres.
    pub fn mm(self) -> f64 {
        match self {
            Pitch::Mm(mm) => mm,
            Pitch::In(inches) => inches * MM_PER_INCH,
            Pitch::Tpi(per_inch) => MM_PER_INCH / per_inch,
        }
    }

    fn stored(self) -> f64 {
        match self {
            Pitch::Mm(v) | Pitch::In(v) | Pitch::Tpi(v) => v,
        }
    }
}

/// A size of a thread list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibrarySize {
    /// Unique among all lists of its place; nothing to do with the file's
    /// name or the designation.
    pub id: String,
    /// 1 when made, one more for every change of its content.
    pub version: u32,
    pub basis: ThreadBasis,
    /// Required, unique within its list; one line of at most 128
    /// characters.
    pub designation: String,
    pub major: Major,
    pub pitch: Pitch,
}

/// A size's normalized content: what tells two copies of a size apart.
/// The same values in other units are the same content.
#[derive(Debug, Clone, PartialEq)]
pub struct SizeContent {
    pub basis: ThreadBasis,
    pub designation: String,
    /// Millimetres.
    pub major: f64,
    /// Millimetres.
    pub pitch: f64,
}

/// Two lengths that are the same value, in whatever units they were given.
pub fn same_length(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

impl SizeContent {
    pub fn new(basis: ThreadBasis, designation: &str, major: f64, pitch: f64) -> Self {
        Self {
            basis,
            designation: designation.trim().to_owned(),
            major,
            pitch,
        }
    }

    /// Whether `other` is the same content: the same basis and designation,
    /// the same major diameter and pitch in any units.
    pub fn same(&self, other: &SizeContent) -> bool {
        self.basis == other.basis
            && self.designation == other.designation
            && same_length(self.major, other.major)
            && same_length(self.pitch, other.pitch)
    }
}

impl LibrarySize {
    pub fn major_mm(&self) -> f64 {
        self.major.mm()
    }

    pub fn pitch_mm(&self) -> f64 {
        self.pitch.mm()
    }

    pub fn content(&self) -> SizeContent {
        SizeContent::new(
            self.basis,
            &self.designation,
            self.major_mm(),
            self.pitch_mm(),
        )
    }

    /// The thread's size on its basis.
    pub fn data(&self) -> Result<ThreadData, String> {
        ThreadData::custom_on(
            self.basis,
            self.major_mm(),
            self.pitch_mm(),
            &self.designation,
        )
    }

    /// Checks the size: its id, its version, a designation, finite
    /// positive numbers and a profile that leaves a core.
    pub fn check(&self) -> Result<(), String> {
        if !valid_id(&self.id) {
            return Err(format!(
                "a thread size's id is 1 to {MAX_ID} letters, digits, hyphens, underscores or \
                 dots"
            ));
        }
        if self.version == 0 {
            return Err("a thread size's version is 1 or more".to_owned());
        }
        if self.designation.trim().is_empty() {
            return Err("a thread size of a library needs a designation".to_owned());
        }
        thread_table::check_designation(&self.designation)?;
        let major = self.major.stored();
        if !(major.is_finite() && major > 0.0) {
            return Err("a thread size's major diameter must be greater than zero".to_owned());
        }
        let pitch = self.pitch.stored();
        if !(pitch.is_finite() && pitch > 0.0) {
            return Err("a thread size's pitch must be greater than zero".to_owned());
        }
        self.data().map(|_| ())
    }

    /// The size with its designation's outer spaces taken off.
    fn settled(mut self) -> Self {
        let trimmed = self.designation.trim();
        if trimmed.len() != self.designation.len() {
            self.designation = trimmed.to_owned();
        }
        self
    }
}

/// Whether `id` can be a size's id: 1 to [`MAX_ID`] ASCII letters, digits,
/// `-`, `_` or `.`, starting with a letter or a digit.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && id.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
}

/// A new id that `taken` does not hold: `t` and twelve hexadecimal digits,
/// random, so that ids made on different computers do not meet.
pub fn new_id(taken: impl Fn(&str) -> bool) -> String {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    loop {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u64(COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        if let Ok(now) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
            hasher.write_u128(now.as_nanos());
        }
        hasher.write_u32(std::process::id());
        let id = format!("t{:012x}", hasher.finish() & 0xffff_ffff_ffff);
        if !taken(&id) {
            return id;
        }
    }
}

/// A list file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListFile {
    /// [`LIST_FORMAT`].
    pub format: String,
    /// The schema version it is written in ([`SCHEMA`]).
    pub schema: u32,
    pub name: String,
    #[serde(default)]
    pub sizes: Vec<LibrarySize>,
}

/// The text of a list's file.
pub fn list_text(name: &str, sizes: &[LibrarySize]) -> String {
    let file = ListFile {
        format: LIST_FORMAT.to_owned(),
        schema: SCHEMA,
        name: name.trim().to_owned(),
        sizes: sizes.to_vec(),
    };
    let mut text = serde_json::to_string_pretty(&file).expect("a thread list writes as JSON");
    text.push('\n');
    text
}

/// Checks a list's name: one line of 1 to [`MAX_LIST_NAME`] characters.
pub fn check_list_name(name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("a thread list needs a name".to_owned());
    }
    if name.chars().any(char::is_control) {
        return Err("a thread list's name must be one line of text".to_owned());
    }
    if name.chars().count() > MAX_LIST_NAME {
        return Err(format!(
            "a thread list's name may have at most {MAX_LIST_NAME} characters"
        ));
    }
    Ok(())
}

/// What is wrong with a list: the file, the record (`size 3`, with its
/// designation or id where it has one) and what.
#[derive(Debug, Clone, PartialEq)]
pub struct ListProblem {
    pub file: PathBuf,
    pub record: Option<String>,
    pub message: String,
}

impl ListProblem {
    fn new(file: &Path, record: Option<String>, message: impl Into<String>) -> Self {
        Self {
            file: file.to_path_buf(),
            record,
            message: message.into(),
        }
    }

    /// One line: the file's name, the record and the message.
    pub fn text(&self) -> String {
        let file = self
            .file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.file.display().to_string());
        match &self.record {
            Some(record) => format!("{file}, {record}: {}", self.message),
            None => format!("{file}: {}", self.message),
        }
    }
}

/// The record a size of a list is, as problems name it.
fn record_name(index: usize, size: Option<&Value>) -> String {
    let label = size.and_then(|s| {
        s.get("designation")
            .and_then(Value::as_str)
            .filter(|d| !d.trim().is_empty())
            .or_else(|| s.get("id").and_then(Value::as_str))
    });
    match label {
        Some(label) => format!("size {} ({})", index + 1, label.trim()),
        None => format!("size {}", index + 1),
    }
}

/// A list's file read and checked whole: its name and sizes, or the first
/// problem (with its record).
pub fn parse_list(file: &Path, data: &[u8]) -> Result<(String, Vec<LibrarySize>), ListProblem> {
    let problem = |record: Option<String>, message: String| ListProblem::new(file, record, message);
    let value: Value =
        serde_json::from_slice(data).map_err(|e| problem(None, format!("not a JSON file: {e}")))?;
    let Some(object) = value.as_object() else {
        return Err(problem(None, "not a thread list".to_owned()));
    };
    if object.get("format").and_then(Value::as_str) != Some(LIST_FORMAT) {
        return Err(problem(
            None,
            format!("not a thread list (its format is not {LIST_FORMAT})"),
        ));
    }
    let schema = object.get("schema").and_then(Value::as_u64).unwrap_or(0);
    if schema == 0 {
        return Err(problem(
            None,
            "a thread list needs its schema version".to_owned(),
        ));
    }
    if schema > u64::from(SCHEMA) {
        return Err(problem(
            None,
            format!(
                "written by a newer MitCad (schema version {schema}; this MitCad reads up to \
                 {SCHEMA}): not loaded"
            ),
        ));
    }
    for key in object.keys() {
        if !matches!(key.as_str(), "format" | "schema" | "name" | "sizes") {
            return Err(problem(None, format!("unknown field `{key}`")));
        }
    }
    let name = object.get("name").and_then(Value::as_str).unwrap_or("");
    check_list_name(name).map_err(|e| problem(None, e))?;
    let records = match object.get("sizes") {
        None => Vec::new(),
        Some(Value::Array(records)) => records.clone(),
        Some(_) => return Err(problem(None, "its sizes must be a list".to_owned())),
    };
    let mut sizes: Vec<LibrarySize> = Vec::with_capacity(records.len());
    for (index, record) in records.iter().enumerate() {
        let name = || Some(record_name(index, Some(record)));
        let size: LibrarySize =
            serde_json::from_value(record.clone()).map_err(|e| problem(name(), e.to_string()))?;
        let size = size.settled();
        size.check().map_err(|e| problem(name(), e))?;
        if let Some(other) = sizes.iter().position(|s| s.id == size.id) {
            return Err(problem(
                name(),
                format!(
                    "its id is also the id of {} in the same list",
                    record_name(other, records.get(other))
                ),
            ));
        }
        if let Some(other) = sizes.iter().position(|s| s.designation == size.designation) {
            return Err(problem(
                name(),
                format!(
                    "its designation is also the designation of {} in the same list",
                    record_name(other, records.get(other))
                ),
            ));
        }
        sizes.push(size);
    }
    Ok((name.trim().to_owned(), sizes))
}

/// A short stamp of a file's content: a list edited by the window names it,
/// so that a file changed outside MitCad since is not overwritten.
pub fn stamp(data: &[u8]) -> String {
    // FNV-1a, 64 bits: stable across runs and platforms.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in data {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}-{}", data.len())
}

/// A list of a place, loaded.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadList {
    pub place: ThreadPlace,
    pub name: String,
    /// Its file.
    pub file: PathBuf,
    /// [`stamp`] of the file as read.
    pub stamp: String,
    pub sizes: Vec<LibrarySize>,
}

/// A place's lists and the problems of those that did not load.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaceLibrary {
    pub place: ThreadPlace,
    /// Its folder of threads, when it has one (no project: none).
    pub folder: Option<PathBuf>,
    /// The lists that loaded, by file name.
    pub lists: Vec<ThreadList>,
    pub problems: Vec<ListProblem>,
    /// The sizes (by id) that are conflicting, with why.
    pub conflicts: BTreeMap<String, String>,
}

impl PlaceLibrary {
    pub fn empty(place: ThreadPlace, folder: Option<PathBuf>) -> Self {
        Self {
            place,
            folder,
            lists: Vec::new(),
            problems: Vec::new(),
            conflicts: BTreeMap::new(),
        }
    }

    /// The size `id` and its list.
    pub fn find(&self, id: &str) -> Option<(&ThreadList, &LibrarySize)> {
        self.lists
            .iter()
            .find_map(|l| l.sizes.iter().find(|s| s.id == id).map(|s| (l, s)))
    }

    /// The list named `name`.
    pub fn list(&self, name: &str) -> Option<&ThreadList> {
        let name = name.trim();
        self.lists.iter().find(|l| l.name == name)
    }

    /// Every id of the place.
    pub fn ids(&self) -> BTreeSet<String> {
        self.lists
            .iter()
            .flat_map(|l| l.sizes.iter().map(|s| s.id.clone()))
            .collect()
    }

    /// `name`, else `name (2)`, `name (3)`, ... the first no list has.
    pub fn free_list_name(&self, name: &str) -> String {
        let name = name.trim();
        if self.list(name).is_none() {
            return name.to_owned();
        }
        (2..)
            .map(|n| format!("{name} ({n})"))
            .find(|candidate| self.list(candidate).is_none())
            .expect("a free name")
    }
}

/// The files of a folder that may be lists: `*.json`, not too large, by
/// name.
fn list_files(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("json"))
        })
        .collect();
    paths.sort();
    paths
}

/// Loads a place's folder: each list whole or not at all; lists that share
/// an id are all left out, each reported. Every size loaded is remembered
/// for the session's conflicts ([`remember`]).
pub fn load_place(place: ThreadPlace, folder: Option<&Path>) -> PlaceLibrary {
    let mut out = PlaceLibrary::empty(place, folder.map(Path::to_path_buf));
    let Some(folder) = folder else {
        return out;
    };
    let mut loaded = Vec::new();
    for path in list_files(folder) {
        let read = std::fs::metadata(&path)
            .map_err(|e| ListProblem::new(&path, None, e.to_string()))
            .and_then(|m| {
                if m.len() > MAX_LIST_FILE {
                    Err(ListProblem::new(&path, None, "the file is too large"))
                } else {
                    std::fs::read(&path).map_err(|e| ListProblem::new(&path, None, e.to_string()))
                }
            });
        match read.and_then(|data| {
            parse_list(&path, &data).map(|(name, sizes)| ThreadList {
                place,
                name,
                file: path.clone(),
                stamp: stamp(&data),
                sizes,
            })
        }) {
            Ok(list) => loaded.push(list),
            Err(problem) => out.problems.push(problem),
        }
    }
    // An id in two lists makes each of them invalid.
    let mut holders: HashMap<&str, Vec<usize>> = HashMap::new();
    for (index, list) in loaded.iter().enumerate() {
        for size in &list.sizes {
            holders.entry(size.id.as_str()).or_default().push(index);
        }
    }
    let mut invalid: BTreeMap<usize, Vec<(String, usize)>> = BTreeMap::new();
    for (id, lists) in &holders {
        if lists.len() > 1 {
            for &index in lists {
                for &other in lists.iter().filter(|&&o| o != index) {
                    invalid
                        .entry(index)
                        .or_default()
                        .push(((*id).to_owned(), other));
                }
            }
        }
    }
    for (index, clashes) in &invalid {
        let list = &loaded[*index];
        for (id, other) in clashes {
            let size = list.sizes.iter().position(|s| s.id == *id).unwrap_or(0);
            let other = &loaded[*other];
            let other_file = other
                .file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            out.problems.push(ListProblem::new(
                &list.file,
                Some(format!(
                    "size {} ({})",
                    size + 1,
                    list.sizes.get(size).map_or("", |s| s.designation.as_str())
                )),
                format!(
                    "its id is also used by the list “{}” ({other_file}): neither list is loaded",
                    other.name
                ),
            ));
        }
    }
    out.lists = loaded
        .into_iter()
        .enumerate()
        .filter(|(index, _)| !invalid.contains_key(index))
        .map(|(_, list)| list)
        .collect();
    out.problems.sort_by(|a, b| a.file.cmp(&b.file));
    for list in &out.lists {
        for size in &list.sizes {
            if let Some(seen) = remember(folder, size) {
                out.conflicts.insert(size.id.clone(), conflict_text(&seen));
            }
        }
    }
    out
}

/// Why a size is conflicting with content seen before.
fn conflict_text(seen: &SizeContent) -> String {
    format!(
        "the same id and version were seen with other values ({}): correct the size's id or \
         version",
        seen.designation
    )
}

/// The sizes seen this session: by place folder, id and version, the
/// content first seen.
type Seen = HashMap<(PathBuf, String, u32), SizeContent>;

static SEEN: LazyLock<Mutex<Seen>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn seen_key(folder: &Path, id: &str, version: u32) -> (PathBuf, String, u32) {
    let folder = std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    (folder, id.to_owned(), version)
}

/// Remembers a size loaded from a place's folder (mitcad#4520, item 8):
/// the content first seen this session for its id and version. Returns
/// that content when it differs from the size's (a conflict).
pub fn remember(folder: &Path, size: &LibrarySize) -> Option<SizeContent> {
    let content = size.content();
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let first = seen
        .entry(seen_key(folder, &size.id, size.version))
        .or_insert_with(|| content.clone());
    (!first.same(&content)).then(|| first.clone())
}

/// The versions of a place's size `id` seen this session, with their
/// content.
pub fn seen_versions(folder: &Path, id: &str) -> Vec<(u32, SizeContent)> {
    let (folder, _, _) = seen_key(folder, id, 0);
    let seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let mut out: Vec<(u32, SizeContent)> = seen
        .iter()
        .filter(|((f, i, _), _)| *f == folder && i == id)
        .map(|((_, _, v), c)| (*v, c.clone()))
        .collect();
    out.sort_by_key(|(v, _)| *v);
    out
}

/// The folders of the user's and the project's thread lists.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ThreadFolders {
    pub user: Option<PathBuf>,
    pub project: Option<PathBuf>,
}

impl ThreadFolders {
    /// The folders of this computer's user library and of the project in
    /// `project` (its folder), when the design is in one.
    pub fn of(project: Option<&Path>) -> Self {
        Self {
            user: crate::print_library::user_library().map(|f| f.join(THREADS_DIR)),
            project: project.map(|p| crate::print_library::project_library(p).join(THREADS_DIR)),
        }
    }

    pub fn get(&self, place: ThreadPlace) -> Option<&Path> {
        match place {
            ThreadPlace::User => self.user.as_deref(),
            ThreadPlace::Project => self.project.as_deref(),
        }
    }

    /// The folder a command writes in.
    pub fn folder(&self, place: ThreadPlace) -> Result<&Path, String> {
        self.get(place).ok_or_else(|| match place {
            ThreadPlace::User => "there is no user library folder".to_owned(),
            ThreadPlace::Project => {
                "the design is in no project: save it in a project folder first".to_owned()
            }
        })
    }
}

/// Both places loaded.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadLibrary {
    pub user: PlaceLibrary,
    pub project: PlaceLibrary,
}

/// A size as the panels offer it.
#[derive(Debug, Clone, PartialEq)]
pub struct OfferedSize {
    pub place: ThreadPlace,
    /// Its list's name.
    pub list: String,
    pub size: LibrarySize,
    /// A size of My library whose id This project has too: not offered.
    pub shadowed: bool,
    /// Why it cannot be chosen: its id and version were seen with other
    /// values.
    pub conflict: Option<String>,
}

impl OfferedSize {
    /// Whether it can be chosen: neither shadowed nor conflicting.
    pub fn choosable(&self) -> bool {
        !self.shadowed && self.conflict.is_none()
    }
}

impl ThreadLibrary {
    pub fn load(folders: &ThreadFolders) -> Self {
        Self {
            user: load_place(ThreadPlace::User, folders.user.as_deref()),
            project: load_place(ThreadPlace::Project, folders.project.as_deref()),
        }
    }

    pub fn place(&self, place: ThreadPlace) -> &PlaceLibrary {
        match place {
            ThreadPlace::User => &self.user,
            ThreadPlace::Project => &self.project,
        }
    }

    pub fn place_mut(&mut self, place: ThreadPlace) -> &mut PlaceLibrary {
        match place {
            ThreadPlace::User => &mut self.user,
            ThreadPlace::Project => &mut self.project,
        }
    }

    /// Marks a size conflicting (a design's copy of its version differs).
    pub fn mark_conflict(&mut self, place: ThreadPlace, id: &str, why: String) {
        self.place_mut(place)
            .conflicts
            .entry(id.to_owned())
            .or_insert(why);
    }

    /// Every size of both places: My library's, then This project's, each
    /// in its lists' order; a user size whose id the project has is
    /// shadowed.
    pub fn sizes(&self) -> Vec<OfferedSize> {
        let project_ids = self.project.ids();
        let mut out = Vec::new();
        for place in ThreadPlace::ALL {
            let library = self.place(place);
            for list in &library.lists {
                for size in &list.sizes {
                    out.push(OfferedSize {
                        place,
                        list: list.name.clone(),
                        size: size.clone(),
                        shadowed: place == ThreadPlace::User && project_ids.contains(&size.id),
                        conflict: library.conflicts.get(&size.id).cloned(),
                    });
                }
            }
        }
        out
    }

    /// The size `id` of `place`, as offered.
    pub fn offered(&self, place: ThreadPlace, id: &str) -> Option<OfferedSize> {
        self.sizes()
            .into_iter()
            .find(|s| s.place == place && s.size.id == id)
    }

    /// The problems of both places.
    pub fn problems(&self) -> Vec<(ThreadPlace, &ListProblem)> {
        ThreadPlace::ALL
            .into_iter()
            .flat_map(|place| self.place(place).problems.iter().map(move |p| (place, p)))
            .collect()
    }

    /// The size a command chooses (mitcad#4520, item 12): by place and id,
    /// or by designation, among the sizes that can be chosen, of `basis`
    /// when given; it must leave exactly one. Shadowed and conflicting
    /// sizes are refused.
    pub fn choose(&self, choice: &SizeChoice) -> Result<OfferedSize, String> {
        match choice {
            SizeChoice::ById { library, id } => {
                let place = ThreadPlace::parse(library)?;
                let found = self.offered(place, id).ok_or_else(|| {
                    crate::notice::said(
                        "the thread library has no such size",
                        format!("{} has no thread size {id}", place.title()),
                    )
                })?;
                if found.shadowed {
                    return Err(
                        "that size of My library is shadowed by the size of the same id \
                                in This project: choose the project's"
                            .to_owned(),
                    );
                }
                if found.conflict.is_some() {
                    return Err(conflict_refusal());
                }
                Ok(found)
            }
            SizeChoice::ByDesignation { designation, basis } => {
                let designation = designation.trim();
                let candidates: Vec<OfferedSize> = self
                    .sizes()
                    .into_iter()
                    .filter(|s| !s.shadowed && s.size.designation == designation)
                    .filter(|s| basis.is_none_or(|b| s.size.basis == b))
                    .collect();
                match candidates.as_slice() {
                    [] => Err(crate::notice::said(
                        "no thread size of the libraries has that designation",
                        format!("no library thread size is designated {designation}"),
                    )),
                    [one] if one.conflict.is_some() => Err(conflict_refusal()),
                    [one] => Ok(one.clone()),
                    many => {
                        let listed: Vec<String> = many
                            .iter()
                            .map(|s| {
                                format!(
                                    "{} in {}, list “{}”",
                                    ThreadBasis::standard(s.size.basis).title(),
                                    s.place.title(),
                                    s.list
                                )
                            })
                            .collect();
                        Err(format!(
                            "{} library thread sizes have this designation: {}; name the basis, \
                             or choose by library and id",
                            many.len(),
                            listed.join("; ")
                        ))
                    }
                }
            }
        }
    }
}

fn conflict_refusal() -> String {
    "this thread size is conflicting: its id and version were seen with other values. Correct \
     its id or version in the Thread Library first"
        .to_owned()
}

/// How a command names a library size: `{"library": "user", "id": "…"}`,
/// or `{"designation": "…"}` with an optional `basis`.
#[derive(Debug, Clone, PartialEq)]
pub enum SizeChoice {
    ById {
        library: String,
        id: String,
    },
    ByDesignation {
        designation: String,
        basis: Option<ThreadBasis>,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChoiceById {
    library: String,
    id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChoiceByDesignation {
    designation: String,
    #[serde(default)]
    basis: Option<ThreadBasis>,
}

impl SizeChoice {
    /// The choice a command's object gives.
    pub fn read(value: &Value) -> Result<SizeChoice, String> {
        if value.get("id").is_some() || value.get("library").is_some() {
            let c: ChoiceById = serde_json::from_value(value.clone()).map_err(|e| {
                format!("a library thread size is named by its `library` and `id`: {e}")
            })?;
            return Ok(SizeChoice::ById {
                library: c.library,
                id: c.id,
            });
        }
        let c: ChoiceByDesignation = serde_json::from_value(value.clone()).map_err(|e| {
            format!(
                "a library thread size is named by its `library` and `id`, or by its \
                 `designation` (and `basis`): {e}"
            )
        })?;
        Ok(SizeChoice::ByDesignation {
            designation: c.designation,
            basis: c.basis,
        })
    }
}

/// A built-in size as a library size's content (Duplicate, mitcad#4520
/// item 10): a straight, single-start size of one of the four bases.
/// Unified and Whitworth sizes keep inches and threads per inch.
pub fn built_in_content(
    standard: ThreadStandard,
    designation: &str,
) -> Result<(ThreadBasis, String, Major, Pitch), String> {
    let basis = ThreadBasis::ALL
        .into_iter()
        .find(|b| b.standard() == standard)
        .ok_or_else(|| {
            "only an ISO Metric, Unified, Whitworth or trapezoidal size can be duplicated into a \
             thread library"
                .to_owned()
        })?;
    let data = thread_table::lookup(standard, designation)?;
    if data.taper.is_some() {
        return Err("a taper thread cannot be duplicated into a thread library".to_owned());
    }
    if data.starts != 1 {
        return Err(
            "a size with a lead of several starts cannot be duplicated into a thread library"
                .to_owned(),
        );
    }
    let (major, pitch) = match basis {
        ThreadBasis::Unified | ThreadBasis::Whitworth => (
            Major::In(inches(data.major)),
            Pitch::Tpi(round_to(MM_PER_INCH / data.pitch, 1e-6)),
        ),
        _ => (Major::Mm(data.major), Pitch::Mm(data.pitch)),
    };
    Ok((basis, data.designation, major, pitch))
}

/// How a size of `basis` at these values (mm) is stored: a Unified or a
/// Whitworth size in inches and threads per inch where those hold the same
/// values, every other in mm (Save as Size…).
pub fn stored_values(basis: ThreadBasis, major: f64, pitch: f64) -> (Major, Pitch) {
    match basis {
        ThreadBasis::Unified | ThreadBasis::Whitworth => {
            let inch = Major::In(inches(major));
            let tpi = Pitch::Tpi(round_to(MM_PER_INCH / pitch, 1e-6));
            (
                if same_length(inch.mm(), major) {
                    inch
                } else {
                    Major::Mm(major)
                },
                if same_length(tpi.mm(), pitch) {
                    tpi
                } else {
                    Pitch::Mm(pitch)
                },
            )
        }
        _ => (Major::Mm(major), Pitch::Mm(pitch)),
    }
}

/// Millimetres in inches, rounded to a millionth where that is the value.
fn inches(mm: f64) -> f64 {
    round_to(mm / MM_PER_INCH, 1e-6)
}

/// `value` rounded to a millionth when it is that within a thousandth of
/// it (an inch size's decimal value), else as it is.
fn round_to(value: f64, step: f64) -> f64 {
    let rounded = (value / step).round() * step;
    if (rounded - value).abs() <= step * 1e-3 {
        format!("{rounded:.6}").parse().unwrap_or(rounded)
    } else {
        value
    }
}

/// A file name for a new list named `name` in `folder`: its name in lower
/// case, `-` between words, `.json`, a number added when taken.
pub fn new_list_file(folder: &Path, name: &str) -> PathBuf {
    let base = crate::print_profile::slug(name);
    let base = if base == "profile" {
        "threads".to_owned()
    } else {
        base
    };
    let taken = |file: &str| folder.join(file).exists();
    let first = format!("{base}.json");
    if !taken(&first) {
        return folder.join(first);
    }
    (2..)
        .map(|n| format!("{base}-{n}.json"))
        .find(|f| !taken(f))
        .map(|f| folder.join(f))
        .expect("a free file name")
}

/// What to do with the sizes of an imported file whose id the place has
/// with other content (mitcad#4520, item 11): one choice for the whole
/// file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClashChoice {
    /// The place's size stays; the file's is not imported.
    KeepExisting,
    /// The file's content replaces the place's size, which keeps its id and
    /// gets a version above every version known for it.
    Replace,
    /// The file's size is added under an unused id.
    KeepBoth,
}

/// What an import does: the files to write (each its path and new text)
/// and the sizes by what happened to them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImportPlan {
    pub writes: Vec<(PathBuf, String)>,
    /// The new list's name, when sizes were added.
    pub new_list: Option<String>,
    /// Ids added (under their own id, or a new one for Keep both).
    pub added: Vec<String>,
    /// Ids replaced, with the version given.
    pub replaced: Vec<(String, u32)>,
    /// Ids whose content matched the place's (their version raised where
    /// the file's was higher).
    pub matched: Vec<String>,
    /// Ids that clashed and were left as they were (Keep existing).
    pub kept: Vec<String>,
    /// Ids that clash: the place has them with other content.
    pub clashes: Vec<String>,
}

/// Plans importing the list file `data` (`file` its path, for problems)
/// into `place` (its folder `folder`): checked whole first; nothing is
/// written here. `known` gives the versions known for an id of the place
/// besides the place's own (a design's saved copies), with their content.
/// Without `choice`, clashing ids fail the plan (listing them).
pub fn plan_import(
    place: &PlaceLibrary,
    folder: &Path,
    file: &Path,
    data: &[u8],
    choice: Option<ClashChoice>,
    known: &dyn Fn(&str) -> Vec<(u32, SizeContent)>,
) -> Result<ImportPlan, String> {
    let (name, sizes) = parse_list(file, data).map_err(|p| p.text())?;
    let mut plan = ImportPlan::default();
    // Every version known for an id: the place's, the session's and the
    // design's.
    let all_known = |id: &str| -> Vec<(u32, SizeContent)> {
        let mut out = known(id);
        out.extend(seen_versions(folder, id));
        if let Some((_, size)) = place.find(id) {
            out.push((size.version, size.content()));
        }
        out
    };
    // Conflicts first: the same id and version known with other content.
    for size in &sizes {
        let content = size.content();
        if let Some((_, other)) = all_known(&size.id)
            .into_iter()
            .find(|(v, c)| *v == size.version && !c.same(&content))
        {
            return Err(format!(
                "{} conflicts: version {} of its id is known with other values ({}); nothing was \
                 imported",
                size.designation, size.version, other.designation
            ));
        }
    }
    // The lists the import changes, by file: their sizes as they become.
    let mut changed: BTreeMap<PathBuf, (String, Vec<LibrarySize>)> = BTreeMap::new();
    let mut added: Vec<LibrarySize> = Vec::new();
    let mut taken: BTreeSet<String> = place.ids();
    taken.extend(sizes.iter().map(|s| s.id.clone()));
    let mut clashing = Vec::new();
    for size in &sizes {
        match place.find(&size.id) {
            None => added.push(size.clone()),
            Some((_, existing)) if existing.content().same(&size.content()) => {
                plan.matched.push(size.id.clone());
                if size.version > existing.version {
                    set_in(place, &mut changed, &size.id, |s| s.version = size.version);
                }
            }
            Some(_) => clashing.push(size.clone()),
        }
    }
    plan.clashes = clashing.iter().map(|s| s.id.clone()).collect();
    if !clashing.is_empty() {
        let Some(choice) = choice else {
            let names: Vec<&str> = clashing.iter().map(|s| s.designation.as_str()).collect();
            return Err(format!(
                "{} sizes of the file have the id of a size of {} with other values ({}): choose \
                 Keep existing, Replace or Keep both",
                clashing.len(),
                place.place.title(),
                names.join(", ")
            ));
        };
        for size in clashing {
            match choice {
                ClashChoice::KeepExisting => plan.kept.push(size.id.clone()),
                ClashChoice::Replace => {
                    let version = all_known(&size.id)
                        .iter()
                        .map(|(v, _)| *v)
                        .chain([size.version])
                        .max()
                        .unwrap_or(0)
                        + 1;
                    set_in(place, &mut changed, &size.id, |s| {
                        *s = LibrarySize {
                            version,
                            ..size.clone()
                        };
                    });
                    plan.replaced.push((size.id.clone(), version));
                }
                ClashChoice::KeepBoth => {
                    let id = new_id(|id| taken.contains(id));
                    taken.insert(id.clone());
                    added.push(LibrarySize { id, ..size });
                }
            }
        }
    }
    // The lists changed must still be valid: designations unique.
    for (file, (list_name, list_sizes)) in &changed {
        let mut designations = BTreeSet::new();
        for size in list_sizes {
            if !designations.insert(size.designation.as_str()) {
                return Err(format!(
                    "the import would give the list “{list_name}” two sizes designated {}; \
                     nothing was imported",
                    size.designation
                ));
            }
        }
        plan.writes
            .push((file.clone(), list_text(list_name, list_sizes)));
    }
    if !added.is_empty() {
        let list_name = place.free_list_name(&name);
        let path = new_list_file(folder, &list_name);
        plan.added = added.iter().map(|s| s.id.clone()).collect();
        plan.writes.push((path, list_text(&list_name, &added)));
        plan.new_list = Some(list_name);
    }
    Ok(plan)
}

/// Changes the size `id` of the list that holds it, in `changed` (the
/// list's sizes copied there first).
fn set_in(
    place: &PlaceLibrary,
    changed: &mut BTreeMap<PathBuf, (String, Vec<LibrarySize>)>,
    id: &str,
    change: impl FnOnce(&mut LibrarySize),
) {
    let Some((list, _)) = place.find(id) else {
        return;
    };
    let entry = changed
        .entry(list.file.clone())
        .or_insert_with(|| (list.name.clone(), list.sizes.clone()));
    if let Some(size) = entry.1.iter_mut().find(|s| s.id == id) {
        change(size);
    }
}

#[cfg(test)]
#[path = "thread_library_tests.rs"]
mod tests;
