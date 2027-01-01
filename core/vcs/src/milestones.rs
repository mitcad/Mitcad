// SPDX-License-Identifier: MIT
//! Milestones of designs (mitcad#8118): a saved version of a design marked
//! as an important point of its development, with a name and a note, so that
//! it is found again.
//!
//! - **Record**: one small JSON file per milestone in the project's history,
//!   `.mitcad/milestones/<id>.json` ([`MilestoneRecord`]), as a release has
//!   one ([`crate::releases`]): marking, renaming and removing are versions
//!   of their own that change this file alone. The design's file, its
//!   versions and their numbers stay as they are, and two working copies
//!   that mark milestones meanwhile bring new files to a sync, never a
//!   conflict.
//! - **Binding**: the version, its path and its blob, followed as a
//!   release's are: through renames, moves and a sync's replay.
//! - **Apart from releases**: no milestone makes a version the current
//!   release or changes which release a content is.
//! - **A content's milestone**: that of a version or of the file in the
//!   folder ([`ProjectRepo::milestone_of`]), and that of the design a link
//!   took ([`ProjectRepo::milestone_of_link`]), whose file may have moved on
//!   since.

use std::path::Path;

use gix::bstr::ByteSlice;
use mitcad_model::file::{is_link_digest_of, parameter_numbers::same_but_next_numbers};
use serde::{Deserialize, Serialize};

use crate::releases::{marked_version, now};
use crate::{CommitOutcome, Identity, ProjectRepo, VcsError, Version, io_error};

/// Where a project's milestones are recorded, relative to its folder.
pub const MILESTONES_DIR: &str = ".mitcad/milestones";
/// The `format` of a milestone's file.
const FORMAT: &str = "mitcad-milestone";
/// The longest name of a milestone, in characters.
pub const MAX_MILESTONE_NAME: usize = 40;

/// A milestone as its file in the project's history records it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MilestoneRecord {
    pub format: String,
    pub version: u32,
    /// The persistent identifier: 12 hex digits, also the file's name.
    pub id: String,
    pub name: String,
    /// Empty without one; may have several lines.
    #[serde(default)]
    pub note: String,
    /// The version marked: its commit, the design's path there and the
    /// design file's blob there.
    pub commit: String,
    pub path: String,
    pub blob: String,
    /// Who marked it (`Name <email>`) and when (seconds since 1970, UTC).
    pub marked_by: String,
    pub marked: i64,
}

impl MilestoneRecord {
    /// The file's path, relative to the project.
    fn file(&self) -> String {
        format!("{MILESTONES_DIR}/{}.json", self.id)
    }

    fn text(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).expect("serializable");
        text.push('\n');
        text
    }
}

/// A milestone of one design: its record and the version of the design's
/// history it marks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DesignMilestone {
    pub id: String,
    pub name: String,
    pub note: String,
    /// The version's id in the history now (the record's commit, or the
    /// commit a sync replayed it as) and its number (v1 the oldest).
    pub version: String,
    pub number: usize,
    pub path: String,
    pub blob: String,
    pub marked_by: String,
    pub marked: i64,
}

/// What marking, renaming or removing a milestone did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MilestoneOutcome {
    /// The milestone as it is now; the one removed, as it was.
    pub milestone: DesignMilestone,
    /// The version recorded for it; None when nothing changed.
    pub commit: Option<String>,
    pub warnings: Vec<String>,
}

fn refused(reason: impl Into<String>) -> VcsError {
    VcsError::Command(reason.into())
}

/// A milestone's name as given, checked: not empty, short, one line, and
/// none of `others`, letter case aside.
fn checked_name<'a>(
    name: &str,
    mut others: impl Iterator<Item = &'a DesignMilestone>,
) -> Result<String, VcsError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(refused("a milestone needs a name"));
    }
    if name.chars().count() > MAX_MILESTONE_NAME {
        return Err(refused(format!(
            "a milestone's name is at most {MAX_MILESTONE_NAME} characters long"
        )));
    }
    if name.chars().any(char::is_control) {
        return Err(refused("a milestone's name is one line of text"));
    }
    if others.any(|m| m.name.to_lowercase() == name.to_lowercase()) {
        return Err(refused("another milestone of this design has that name"));
    }
    Ok(name.to_owned())
}

