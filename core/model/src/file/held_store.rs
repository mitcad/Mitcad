// SPDX-License-Identifier: MIT
//! A project's store whose new files wait until the design file may be
//! written (mitcad#5718). A save into a project computes the design's text
//! with this store, asks the process's guard ([`super::check_design_write`],
//! mitcad#5703) and only then writes the B-rep files and the drawings'
//! drafting chunk files the text refers to, before the design file itself.
//! A refused save leaves no new file in the project's store; files the store
//! has already are read from it and never written again.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use mitcad_drafting::save::ChunkStore;

use super::project::{BlobStore, FsStore};
use crate::sha256::Sha256;

/// The files of one store in a folder that wait to be written.
#[derive(Debug)]
struct HeldFiles {
    store: FsStore,
    waiting: Mutex<BTreeMap<Sha256, Vec<u8>>>,
}

impl HeldFiles {
    fn new(store: FsStore) -> Self {
        Self {
            store,
            waiting: Mutex::new(BTreeMap::new()),
        }
    }

    fn waiting(&self) -> std::sync::MutexGuard<'_, BTreeMap<Sha256, Vec<u8>>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn read(&self, sha256: &Sha256) -> io::Result<Option<Vec<u8>>> {
        if let Some(content) = self.waiting().get(sha256) {
            return Ok(Some(content.clone()));
        }
        BlobStore::get(&self.store, sha256)
    }

    fn has(&self, sha256: &Sha256) -> io::Result<bool> {
        if self.waiting().contains_key(sha256) {
            return Ok(true);
        }
        BlobStore::contains(&self.store, sha256)
    }

    fn hold(&self, sha256: &Sha256, content: &[u8]) {
        self.waiting()
            .entry(*sha256)
            .or_insert_with(|| content.to_vec());
    }

    /// Writes the files that wait, each whole or not at all.
    fn write(&self) -> io::Result<()> {
        let waiting = std::mem::take(&mut *self.waiting());
        for (sha256, content) in &waiting {
            BlobStore::put(&self.store, sha256, content)?;
        }
        Ok(())
    }
}

impl ChunkStore for HeldFiles {
    fn get(&self, sha256: &Sha256) -> io::Result<Option<Vec<u8>>> {
        self.read(sha256)
    }

    fn contains(&self, sha256: &Sha256) -> io::Result<bool> {
        self.has(sha256)
    }

    fn put(&self, sha256: &Sha256, content: &[u8]) -> io::Result<()> {
        self.hold(sha256, content);
        Ok(())
    }
}

/// A project's B-rep store (with its drafting chunks' store beside it)
/// whose new files wait for [`HeldStore::write`].
#[derive(Debug)]
#[doc(hidden)]
pub struct HeldStore {
    brep: HeldFiles,
    drafting: Option<HeldFiles>,
}

impl HeldStore {
    pub(crate) fn new(store: FsStore) -> Self {
        let drafting = store.drafting_store().cloned().map(HeldFiles::new);
        Self {
            brep: HeldFiles::new(store),
            drafting,
        }
    }

    /// The folder of the B-rep files.
    pub(crate) fn dir(&self) -> &Path {
        self.brep.store.dir()
    }

    /// How many files wait to be written.
    #[cfg(test)]
    pub(crate) fn waiting(&self) -> usize {
        self.brep.waiting().len() + self.drafting.as_ref().map_or(0, |d| d.waiting().len())
    }

    /// Writes the files that wait: the B-rep files, then the drafting
    /// chunks. An error stops it; what was written stays (files nothing
    /// refers to yet, as after an interrupted save).
    pub(crate) fn write(&self) -> io::Result<()> {
        self.brep.write()?;
        match &self.drafting {
            Some(drafting) => drafting.write(),
            None => Ok(()),
        }
    }
}

impl BlobStore for HeldStore {
    fn get(&self, sha256: &Sha256) -> io::Result<Option<Vec<u8>>> {
        self.brep.read(sha256)
    }

    fn contains(&self, sha256: &Sha256) -> io::Result<bool> {
        self.brep.has(sha256)
    }

    fn put(&self, sha256: &Sha256, content: &[u8]) -> io::Result<()> {
        self.brep.hold(sha256, content);
        Ok(())
    }

    fn drafting_chunks(&self) -> Option<&dyn ChunkStore> {
        self.drafting.as_ref().map(|d| d as &dyn ChunkStore)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Files put wait (read back from the waiting ones) until written; a
    /// file the store has is not held again.
    #[test]
    fn files_wait_until_written() {
        let dir = crate::testing::unique_temp_dir("held-store");
        let brep = dir.join(".mitcad").join("brep");
        let store = FsStore::new(&brep);
        let there = Sha256::of(b"there");
        BlobStore::put(&store, &there, b"there").unwrap();
        let held = HeldStore::new(store.clone());
        let new = Sha256::of(b"new");
        assert!(!BlobStore::contains(&held, &new).unwrap());
        BlobStore::put(&held, &new, b"new").unwrap();
        assert!(BlobStore::contains(&held, &new).unwrap());
        assert_eq!(BlobStore::get(&held, &new).unwrap(), Some(b"new".to_vec()));
        assert!(BlobStore::contains(&held, &there).unwrap());
        let chunk = Sha256::of(b"chunk");
        let chunks = held
            .drafting_chunks()
            .expect("a project's store has drafting chunks");
        chunks.put(&chunk, b"chunk").unwrap();
        assert!(chunks.contains(&chunk).unwrap());
        assert_eq!(held.waiting(), 2);
        // Nothing in the folders yet.
        assert!(!BlobStore::contains(&store, &new).unwrap());
        let drafting = store.drafting_store().expect("beside the B-rep store");
        assert!(!BlobStore::contains(drafting, &chunk).unwrap());
        held.write().unwrap();
        assert_eq!(held.waiting(), 0);
        assert_eq!(BlobStore::get(&store, &new).unwrap(), Some(b"new".to_vec()));
        assert_eq!(
            BlobStore::get(drafting, &chunk).unwrap(),
            Some(b"chunk".to_vec())
        );
    }
}
