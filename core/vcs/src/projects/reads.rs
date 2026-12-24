// SPDX-License-Identifier: MIT
//! What a project's earlier reads found that still holds (mitcad#6128), so
//! that `project_tree` (`listing.rs`, and MitCad Cloud's working copies in
//! `core/cloud`) does not read everything again each time a list of
//! projects shows:
//!
//! - the history of HEAD's commit: every design's latest version and
//!   number. A commit never changes, so it holds while HEAD stays (never
//!   kept for a shallow clone, whose history grows under the same commit);
//! - the versions' ids, times and authors, by commit;
//! - how many versions HEAD and the remote-tracking reference are apart,
//!   while neither moved;
//! - the files' digests, while their size and modification time are the
//!   same. A file changed in the last seconds before it was read is not
//!   kept: another change in the same tick of its file system's clock would
//!   go unseen (git's rule for its index).
//!
//! Everything else (the folder's contents, the locks, the settings, the
//! ignore rules) is read each time. Kept for the process, and in the folder
//! [`keep_reads_in`] names (one file per project) for its next runs. That
//! folder is a cache: a file that is missing, damaged or another version's
//! is not used, and a failure to write one changes nothing.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mitcad_model::Sha256;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// How long before its read a file must have changed last for its digest to
/// be kept: more than the coarsest clock of a file system (FAT: 2 s).
const SETTLED: Duration = Duration::from_secs(3);

/// A design's latest version: how many it has and the newest's commit.
pub(super) type KeptVersion = (usize, String);

/// The latest versions as HEAD's commit gives them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct KeptHistory {
    pub head: String,
    /// More commits than the walk counts.
    pub truncated: bool,
    /// By the design's path.
    pub latest: BTreeMap<String, KeptVersion>,
}

/// How far HEAD and its remote-tracking reference are apart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct KeptCounts {
    local: String,
    remote: String,
    ahead: usize,
    behind: usize,
}

/// A file's digest and what the file was like when it was read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct KeptFile {
    size: u64,
    /// Nanoseconds since 1970.
    modified: u64,
    /// What the digest is of (`blob`: git's object, `sha256`: the content).
    kind: String,
    digest: String,
}

/// What is kept of one project.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// The application's version that wrote it: another may count or hash
    /// differently.
    made_by: String,
    root: String,
    history: Option<KeptHistory>,
    versions: BTreeMap<String, Value>,
    counts: Option<KeptCounts>,
    files: BTreeMap<String, KeptFile>,
}

/// Where the reads are kept on disk.
#[derive(Debug, Clone, Default)]
struct Place {
    folder: Option<PathBuf>,
    made_by: String,
}

/// The kept reads of the projects: the process's one, or a test's.
#[derive(Debug, Default)]
pub(crate) struct ReadStore {
    place: Mutex<Place>,
    kept: Mutex<HashMap<PathBuf, Arc<Kept>>>,
}

static SHARED: LazyLock<ReadStore> = LazyLock::new(ReadStore::default);

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Keeps the projects' reads in `folder` for the next runs of the
/// application's version `made_by` (None: for this process only, as
/// without a call).
pub fn keep_reads_in(folder: Option<PathBuf>, made_by: &str) {
    SHARED.keep_in(folder, made_by);
}

impl ReadStore {
    pub(crate) fn keep_in(&self, folder: Option<PathBuf>, made_by: &str) {
        *locked(&self.place) = Place {
            folder,
            made_by: made_by.to_owned(),
        };
    }

    /// The file of the project at `root`; None when nothing is kept on
    /// disk.
    fn file_of(place: &Place, root: &str) -> Option<PathBuf> {
        let name = Sha256::of(root.as_bytes()).to_string();
        Some(place.folder.as_ref()?.join(format!("{name}.json")))
    }

    fn read(place: &Place, root: &str) -> Option<Kept> {
        let data = fs::read(Self::file_of(place, root)?).ok()?;
        let kept: Kept = serde_json::from_slice(&data).ok()?;
        (kept.root == root && kept.made_by == place.made_by).then_some(kept)
    }

    /// Written beside and renamed, so that another process reads a whole
    /// file. A failure costs the next run a full read, nothing else.
    fn write(place: &Place, kept: &Kept) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let Some(file) = Self::file_of(place, &kept.root) else {
            return;
        };
        let (Some(folder), Ok(data)) = (file.parent(), serde_json::to_vec(kept)) else {
            return;
        };
        let temporary = folder.join(format!(
            ".reads.{}-{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let written = fs::create_dir_all(folder)
            .and_then(|()| fs::write(&temporary, data))
            .and_then(|()| fs::rename(&temporary, &file));
        if written.is_err() {
            let _ = fs::remove_file(&temporary);
        }
    }
}

/// One read of a project: what earlier reads found, and what this one uses
/// or finds, which [`ProjectReads::keep`] keeps in their place.
pub struct ProjectReads<'s> {
    store: &'s ReadStore,
    root: PathBuf,
    before: Arc<Kept>,
    now: Kept,
    files_read: usize,
    history_read: bool,
}

