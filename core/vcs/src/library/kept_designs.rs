// SPDX-License-Identifier: MIT
//! What the lists of libraries read from the designs of a version, read
//! once in the process (mitcad#7269): a component's table, options, threads,
//! mount frames and sizes, by commit and component, for the few versions
//! whose manifests are kept ([`super::kept`]). Insert from Library asks for
//! one component at a time and comes back to it, and a Build command's
//! picker asks for the same candidates each time it opens. The version's
//! index ([`super::index`]) is read once as well.
//!
//! What is the user's own (My Part Numbers) and what is beside the clone
//! (the curated groups) are joined to the answers, never kept here. A
//! commit never changes; an updated library is another one. The folder of a
//! library being made is not read through this.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use gix::ObjectId;
use mitcad_model::DocState;

use super::index::{DesignRead, IndexedThreads, LIBRARY_INDEX, LibraryIndex};
use super::kept::{ByCommit, lock};
use super::manifest::{Manifest, ManifestComponent};
use super::numbers::{SizeNames, design_sizes, file_sizes};
use super::search::Texts;
use super::{LibraryRepo, api};

/// How much text the designs have whose whole states are kept for
/// `library_configure`: some two hundred of the parts library's. One asked
/// for after its state made room for others is read again.
const MOST_STATE_BYTES: usize = 16 << 20;
/// What a state counts at least: one of an index has little text.
const LEAST_STATE_BYTES: usize = 4 << 10;

/// A component's design as `library_configure` works its options out.
pub(super) struct DesignState {
    pub state: DocState,
    /// Of the design itself, with its features; else of the index.
    pub whole: bool,
    /// The index's threads.
    pub threads: Option<IndexedThreads>,
}

/// What was read, or that there is nothing to read; None before that.
type Once<T> = Mutex<Option<T>>;

/// A component of a version: by its id and its design's path.
type Key = (String, String);

#[derive(Default)]
struct KeptDesign {
    facts: Once<Option<Arc<api::DesignFacts>>>,
    sizes: Once<Arc<Vec<SizeNames>>>,
}

/// What is kept of one version.
#[derive(Default)]
pub(super) struct KeptVersion {
    index: Once<Arc<LibraryIndex>>,
    designs: Mutex<HashMap<Key, Arc<KeptDesign>>>,
    texts: Once<Arc<Vec<Texts>>>,
}

impl KeptVersion {
    fn design(&self, component: &ManifestComponent) -> Arc<KeptDesign> {
        lock(&self.designs)
            .entry((component.id.clone(), component.path.clone()))
            .or_default()
            .clone()
    }
}

struct KeptState {
    commit: ObjectId,
    key: Key,
    bytes: usize,
    state: Arc<DesignState>,
}

/// The designs kept.
pub(crate) struct KeptDesigns {
    versions: ByCommit<KeptVersion>,
    /// The states, the one asked for last at the end.
    states: Mutex<Vec<KeptState>>,
    /// How many designs were read from a repository.
    #[cfg(test)]
    reads: std::sync::atomic::AtomicUsize,
}

impl KeptDesigns {
    pub(crate) const fn new() -> Self {
        Self {
            versions: ByCommit::new(),
            states: Mutex::new(Vec::new()),
            #[cfg(test)]
            reads: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    /// The process's.
    #[cfg(not(test))]
    pub(crate) fn shared() -> &'static Self {
        static KEPT: KeptDesigns = KeptDesigns::new();
        &KEPT
    }

    /// The test's own, as the manifests' ([`super::kept::KeptManifests`]).
    #[cfg(test)]
    pub(crate) fn shared() -> &'static Self {
        thread_local! {
            static KEPT: &'static KeptDesigns = Box::leak(Box::new(KeptDesigns::new()));
        }
        KEPT.with(|kept| *kept)
    }

    #[cfg(test)]
    pub(crate) fn reads(&self) -> usize {
        self.reads.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn state(&self, commit: ObjectId, key: &Key, whole: bool) -> Option<Arc<DesignState>> {
        let mut states = lock(&self.states);
        let at = states
            .iter()
            .position(|k| k.commit == commit && k.key == *key && (k.state.whole || !whole))?;
        let kept = states.remove(at);
        let state = kept.state.clone();
        states.push(kept);
        Some(state)
    }

    fn keep_state(&self, commit: ObjectId, key: Key, read: DesignRead) -> Option<Arc<DesignState>> {
        let bytes = read.text_bytes().max(LEAST_STATE_BYTES);
        let state = Arc::new(read.into_state()?);
        let mut states = lock(&self.states);
        states.retain(|k| k.commit != commit || k.key != key || (k.state.whole && !state.whole));
        states.push(KeptState {
            commit,
            key,
            bytes,
            state: state.clone(),
        });
        let mut total: usize = states.iter().map(|k| k.bytes).sum();
        while total > MOST_STATE_BYTES && states.len() > 1 {
            total -= states.remove(0).bytes;
        }
        Some(state)
    }
}

/// The designs of a library's version, each read from the version's index
/// when that has it, else from its file, and kept.
pub(super) struct Designs<'a> {
    repo: &'a LibraryRepo,
    commit: ObjectId,
    kept: &'static KeptDesigns,
    version: Arc<KeptVersion>,
    /// No design is read: only what is kept and the index answer.
    unread_left: bool,
    /// Whether a design was asked for that was left unread for it.
    any_unread: Cell<bool>,
}

impl<'a> Designs<'a> {
    /// Those of `commit`, a version of the library `repo`.
    pub fn new(repo: &'a LibraryRepo, commit: ObjectId) -> Self {
        let kept = KeptDesigns::shared();
        Self {
            repo,
            commit,
            kept,
            version: kept.versions.make(commit),
            unread_left: false,
            any_unread: Cell::new(false),
        }
    }

