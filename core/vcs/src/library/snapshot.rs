// SPDX-License-Identifier: MIT
//! A Community library's version from MitCad Cloud kept as a clone in the
//! library cache (mitcad#2776), so that a component inserted from it is
//! read, pinned and updated as every library component is.
//!
//! MitCad Cloud gives a library version as a snapshot of files (its
//! manifest, designs, previews and the B-rep files the designs refer to).
//! The snapshot becomes one commit of a bare repository at the cache's
//! folder of the library's address (`<service>/libraries/<id>`), tagged
//! `v<version>`; the default branch follows the newest version kept. The
//! commit is made the same on every computer (no parent, a fixed author,
//! the version's own time and a fixed message), so a design that pinned
//! it on one computer finds it after the same version is fetched on
//! another.

use std::path::PathBuf;

use gix::ObjectId;
use gix::objs::tree::EntryKind;
use gix::refs::Target;
use gix::refs::transaction::{Change, LogChange, PreviousValue, RefLog};

use super::manifest::{LIBRARY_MANIFEST, Manifest, valid_path};
use super::{LibraryCache, LibraryRepo, reference_edit, version_order};
use crate::VcsError;
use crate::remote::{check_url, https};

/// The most files a kept snapshot may have.
const MAX_SNAPSHOT_FILES: usize = 20_000;

/// A Community library's version kept in the cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptSnapshot {
    /// The clone's folder.
    pub dir: PathBuf,
    /// The version's commit (what a design pins).
    pub rev: String,
    /// The version's tag (`v1.2.0`).
    pub tag: String,
}

/// A Community library's version found in the cache (mitcad#4070): kept
/// before, so it is not downloaded again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedVersion {
    pub kept: KeptSnapshot,
    /// The version's manifest.
    pub manifest: Manifest,
    /// How many files the version's commit holds.
    pub files: usize,
}

impl LibraryCache {
    /// Keeps a library version given as files (`path` → bytes, the
    /// manifest among them) as a commit of the clone of `url`, tagged
    /// `v<version>`; `time` is the version's time (seconds since 1970).
    /// The clone is made when it is not there; a version kept before is
    /// kept again as the same commit. Paths must be inside the library
    /// (`/` between folders, no `..`).
    pub fn keep_snapshot(
        &self,
        url: &str,
        version: &str,
        time: i64,
        files: &[(String, Vec<u8>)],
    ) -> Result<KeptSnapshot, VcsError> {
        let url = check_url(url).map_err(|e| VcsError::Command(e.to_string()))?;
        let version = version.trim();
        if version.is_empty()
            || version.len() > 64
            || !version
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_'))
        {
            return Err(VcsError::Command(
                "the library version from MitCad Cloud is not a version".to_owned(),
            ));
        }
        if files.len() > MAX_SNAPSHOT_FILES {
            return Err(VcsError::Command(
                "the library version from MitCad Cloud has too many files".to_owned(),
            ));
        }
        if !files.iter().any(|(path, _)| path == LIBRARY_MANIFEST) {
            return Err(VcsError::Command(
                "the library version from MitCad Cloud has no manifest".to_owned(),
            ));
        }
        if let Some((path, _)) = files
            .iter()
            .find(|(path, _)| !valid_path(path) && !path.starts_with(".mitcad/brep/"))
        {
            return Err(VcsError::Command(format!(
                "the library version from MitCad Cloud names a file outside the library: {path}"
            )));
        }
        let dir = self.dir_for(&url);
        if !dir.join("HEAD").is_file() {
            std::fs::create_dir_all(&self.root)
                .map_err(|e| crate::io_error("make the folder", &self.root, e))?;
            https::init_bare(&dir, &url).map_err(|e| VcsError::Git(e.to_string()))?;
        }
        let repo = LibraryRepo::open(&dir)?;
        let empty = ObjectId::empty_tree(repo.repo.object_hash());
        let mut editor = repo.repo.edit_tree(empty)?;
        for (path, data) in files {
            let id = repo.repo.write_blob(data)?.detach();
            editor.upsert(path.as_str(), EntryKind::Blob, id)?;
        }
        let tree = editor.write()?.detach();
        let signature = gix::actor::Signature {
            name: "MitCad Cloud".into(),
            email: "community-library@mitcad.invalid".into(),
            time: gix::date::Time::new(time.max(0), 0),
        };
        let commit = gix::objs::Commit {
            tree,
            parents: Default::default(),
            author: signature.clone(),
            committer: signature,
            encoding: None,
            message: format!("Community library version {version}\n").into(),
            extra_headers: Vec::new(),
        };
        let id = repo.repo.write_object(&commit)?.detach();
        let tag = format!("v{version}");
        // The default branch follows the newest version kept.
        let newest = repo
            .tags()?
            .into_iter()
            .map(|(name, _)| name)
            .filter(|name| *name != tag)
            .max_by(|a, b| version_order(a, b));
        let mut edits = vec![reference_edit(
            &format!("refs/tags/{tag}"),
            update(Target::Object(id), "community library version"),
        )?];
        if newest
            .as_deref()
            .is_none_or(|newest| version_order(&tag, newest).is_ge())
        {
            edits.push(reference_edit(
                "refs/heads/main",
                update(Target::Object(id), "community library version"),
            )?);
        }
        repo.edit_references(edits)?;
        repo.set_head(Some("refs/heads/main"))?;
        Ok(KeptSnapshot {
            dir,
            rev: id.to_string(),
            tag,
        })
    }
}

impl LibraryCache {
    /// The version `version` of the library at `url` when it was kept
    /// before ([`LibraryCache::keep_snapshot`]: the clone's tag
    /// `v<version>`); None when it was not, or the clone cannot be read.
    pub fn kept_snapshot(&self, url: &str, version: &str) -> Option<CachedVersion> {
        let url = check_url(url).ok()?;
        let version = version.trim();
        if version.is_empty() {
            return None;
        }
        let dir = self.dir_for(&url);
        if !dir.join("HEAD").is_file() {
            return None;
        }
        let repo = LibraryRepo::open(&dir).ok()?;
        let tag = format!("v{version}");
        let name = format!("refs/tags/{tag}");
        let mut reference = repo.repo.try_find_reference(name.as_str()).ok()??;
        let id = reference.peel_to_id().ok()?.detach();
        let manifest = repo.manifest(id).ok()?;
        let files = repo.blob_count(id).ok()?;
        Some(CachedVersion {
            kept: KeptSnapshot {
                dir,
                rev: id.to_string(),
                tag,
            },
            manifest,
            files,
        })
    }
}

impl LibraryRepo {
    /// How many files commit `commit` holds, in all its folders.
    fn blob_count(&self, commit: ObjectId) -> Result<usize, VcsError> {
        let mut trees = vec![self.repo.find_commit(commit)?.tree()?.id];
        let mut count = 0;
        while let Some(id) = trees.pop() {
            let tree = self.repo.find_tree(id)?;
            for entry in tree.iter() {
                let entry = entry.map_err(|e| VcsError::Git(e.to_string()))?;
                if entry.mode().is_tree() {
                    trees.push(entry.object_id());
                } else if entry.mode().is_blob() {
                    count += 1;
                }
            }
        }
        Ok(count)
    }
}

fn update(new: Target, message: &str) -> Change {
    Change::Update {
        log: LogChange {
            mode: RefLog::AndReference,
            force_create_reflog: false,
            message: message.into(),
        },
        expected: PreviousValue::Any,
        new,
    }
}
