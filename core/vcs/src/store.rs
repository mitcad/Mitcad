// SPDX-License-Identifier: MIT
//! The B-rep store of an older version, read from its commit's tree, so
//! that the version opens without a checkout.

use std::io;

use gix::ObjectId;
use mitcad_model::drafting::save::ChunkStore;
use mitcad_model::file::{BREP_DIR, DRAFTING_DIR};
use mitcad_model::{BlobStore, Sha256};

use crate::VcsError;

/// The `.mitcad/brep` files of a version, as a [`BlobStore`] for
/// `Document::from_json_in`, with its `.mitcad/drafting` chunk files
/// (mitcad#4734). It cannot be written.
pub struct GitTreeStore<'repo> {
    repo: &'repo gix::Repository,
    /// The version's `.mitcad/brep` tree; None when it has none.
    store: Option<ObjectId>,
    /// Its files' name after their SHA-256.
    suffix: &'static str,
    /// The version's drafting chunk files.
    drafting: Option<Box<GitTreeStore<'repo>>>,
}

impl<'repo> GitTreeStore<'repo> {
    pub(crate) fn new(repo: &'repo gix::Repository, commit: ObjectId) -> Result<Self, VcsError> {
        let tree = repo.find_commit(commit)?.tree()?;
        let folder = |dir: &str| -> Result<Option<ObjectId>, VcsError> {
            Ok(tree
                .lookup_entry(dir.split('/'))?
                .filter(|entry| entry.mode().is_tree())
                .map(|entry| entry.object_id()))
        };
        let drafting = GitTreeStore {
            repo,
            store: folder(DRAFTING_DIR)?,
            suffix: ".json",
            drafting: None,
        };
        Ok(Self {
            repo,
            store: folder(BREP_DIR)?,
            suffix: ".brep.zlib",
            drafting: Some(Box::new(drafting)),
        })
    }

    /// The blob of the file of `sha256`.
    fn find(&self, sha256: &Sha256) -> io::Result<Option<ObjectId>> {
        let Some(store) = self.store else {
            return Ok(None);
        };
        let name = sha256.to_string();
        let file = format!("{name}{}", self.suffix);
        let tree = self.repo.find_tree(store).map_err(io::Error::other)?;
        let entry = tree
            .lookup_entry([&name[..2], file.as_str()])
            .map_err(io::Error::other)?;
        Ok(entry
            .filter(|entry| !entry.mode().is_tree())
            .map(|entry| entry.object_id()))
    }
}

impl BlobStore for GitTreeStore<'_> {
    fn get(&self, sha256: &Sha256) -> io::Result<Option<Vec<u8>>> {
        match self.find(sha256)? {
            Some(id) => Ok(Some(
                self.repo
                    .find_blob(id)
                    .map_err(io::Error::other)?
                    .take_data(),
            )),
            None => Ok(None),
        }
    }

    fn contains(&self, sha256: &Sha256) -> io::Result<bool> {
        Ok(self.find(sha256)?.is_some())
    }

    fn put(&self, _sha256: &Sha256, _content: &[u8]) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "the B-rep store of an older version cannot be written",
        ))
    }

    fn drafting_chunks(&self) -> Option<&dyn ChunkStore> {
        self.drafting.as_deref().map(|s| s as &dyn ChunkStore)
    }
}

impl ChunkStore for GitTreeStore<'_> {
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