    /// The same without reading a design: one that is neither kept nor in
    /// the index is left out, which [`Designs::any_unread`] tells.
    pub fn kept_only(repo: &'a LibraryRepo, commit: ObjectId) -> Self {
        Self {
            unread_left: true,
            ..Self::new(repo, commit)
        }
    }

    /// Whether [`Designs::kept_only`] left a design unread.
    pub fn any_unread(&self) -> bool {
        self.any_unread.get()
    }

    /// What the lists answer from a component's design; None when it cannot
    /// be read. Threads that ask for the same one wait for one read; an
    /// error of the repository is not kept.
    pub fn facts(&self, component: &ManifestComponent) -> Option<Arc<api::DesignFacts>> {
        let design = self.version.design(component);
        let mut facts = lock(&design.facts);
        if let Some(kept) = &*facts {
            return kept.clone();
        }
        let read = match self.indexed(component) {
            Some(read) => Some(read),
            None => self.file(component)?.and_then(|data| DesignRead::of(&data)),
        };
        let made = read.map(|read| {
            let made = Arc::new(api::DesignFacts::of(component, &read));
            *lock(&design.sizes) = Some(Arc::new(design_sizes(&read.json, component)));
            self.kept.keep_state(self.commit, key_of(component), read);
            made
        });
        *facts = Some(made.clone());
        made
    }

    /// A component's design for one reading of it, not kept here (mitcad#7161).
    pub fn read(&self, component: &ManifestComponent) -> Option<DesignRead> {
        self.indexed(component)
            .or_else(|| DesignRead::of(&self.file(component)??))
    }

    /// The same from the design's file, whatever the index has of it.
    pub fn read_whole(&self, component: &ManifestComponent) -> Option<DesignRead> {
        DesignRead::of(&self.file(component)??)
    }

    /// The state a component's options are worked out from: of the index
    /// when that has the design, unless the `whole` design is asked for.
    pub fn state(&self, component: &ManifestComponent, whole: bool) -> Option<Arc<DesignState>> {
        let key = key_of(component);
        if let Some(state) = self.kept.state(self.commit, &key, whole) {
            return Some(state);
        }
        let read = match self.indexed(component).filter(|_| !whole) {
            Some(read) => read,
            None => DesignRead::of(&self.file(component)??)?,
        };
        self.kept.keep_state(self.commit, key, read)
    }

    /// The designations of a component's sizes, which My Part Numbers are
    /// matched by; none for a design that cannot be read. Alone they need
    /// less of the design than [`Designs::facts`].
    pub fn sizes(&self, component: &ManifestComponent) -> Arc<Vec<SizeNames>> {
        let design = self.version.design(component);
        let mut sizes = lock(&design.sizes);
        if let Some(kept) = &*sizes {
            return kept.clone();
        }
        let read = match self.indexed(component) {
            Some(read) => design_sizes(&read.json, component),
            None => match self.file(component) {
                Some(data) => data
                    .and_then(|data| file_sizes(&data, component))
                    .unwrap_or_default(),
                None => return Arc::default(),
            },
        };
        sizes.insert(Arc::new(read)).clone()
    }

    /// What a search reads of the version's components (mitcad#7929), in the
    /// order of its `manifest`: made at the first search. Their sizes are the
    /// manifest's rows and those of the index; no design is opened for them.
    pub fn texts(&self, manifest: &Manifest) -> Arc<Vec<Texts>> {
        let mut texts = lock(&self.version.texts);
        if let Some(kept) = &*texts {
            return kept.clone();
        }
        let made = manifest
            .components
            .iter()
            .map(|c| {
                let table = self
                    .indexed(c)
                    .and_then(|read| api::design_table(&read.json));
                let sizes = table.map_or_else(Vec::new, |table| api::row_sizes(&table));
                Texts::of_component(manifest, c, &sizes)
            })
            .collect();
        texts.insert(Arc::new(made)).clone()
    }

    /// A component's design from the version's index: None when the index
    /// has none, or one of another file than the version's.
    fn indexed(&self, component: &ManifestComponent) -> Option<DesignRead> {
        let index = self.index();
        let entry = index.designs.get(&component.path)?;
        // (A piping component's design with its pipe ends, mitcad#7161.)
        let is_this = (component.parts.is_empty() || entry.frames.is_some())
            && (component.piping.is_none() || entry.pipe_ends.is_some())
            && matches!(self.repo.blob_id(self.commit, &component.path),
                        Ok(Some(id)) if id == entry.design);
        is_this.then(|| entry.read())
    }

    /// The version's index, read when the first design is asked for. A
    /// version without one, or with one this build does not read, is read
    /// from its designs.
    fn index(&self) -> Arc<LibraryIndex> {
        let mut index = lock(&self.version.index);
        if let Some(kept) = &*index {
            return kept.clone();
        }
        let Ok(data) = self.repo.read(self.commit, LIBRARY_INDEX) else {
            return Arc::default();
        };
        let read = data
            .and_then(|data| LibraryIndex::parse(&data).ok())
            .unwrap_or_default();
        index.insert(Arc::new(read)).clone()
    }

    /// The file of a component's design: `Some(None)` when the version has
    /// none, None when the repository did not give it or it is left unread.
    fn file(&self, component: &ManifestComponent) -> Option<Option<Vec<u8>>> {
        if self.unread_left {
            self.any_unread.set(true);
            return None;
        }
        #[cfg(test)]
        self.kept
            .reads
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.repo.read(self.commit, &component.path).ok()
    }
}

fn key_of(component: &ManifestComponent) -> Key {
    (component.id.clone(), component.path.clone())
}
