// SPDX-License-Identifier: MIT
//! The files of a project's stores that a design names, one list for every
//! way a design goes to MitCad Cloud and comes back (mitcad#6461): its
//! B-rep files (`.mitcad/brep`) and its drawings' 2D drafting
//! (`.mitcad/drafting`, mitcad#4734).
//!
//! They are never files of the project on the service, which takes designs
//! and a few files of MitCad's own only: each goes as a blob reference of
//! the design's version. A B-rep file goes as it is, zlib data named by the
//! SHA-256 of what it holds. A drafting file, plain JSON named by its own
//! SHA-256, goes as zlib data of it, so that both kinds are named by their
//! decompressed data. The service names a reference that way in a
//! publication's package, and an earlier MitCad, which knows B-rep files
//! only, gets the design as before and keeps the drafting in the B-rep
//! store, where [`place_drafting`] finds it.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use mitcad_model::file::{
    BREP_DIR, DRAFTING_DIR, FileError, brep_path, brep_references, chunk_path, drafting_references,
    write_atomically,
};
use mitcad_model::{BlobStore, FsStore, Sha256};

use crate::error::{CloudError, ErrorClass, Result};
use crate::workcopy::brep_name;

/// The most one drafting file holds, decompressed (one is a part of a
/// drawing's entities, far smaller).
const MAX_DRAFTING: usize = 1 << 30;

/// A file of a project's stores, by the SHA-256 it is named by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StoredFile {
    Brep(Sha256),
    Drafting(Sha256),
}

impl StoredFile {
    /// Its path in the project.
    pub(crate) fn path(self) -> String {
        match self {
            Self::Brep(sha256) => brep_path(&sha256),
            Self::Drafting(sha256) => chunk_path(&sha256),
        }
    }

    /// Its content in `store` (a project's folder or one of its saved
    /// versions); None when it is missing, cannot be read or, for a drafting
    /// file, is not the data it is named by.
    pub(crate) fn read(self, store: &dyn BlobStore) -> Option<Vec<u8>> {
        match self {
            Self::Brep(sha256) => store.get(&sha256).ok().flatten(),
            Self::Drafting(sha256) => store
                .drafting_chunks()
                .and_then(|chunks| chunks.get(&sha256).ok().flatten())
                .filter(|data| Sha256::of(data) == sha256),
        }
    }

    /// Its content as MitCad Cloud stores it (the module's text).
    pub(crate) fn pack(self, content: Vec<u8>) -> Vec<u8> {
        match self {
            Self::Brep(_) => content,
            Self::Drafting(_) => miniz_oxide::deflate::compress_to_vec_zlib(&content, 6),
        }
    }
}

/// The stores of the project in the folder `root`.
pub(crate) fn store_of(root: &Path) -> FsStore {
    FsStore::new(root.join(BREP_DIR))
}

/// Every stored file the design file `text` names, each once.
pub(crate) fn stored_files(text: &str) -> std::result::Result<Vec<StoredFile>, FileError> {
    let breps = brep_references(text)?.into_iter().map(StoredFile::Brep);
    let drafting = drafting_references(text)?
        .into_iter()
        .map(StoredFile::Drafting);
    Ok(breps.chain(drafting).collect())
}

/// Whether a project path is a file of its stores, which never goes as a
/// file of its own.
pub(crate) fn is_stored_path(path: &str) -> bool {
    [BREP_DIR, DRAFTING_DIR].iter().any(|dir| {
        path.strip_prefix(dir)
            .is_some_and(|rest| rest.starts_with('/'))
    })
}

/// The drafting files the design file `content` names; none for a file that
/// is no design MitCad reads (a download is kept as it is).
pub(crate) fn drafting_of(content: &[u8]) -> BTreeSet<Sha256> {
    std::str::from_utf8(content)
        .ok()
        .and_then(|text| drafting_references(text).ok())
        .unwrap_or_default()
}

/// A blob reference as MitCad Cloud stores it → the file of the project it
/// is and that file's content; `drafting` is what the design names
/// ([`drafting_of`]).
pub(crate) fn unpack(stored: Vec<u8>, drafting: &BTreeSet<Sha256>) -> Result<(String, Vec<u8>)> {
    let name = brep_name(&stored)?;
    if !drafting.contains(&name) {
        return Ok((brep_path(&name), stored));
    }
    let content = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&stored, MAX_DRAFTING)
        .map_err(|_| {
            CloudError::new(
                ErrorClass::Other,
                "a 2D drafting file from MitCad Cloud cannot be read",
            )
        })?;
    Ok((chunk_path(&name), content))
}

/// Puts the drafting files the design file `content` names into the
/// project's drafting store when they came into the B-rep store instead: a
/// publication's package names every blob reference as a B-rep file, and an
/// earlier MitCad kept what it fetched there.
pub(crate) fn place_drafting(root: &Path, content: &[u8]) -> Result<()> {
    let drafting = drafting_of(content);
    let store = store_of(root);
    for sha256 in &drafting {
        let full = root.join(chunk_path(sha256));
        if full.is_file() {
            continue;
        }
        let Some(stored) = StoredFile::Brep(*sha256).read(&store) else {
            continue;
        };
        if let Ok((_, data)) = unpack(stored, &drafting)
            && Sha256::of(&data) == *sha256
        {
            write_atomically(&full, &data)
                .map_err(|e| CloudError::io("cannot write a 2D drafting file", &e))?;
        }
    }
    Ok(())
}

/// Copies a local project's stores (its B-rep files and its drawings' 2D
/// drafting) into `dir`.
pub(crate) fn copy_stores(source: &Path, dir: &Path) -> Result<()> {
    let mut stack = vec![PathBuf::from(BREP_DIR), PathBuf::from(DRAFTING_DIR)];
    while let Some(relative) = stack.pop() {
        let Ok(entries) = fs::read_dir(source.join(&relative)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = relative.join(entry.file_name());
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => stack.push(path),
                Ok(kind) if kind.is_file() => {
                    let text = path.to_string_lossy().replace('\\', "/");
                    let data = fs::read(source.join(&path))
                        .map_err(|e| CloudError::io(&format!("cannot read {text}"), &e))?;
                    write_atomically(&dir.join(&path), &data)
                        .map_err(|e| CloudError::io(&format!("cannot write {text}"), &e))?;
                }
                _ => {}
            }
        }
    }
    Ok(())
}
