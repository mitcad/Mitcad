// SPDX-License-Identifier: MIT
//! The manifests of library versions, read once in the process
//! (mitcad#6629). A design with many parts of one library asks for the same
//! version's manifest once for each part, and the part picker once for each
//! picture; the parts library's manifest has some megabytes. A commit never
//! changes, so what was read of it is kept by its id, the last few asked
//! for. An updated library is another commit and is read anew.
//!
//! Only commits are kept: the folder of a library being made is read by
//! `publish` and `edit` from its files, each time. What the lists read of
//! the designs of a version is kept beside it ([`super::kept_designs`]).

use std::ops::Deref;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use gix::ObjectId;

use super::manifest::{LIBRARY_MANIFEST, Manifest, Problems, read_json};
use super::{LibraryRepo, not_found};
use crate::VcsError;

/// How many versions are kept: the newest ones of the few libraries a user
/// has, and one or two older ones that designs were made with.
pub(crate) const MOST_KEPT: usize = 8;

/// A library's manifest at a commit, with what is wrong with it.
#[derive(Debug)]
pub struct KeptManifest {
    manifest: Manifest,
    problems: OnceLock<Problems>,
}

impl KeptManifest {
    /// What is wrong with the manifest itself ([`Manifest::problems`]),
    /// checked the first time it is asked.
    pub fn problems(&self) -> &Problems {
        self.problems.get_or_init(|| self.manifest.problems())
    }
}

impl Deref for KeptManifest {
    type Target = Manifest;

    fn deref(&self) -> &Manifest {
        &self.manifest
    }
}

/// What was read of a commit: its manifest, or why its text is none; nothing
/// before the first read is done.
type Slot = Mutex<Option<Result<Arc<KeptManifest>, String>>>;

/// The manifests kept.
pub(crate) struct KeptManifests {
    slots: ByCommit<Slot>,
    /// How many manifests were read from a repository.
    #[cfg(test)]
    reads: std::sync::atomic::AtomicUsize,
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// What is kept of the last few versions asked for, the last one at the
/// end.
pub(super) struct ByCommit<T>(Mutex<Vec<(ObjectId, Arc<T>)>>);

impl<T: Default> ByCommit<T> {
    pub(super) const fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }

    /// The place of `commit`, now the last one asked for; None for one that
    /// has none.
    fn slot(&self, commit: ObjectId) -> Option<Arc<T>> {
        let mut slots = lock(&self.0);
        let at = slots.iter().position(|(id, _)| *id == commit)?;
        let kept = slots.remove(at);
        let slot = kept.1.clone();
        slots.push(kept);
        Some(slot)
    }

    /// The place of `commit`, now the last one asked for: a new one takes
    /// that of the one not asked for the longest.
    pub(super) fn make(&self, commit: ObjectId) -> Arc<T> {
        if let Some(slot) = self.slot(commit) {
            return slot;
        }
        let mut slots = lock(&self.0);
        // Another thread may have made it meanwhile.
        if let Some((_, slot)) = slots.iter().find(|(id, _)| *id == commit) {
            return slot.clone();
        }
        if slots.len() >= MOST_KEPT {
            slots.remove(0);
        }
        let slot = Arc::new(T::default());
        slots.push((commit, slot.clone()));
        slot
    }
}

impl KeptManifests {
    pub(crate) const fn new() -> Self {
        Self {
            slots: ByCommit::new(),
            #[cfg(test)]
            reads: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    /// The process's.
    #[cfg(not(test))]
    pub(crate) fn shared() -> &'static Self {
        static KEPT: KeptManifests = KeptManifests::new();
        &KEPT
    }

    /// The test's own: the tests of this crate run side by side in one
    /// process, and one that counts reads must not lose what it kept to
    /// another.
    #[cfg(test)]
    pub(crate) fn shared() -> &'static Self {
        thread_local! {
            static KEPT: &'static KeptManifests = Box::leak(Box::new(KeptManifests::new()));
        }
        KEPT.with(|kept| *kept)
    }

    #[cfg(test)]
    pub(crate) fn reads(&self) -> usize {
        self.reads.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The manifest at `commit`, a commit of `repo`. Threads that ask for
    /// the same version at the same time wait for one read; another version
    /// is not waited for. An error of the repository is not kept.
    pub(crate) fn read(
        &self,
        repo: &LibraryRepo,
        commit: ObjectId,
    ) -> Result<Arc<KeptManifest>, VcsError> {
        let none = || {
            not_found(format!(
                "version {} has no {LIBRARY_MANIFEST}: it is not a MitCad library",
                commit.to_hex_with_len(7)
            ))
        };
        let slot = match self.slots.slot(commit) {
            Some(slot) => slot,
            None => {
                // A repository of something else takes no library's place.
                if repo.blob_id(commit, LIBRARY_MANIFEST)?.is_none() {
                    return Err(none());
                }
                self.slots.make(commit)
            }
        };
        let mut kept = lock(&slot);
        if let Some(read) = &*kept {
            return read.clone().map_err(VcsError::File);
        }
        let data = repo.read(commit, LIBRARY_MANIFEST)?.ok_or_else(none)?;
        #[cfg(test)]
        self.reads
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let read = read_json(&data, LIBRARY_MANIFEST).map(|manifest| {
            Arc::new(KeptManifest {
                manifest,
                problems: OnceLock::new(),
            })
        });
        *kept = Some(read.clone());
        read.map_err(VcsError::File)
    }
}