impl ProjectReads<'static> {
    /// A read of the project at `root`.
    pub fn open(root: &Path) -> Self {
        Self::open_in(&SHARED, root)
    }
}

impl<'s> ProjectReads<'s> {
    pub(crate) fn open_in(store: &'s ReadStore, root: &Path) -> Self {
        let place = locked(&store.place).clone();
        let empty = Kept {
            made_by: place.made_by.clone(),
            root: root.to_string_lossy().into_owned(),
            ..Kept::default()
        };
        let known = locked(&store.kept).get(root).cloned();
        let before = known.unwrap_or_else(|| {
            Arc::new(ReadStore::read(&place, &empty.root).unwrap_or_else(|| empty.clone()))
        });
        Self {
            store,
            root: root.to_path_buf(),
            before,
            now: empty,
            files_read: 0,
            history_read: false,
        }
    }

    /// The history as HEAD's commit `head` gives it, when it was read
    /// before.
    pub(super) fn history(&mut self, head: &str) -> Option<&KeptHistory> {
        let history = self.before.history.as_ref().filter(|h| h.head == head)?;
        self.now.history = Some(history.clone());
        self.now.history.as_ref()
    }

    /// The history was read; `kept` None when it may change under the same
    /// HEAD.
    pub(super) fn history_read(&mut self, kept: Option<KeptHistory>) {
        self.history_read = true;
        self.now.history = kept;
    }

    /// What was said of the version `commit` before.
    pub(super) fn version(&mut self, commit: &str) -> Option<Value> {
        if let Some(known) = self.now.versions.get(commit) {
            return Some(known.clone());
        }
        let known = self.before.versions.get(commit)?.clone();
        self.now.versions.insert(commit.to_owned(), known.clone());
        Some(known)
    }

    pub(super) fn keep_version(&mut self, commit: &str, described: &Value) {
        self.now
            .versions
            .insert(commit.to_owned(), described.clone());
    }

    /// The versions ahead and behind, when `local` and `remote` were
    /// counted before.
    pub(crate) fn counts(&mut self, local: &str, remote: &str) -> Option<(usize, usize)> {
        let counts = self
            .before
            .counts
            .as_ref()
            .filter(|c| c.local == local && c.remote == remote)?;
        self.now.counts = Some(counts.clone());
        Some((counts.ahead, counts.behind))
    }

    pub(crate) fn keep_counts(&mut self, local: &str, remote: &str, counts: (usize, usize)) {
        self.now.counts = Some(KeptCounts {
            local: local.to_owned(),
            remote: remote.to_owned(),
            ahead: counts.0,
            behind: counts.1,
        });
    }

    /// The digest of the file at `path` (relative to the project) that
    /// `metadata`, taken before this call, describes: the one an earlier
    /// read found while its size and modification time are the same, else
    /// `hash`'s, which reads the file (None: it cannot be read). `kind`
    /// tells the digests of different callers apart.
    pub fn digest(
        &mut self,
        path: &str,
        kind: &str,
        metadata: &Metadata,
        hash: impl FnOnce() -> Option<String>,
    ) -> Option<String> {
        let size = metadata.len();
        let changed = metadata.modified().ok();
        let modified = changed
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .and_then(|since| u64::try_from(since.as_nanos()).ok());
        if let Some(kept) = self.before.files.get(path)
            && kept.kind == kind
            && kept.size == size
            && Some(kept.modified) == modified
        {
            self.now.files.insert(path.to_owned(), kept.clone());
            return Some(kept.digest.clone());
        }
        let started = SystemTime::now();
        self.files_read += 1;
        let digest = hash()?;
        let settled = changed
            .and_then(|time| started.duration_since(time).ok())
            .is_some_and(|age| age >= SETTLED);
        if let Some(modified) = modified
            && settled
        {
            self.now.files.insert(
                path.to_owned(),
                KeptFile {
                    size,
                    modified,
                    kind: kind.to_owned(),
                    digest: digest.clone(),
                },
            );
        }
        Some(digest)
    }

    /// Ends the read: what it used and found is kept for the next one.
    /// What it had to read anew, for the answer's `read`: how many files'
    /// contents (`files`) and whether the history (`history`).
    pub fn keep(self) -> Value {
        let read = json!({"files": self.files_read, "history": self.history_read});
        let is_new = self.now != *self.before;
        let now = Arc::new(self.now);
        locked(&self.store.kept).insert(self.root, Arc::clone(&now));
        if is_new {
            let place = locked(&self.store.place).clone();
            ReadStore::write(&place, &now);
        }
        read
    }
}
