// SPDX-License-Identifier: MIT
//! Releases of designs (mitcad#3548): a saved version of a design marked
//! as a release, the known production state, while work on the design
//! goes on.
//!
//! - **Record**: one small JSON file per release in the project's history,
//!   `.mitcad/releases/<id>.json` ([`ReleaseRecord`]), recorded as a
//!   version of its own when the release is marked; its `id` is the
//!   release's persistent identifier. One file per release, so that two
//!   working copies that mark releases meanwhile never conflict in a sync:
//!   each brings new files. A design's file and its versions stay as they
//!   are: marking writes nothing into the design, so the version numbers
//!   and the comparisons of Version History do not change.
//! - **Binding**: a release names the version it marks (the commit), the
//!   design's path in that version and the design file's blob there. A
//!   design's releases are those whose version is one of its history's
//!   versions under the same path, so a rename or move within the project
//!   (which the history follows) keeps them; a version whose commit a sync
//!   replayed (another id, the same content) is found by its path and
//!   blob. Each design of a project has releases of its own.
//! - **Current release**: the release marked last ([`ReleaseRecord::sequence`],
//!   one more than every release of the project had, then the time). Marking
//!   a version that has a release again makes that release the current
//!   one, under its own id and name; the others stay as they were.
//! - **A snapshot's release** ([`ProjectRepo::release_of`]): the release
//!   whose design file is the same content as the snapshot (a version, or
//!   the file in the folder), the current one among several; none for any
//!   other content, so a design changed since a release never shows that
//!   release. A released version restored is that content too: the numbers
//!   its next parameter, feature, occurrence and component take may differ
//!   (mitcad#6878, mitcad#6880).

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use gix::ObjectId;
use gix::bstr::ByteSlice;
use mitcad_model::file::parameter_numbers::same_but_next_numbers;
use serde::{Deserialize, Serialize};

use crate::{CommitOutcome, Identity, ProjectRepo, VcsError, Version, io_error};

/// Where a project's releases are recorded, relative to its folder.
pub const RELEASES_DIR: &str = ".mitcad/releases";
/// The `format` of a release's file.
const FORMAT: &str = "mitcad-release";
/// The longest name of a release, in characters.
pub const MAX_RELEASE_NAME: usize = 40;

/// A release as its file in the project's history records it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseRecord {
    pub format: String,
    pub version: u32,
    /// The persistent identifier: 12 hex digits, also the file's name.
    pub id: String,
    /// What drawings show (`R1`).
    pub name: String,
    /// The version marked: its commit, the design's path there and the
    /// design file's blob there.
    pub commit: String,
    pub path: String,
    pub blob: String,
    /// Who marked it (`Name <email>`) and when (seconds since 1970, UTC).
    pub marked_by: String,
    pub marked: i64,
    /// When it last became the current release, and its order among the
    /// project's releases: the highest is the newest.
    pub current_since: i64,
    pub sequence: u64,
}

impl ReleaseRecord {
    /// The order of becoming current: sequence, then time, then id.
    fn order(&self) -> (u64, i64, &str) {
        (self.sequence, self.current_since, &self.id)
    }

    /// The file's path, relative to the project.
    fn file(&self) -> String {
        format!("{RELEASES_DIR}/{}.json", self.id)
    }
}

/// A release of one design: its record and the version of the design's
/// history it marks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DesignRelease {
    pub id: String,
    pub name: String,
    /// The version's id in the history now (the record's commit, or the
    /// commit a sync replayed it as) and its number (v1 the oldest).
    pub version: String,
    pub number: usize,
    pub path: String,
    pub blob: String,
    pub marked_by: String,
    pub marked: i64,
    pub current_since: i64,
    /// Whether it is the design's current release.
    pub current: bool,
}

/// What marking a release did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MarkOutcome {
    pub release: DesignRelease,
    /// A new release (false: a release the version had became current
    /// again, or was current already).
    pub created: bool,
    /// The version recorded for it; None when nothing changed.
    pub commit: Option<String>,
    pub warnings: Vec<String>,
}

/// The time now, in seconds since 1970.
pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// A release's name as given, checked: not empty, short, one line.
fn checked_name(name: &str) -> Result<String, VcsError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(VcsError::Command("a release needs a name".to_owned()));
    }
    if name.chars().count() > MAX_RELEASE_NAME {
        return Err(VcsError::Command(format!(
            "a release's name is at most {MAX_RELEASE_NAME} characters long"
        )));
    }
    if name.chars().any(char::is_control) {
        return Err(VcsError::Command(
            "a release's name is one line of text".to_owned(),
        ));
    }
    Ok(name.to_owned())
}