impl ProjectRepo {
    /// Every milestone recorded in the latest version (HEAD), by id; files
    /// that are not milestones are left out.
    pub fn milestone_records(&self) -> Result<Vec<MilestoneRecord>, VcsError> {
        let Some(head) = self.head_commit()? else {
            return Ok(Vec::new());
        };
        let tree = self.repo.find_commit(head)?.tree_id()?.detach();
        let Some(folder) = self.tree_entry(tree, MILESTONES_DIR)? else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for (name, (mode, id)) in self.entries(folder)? {
            if !mode.is_blob() || !name.to_str_lossy().ends_with(".json") {
                continue;
            }
            let data = self.repo.find_blob(id)?.take_data();
            if let Ok(record) = serde_json::from_slice::<MilestoneRecord>(&data)
                && record.format == FORMAT
                && format!("{}.json", record.id) == name.to_str_lossy()
            {
                out.push(record);
            }
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(out)
    }

    /// The milestones of design file `file` (its path now), that of the
    /// oldest version first.
    pub fn milestones(&self, file: &Path) -> Result<Vec<DesignMilestone>, VcsError> {
        // Most projects have none: no history read then.
        let records = self.milestone_records()?;
        if records.is_empty() {
            return Ok(Vec::new());
        }
        Ok(design_milestones(&self.history(file)?, &records))
    }

    /// The milestone that describes design file `file` as it is in version
    /// `rev` (that version's own first), or as the file in the folder is
    /// when `rev` is None: the design's milestone with the same content, of
    /// several the newest version's; None for content no milestone has.
    pub fn milestone_of(
        &self,
        file: &Path,
        rev: Option<&str>,
    ) -> Result<Option<DesignMilestone>, VcsError> {
        let milestones = self.milestones(file)?;
        if milestones.is_empty() {
            return Ok(None);
        }
        if let Some(rev) = rev {
            let commit = self.resolve_id(rev)?.to_string();
            if let Some(own) = milestones.iter().rev().find(|m| m.version == commit) {
                return Ok(Some(own.clone()));
            }
        }
        let found = self.mark_with_content(file, rev, &milestones, |m| &m.blob)?;
        Ok(found.cloned())
    }

    /// The milestone of design file `file` whose content a link took that
    /// recorded `digest` (the `links` query's), of several the newest
    /// version's. The file may have changed since the link took it.
    pub fn milestone_of_link(
        &self,
        file: &Path,
        digest: &str,
    ) -> Result<Option<DesignMilestone>, VcsError> {
        let mut texts = Vec::new();
        for milestone in self.milestones(file)?.into_iter().rev() {
            let Some(text) = self.blob_text(&milestone.blob) else {
                continue;
            };
            if is_link_digest_of(digest, &text) {
                return Ok(Some(milestone));
            }
            texts.push((milestone, text));
        }
        if texts.is_empty() {
            return Ok(None);
        }
        // Restored over a later version with more in it, as `release_of`.
        let now = std::fs::read_to_string(self.root.join(self.relative(file)?)).ok();
        let Some(now) = now.filter(|now| is_link_digest_of(digest, now)) else {
            return Ok(None);
        };
        Ok(texts
            .into_iter()
            .find(|(_, text)| same_but_next_numbers(text, &now))
            .map(|(milestone, _)| milestone))
    }

    /// Marks version `rev` of design file `file` as a milestone named
    /// `name`, with a `note` or an empty one, recorded as a version by
    /// `author`. The version must be one of the design's versions in its
    /// history, not one that deleted it, and have no milestone yet.
    pub fn mark_milestone(
        &self,
        file: &Path,
        rev: &str,
        name: &str,
        note: &str,
        author: &Identity,
    ) -> Result<MilestoneOutcome, VcsError> {
        let commit = self.resolve_id(rev)?.to_string();
        let history = self.history(file)?;
        let version = history.iter().find(|v| v.id == commit).ok_or_else(|| {
            VcsError::NotFound("that version is not a saved version of this design".to_owned())
        })?;
        let blob = version.blob.clone().ok_or_else(|| {
            refused("that version deleted the design: it has nothing to mark as a milestone")
        })?;
        let records = self.milestone_records()?;
        let milestones = design_milestones(&history, &records);
        if let Some(own) = milestones.iter().find(|m| m.version == commit) {
            return Err(refused(format!(
                "that version is the milestone “{}” already",
                own.name
            )));
        }
        let name = checked_name(name, milestones.iter())?;
        let id = self.new_record_id(&commit, &version.path, |id| {
            records.iter().any(|r| r.id == id)
        })?;
        let message = format!("Milestone {name} of {} ({})", version.path, &commit[..7]);
        let record = MilestoneRecord {
            format: FORMAT.to_owned(),
            version: 1,
            id,
            name,
            note: note.replace("\r\n", "\n").trim().to_owned(),
            commit,
            path: version.path.clone(),
            blob,
            marked_by: author.to_string(),
            marked: now(),
        };
        let outcome = self.record_milestone(&record, Some(&record.text()), &message, author)?;
        let milestone = design_milestones(&history, std::slice::from_ref(&record))
            .pop()
            .expect("the milestone just marked is the design's");
        Ok(MilestoneOutcome {
            milestone,
            commit: outcome.commit,
            warnings: outcome.warnings,
        })
    }

    /// Gives the milestone `id` of design file `file` another name; its
    /// note and the version it marks stay.
    pub fn rename_milestone(
        &self,
        file: &Path,
        id: &str,
        name: &str,
        author: &Identity,
    ) -> Result<MilestoneOutcome, VcsError> {
        let (mut record, mut milestone, others) = self.milestone_with_id(file, id)?;
        let name = checked_name(name, others.iter())?;
        if name == record.name {
            return Ok(MilestoneOutcome {
                milestone,
                commit: None,
                warnings: Vec::new(),
            });
        }
        let message = format!(
            "Rename milestone {} of {} to {name}",
            record.name, record.path
        );
        record.name.clone_from(&name);
        milestone.name = name;
        let outcome = self.record_milestone(&record, Some(&record.text()), &message, author)?;
        Ok(MilestoneOutcome {
            milestone,
            commit: outcome.commit,
            warnings: outcome.warnings,
        })
    }

    /// Removes the milestone `id` of design file `file`; the version it
    /// marked stays.
    pub fn remove_milestone(
        &self,
        file: &Path,
        id: &str,
        author: &Identity,
    ) -> Result<MilestoneOutcome, VcsError> {
        let (record, milestone, _) = self.milestone_with_id(file, id)?;
        let message = format!("Remove milestone {} of {}", record.name, record.path);
        let outcome = self.record_milestone(&record, None, &message, author)?;
        Ok(MilestoneOutcome {
            milestone,
            commit: outcome.commit,
            warnings: outcome.warnings,
        })
    }

    /// The record of the design's milestone `id`, the milestone and the
    /// design's others.
    fn milestone_with_id(
        &self,
        file: &Path,
        id: &str,
    ) -> Result<(MilestoneRecord, DesignMilestone, Vec<DesignMilestone>), VcsError> {
        let records = self.milestone_records()?;
        let mut others = design_milestones(&self.history(file)?, &records);
        let at = others.iter().position(|m| m.id == id);
        let record = records.into_iter().find(|r| r.id == id);
        match (at, record) {
            (Some(at), Some(record)) => Ok((record, others.remove(at), others)),
            _ => Err(VcsError::NotFound(
                "this design has no such milestone any more".to_owned(),
            )),
        }
    }

    /// Writes the record's file with `text`, or removes it without one, and
    /// records that as a version. When it cannot be recorded the folder is
    /// as before.
    fn record_milestone(
        &self,
        record: &MilestoneRecord,
        text: Option<&str>,
        message: &str,
        author: &Identity,
    ) -> Result<CommitOutcome, VcsError> {
        let not_recorded =
            |reason: &str| refused(format!("the milestone cannot be recorded: {reason}"));
        if let Some(reason) = self.why_not_commit()? {
            return Err(not_recorded(&reason));
        }
        let target = self.root.join(record.file());
        let before = std::fs::read(&target).ok();
        let put = |data: Option<&[u8]>| -> Result<(), VcsError> {
            let Some(data) = data else {
                return match std::fs::remove_file(&target) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                        Err(io_error("remove", &target, e))
                    }
                    _ => Ok(()),
                };
            };
            if let Some(folder) = target.parent() {
                std::fs::create_dir_all(folder).map_err(|e| io_error("make", folder, e))?;
            }
            mitcad_model::file::write_atomically(&target, data)
                .map_err(|e| io_error("write", &target, e))
        };
        put(text.map(str::as_bytes))?;
        let outcome = self
            .commit(std::slice::from_ref(&target), message, author)
            .and_then(|outcome| match outcome.skipped.as_deref() {
                Some(reason) => Err(not_recorded(reason)),
                None => Ok(outcome),
            });
        if outcome.is_err() {
            let _ = put(before.as_deref());
        }
        outcome
    }
}

/// The milestones among `records` that mark versions of the design whose
/// history is `history` (newest first), that of the oldest version first.
fn design_milestones(history: &[Version], records: &[MilestoneRecord]) -> Vec<DesignMilestone> {
    let mut out: Vec<DesignMilestone> = records
        .iter()
        .filter_map(|record| {
            let index = marked_version(history, &record.commit, &record.path, &record.blob)?;
            Some(DesignMilestone {
                id: record.id.clone(),
                name: record.name.clone(),
                note: record.note.clone(),
                version: history[index].id.clone(),
                number: history.len() - index,
                path: record.path.clone(),
                blob: record.blob.clone(),
                marked_by: record.marked_by.clone(),
                marked: record.marked,
            })
        })
        .collect();
    out.sort_by(|a, b| (a.number, a.marked, &a.id).cmp(&(b.number, b.marked, &b.id)));
    out
}