impl ProjectRepo {
    /// Every release recorded in the latest version (HEAD), in the order
    /// they became current (the current one last); files that are not
    /// releases are left out.
    pub fn release_records(&self) -> Result<Vec<ReleaseRecord>, VcsError> {
        let Some(head) = self.head_commit()? else {
            return Ok(Vec::new());
        };
        let tree = self.repo.find_commit(head)?.tree_id()?.detach();
        let Some(folder) = self.tree_entry(tree, RELEASES_DIR)? else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for (name, (mode, id)) in self.entries(folder)? {
            if !mode.is_blob() || !name.to_str_lossy().ends_with(".json") {
                continue;
            }
            let data = self.repo.find_blob(id)?.take_data();
            if let Ok(record) = serde_json::from_slice::<ReleaseRecord>(&data)
                && record.format == FORMAT
                && format!("{}.json", record.id) == name.to_str_lossy()
            {
                out.push(record);
            }
        }
        out.sort_by(|a, b| a.order().cmp(&b.order()));
        Ok(out)
    }

    /// The releases of design file `file` (its path now), oldest first in
    /// the order they became current, the current one last and marked so.
    pub fn releases(&self, file: &Path) -> Result<Vec<DesignRelease>, VcsError> {
        let history = self.history(file)?;
        let records = self.release_records()?;
        Ok(design_releases(&history, &records))
    }

    /// The release that describes design file `file` as it is in version
    /// `rev`, or as the file in the folder is when `rev` is None: the
    /// design's release with the same content, the current one among
    /// several; None for content no release of the design has.
    pub fn release_of(
        &self,
        file: &Path,
        rev: Option<&str>,
    ) -> Result<Option<DesignRelease>, VcsError> {
        // Most projects have none: no history read then.
        let records = self.release_records()?;
        if records.is_empty() {
            return Ok(None);
        }
        let releases = design_releases(&self.history(file)?, &records);
        let found = self.mark_with_content(file, rev, &releases, |r| &r.blob)?;
        Ok(found.cloned())
    }

    /// The last of `marks` (releases or milestones of design file `file`,
    /// each with the blob of the version it marks) with the content the file
    /// has in version `rev`, or in the folder when `rev` is None.
    pub(crate) fn mark_with_content<'a, M>(
        &self,
        file: &Path,
        rev: Option<&str>,
        marks: &'a [M],
        blob_of: impl Fn(&M) -> &str,
    ) -> Result<Option<&'a M>, VcsError> {
        let blob = match rev {
            Some(rev) => {
                let commit = self.resolve_id(rev)?;
                let path = self.relative(file)?;
                let there = self.path_at(commit, file, &path)?;
                self.entry_at(commit, &there)?.map(|id| id.to_string())
            }
            None => self.status(file)?.file,
        };
        let Some(blob) = blob else {
            return Ok(None);
        };
        if let Some(mark) = marks.iter().rev().find(|mark| blob_of(mark) == blob) {
            return Ok(Some(mark));
        }
        // Restored over a later version with more in it.
        let content = match rev {
            Some(_) => self.blob_text(&blob),
            None => std::fs::read_to_string(self.root.join(self.relative(file)?)).ok(),
        };
        let Some(content) = content else {
            return Ok(None);
        };
        Ok(marks.iter().rev().find(|mark| {
            self.blob_text(blob_of(mark))
                .is_some_and(|text| same_but_next_numbers(&text, &content))
        }))
    }

    /// The text of a blob; None when it is not text or not there (a record
    /// names it by its id).
    pub(crate) fn blob_text(&self, blob: &str) -> Option<String> {
        let id = ObjectId::from_hex(blob.as_bytes()).ok()?;
        let data = self.repo.find_blob(id).ok()?.take_data();
        String::from_utf8(data).ok()
    }

    /// Marks version `rev` of design file `file` as a release named `name`
    /// (the next free `R<n>` of the design when None) and makes it the
    /// design's current release, recorded as a version by `author`. A
    /// version with a release already: that release becomes the current
    /// one again (its name stays; nothing is recorded when it is current
    /// already). The version must be one of the design's versions in its
    /// history, not one that deleted it.
    pub fn mark_release(
        &self,
        file: &Path,
        rev: &str,
        name: Option<&str>,
        author: &Identity,
    ) -> Result<MarkOutcome, VcsError> {
        let commit = self.resolve_id(rev)?.to_string();
        let history = self.history(file)?;
        let version = history.iter().find(|v| v.id == commit).ok_or_else(|| {
            VcsError::NotFound("that version is not a saved version of this design".to_owned())
        })?;
        let blob = version.blob.clone().ok_or_else(|| {
            VcsError::Command(
                "that version deleted the design: it has nothing to release".to_owned(),
            )
        })?;
        if let Some(reason) = self.why_not_commit()? {
            return Err(VcsError::Command(format!(
                "the release cannot be recorded: {reason}"
            )));
        }
        let records = self.release_records()?;
        let releases = design_releases(&history, &records);
        let sequence = records.iter().map(|r| r.sequence).max().unwrap_or(0) + 1;
        let time = now();
        // The version's newest release (two working copies may have marked
        // the same version meanwhile).
        let existing = releases.iter().rev().find(|r| r.version == commit);
        let (record, created, message) = match existing {
            Some(release) if release.current => {
                return Ok(MarkOutcome {
                    release: release.clone(),
                    created: false,
                    commit: None,
                    warnings: Vec::new(),
                });
            }
            Some(release) => {
                let mut record = records
                    .iter()
                    .find(|r| r.id == release.id)
                    .cloned()
                    .expect("a design's release has a record");
                record.current_since = time;
                record.sequence = sequence;
                let message = format!(
                    "Make release {} of {} current ({})",
                    record.name,
                    version.path,
                    &commit[..7]
                );
                (record, false, message)
            }
            None => {
                let name = match name.filter(|n| !n.trim().is_empty()) {
                    Some(name) => checked_name(name)?,
                    None => next_name(&releases),
                };
                if releases
                    .iter()
                    .any(|r| r.name.to_lowercase() == name.to_lowercase())
                {
                    return Err(VcsError::Command(
                        "another release of this design has that name".to_owned(),
                    ));
                }
                let id = self.new_record_id(&commit, &version.path, |id| {
                    records.iter().any(|r| r.id == id)
                })?;
                let message = format!("Release {name} of {} ({})", version.path, &commit[..7]);
                let record = ReleaseRecord {
                    format: FORMAT.to_owned(),
                    version: 1,
                    id,
                    name,
                    commit: commit.clone(),
                    path: version.path.clone(),
                    blob,
                    marked_by: author.to_string(),
                    marked: time,
                    current_since: time,
                    sequence,
                };
                (record, true, message)
            }
        };
        let target = self.root.join(record.file());
        let mut text = serde_json::to_string_pretty(&record).expect("serializable");
        text.push('\n');
        if let Some(folder) = target.parent() {
            std::fs::create_dir_all(folder).map_err(|e| io_error("make", folder, e))?;
        }
        mitcad_model::file::write_atomically(&target, text.as_bytes())
            .map_err(|e| io_error("write", &target, e))?;
        let outcome: CommitOutcome = self.commit(&[target], &message, author)?;
        if let Some(reason) = outcome.skipped {
            return Err(VcsError::Command(format!(
                "the release cannot be recorded: {reason}"
            )));
        }
        let mut records = records;
        records.retain(|r| r.id != record.id);
        records.push(record.clone());
        records.sort_by(|a, b| a.order().cmp(&b.order()));
        let release = design_releases(&history, &records)
            .into_iter()
            .find(|r| r.id == record.id)
            .expect("the release just marked is the design's");
        Ok(MarkOutcome {
            release,
            created,
            commit: outcome.commit,
            warnings: outcome.warnings,
        })
    }

    /// A new id for a record of version `commit` of `path`: 12 hex digits of
    /// a hash of both, the time and the process, none that is `taken`.
    pub(crate) fn new_record_id(
        &self,
        commit: &str,
        path: &str,
        taken: impl Fn(&str) -> bool,
    ) -> Result<String, VcsError> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let mut attempt = 0u32;
        loop {
            let seed = format!(
                "{commit}\n{path}\n{nanos}\n{}\n{attempt}",
                std::process::id()
            );
            let hash: ObjectId = gix::objs::compute_hash(
                self.repo.object_hash(),
                gix::objs::Kind::Blob,
                seed.as_bytes(),
            )?;
            let id = hash.to_hex_with_len(12).to_string();
            if !taken(&id) {
                return Ok(id);
            }
            attempt += 1;
        }
    }
}

/// The releases among `records` (in the order they became current) that
/// mark versions of the design whose history is `history` (newest first):
/// by the version's commit and path, else by the path and blob of a
/// version (a commit a sync replayed). The last is the current one.
pub(crate) fn design_releases(
    history: &[Version],
    records: &[ReleaseRecord],
) -> Vec<DesignRelease> {
    let count = history.len();
    let mut out: Vec<DesignRelease> = Vec::new();
    for record in records {
        let Some(index) = marked_version(history, &record.commit, &record.path, &record.blob)
        else {
            continue;
        };
        let version = &history[index];
        out.push(DesignRelease {
            id: record.id.clone(),
            name: record.name.clone(),
            version: version.id.clone(),
            number: count - index,
            path: version.path.clone(),
            blob: record.blob.clone(),
            marked_by: record.marked_by.clone(),
            marked: record.marked,
            current_since: record.current_since,
            current: false,
        });
    }
    if let Some(last) = out.last_mut() {
        last.current = true;
    }
    out
}

/// Where in `history` (newest first) the version is that a record marks:
/// the one of its commit and path, else the oldest with its path and blob (a
/// commit a sync replayed).
pub(crate) fn marked_version(
    history: &[Version],
    commit: &str,
    path: &str,
    blob: &str,
) -> Option<usize> {
    history
        .iter()
        .position(|v| v.id == commit && v.path == path)
        .or_else(|| {
            history
                .iter()
                .rposition(|v| v.path == path && v.blob.as_deref() == Some(blob))
        })
}

/// `R<n>`, n one more than the highest such name the design's releases
/// have (R1 for the first).
fn next_name(releases: &[DesignRelease]) -> String {
    let highest = releases
        .iter()
        .filter_map(|r| r.name.strip_prefix('R')?.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    format!("R{}", highest + 1)
}
