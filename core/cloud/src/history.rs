// SPDX-License-Identifier: MIT
//! A moved project's saved versions that are not in MitCad Cloud yet
//! (mitcad#6491): Move to MitCad Cloud with all saved history that was
//! interrupted (the connection lost, the storage full, cancelled, MitCad
//! closed) goes on at the working copy's next upload.
//!
//! The folder's newest files are queued before the first saved version
//! goes, and the versions still to go are kept in the working copy's state,
//! brought up to date with each one stored. An upload sends them first, read
//! again from the local project, and then the queue: a design's older
//! versions can only go before its newest. Where they cannot go any more
//! (the local project is gone or its history rewritten, someone else saved
//! the design meanwhile, the service refuses one), the newest version goes
//! alone and the upload's answer names the design.

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::Path;

use mitcad_vcs::remote::Control;
use serde::{Deserialize, Serialize};

use crate::error::{CloudError, ErrorClass, Result};
use crate::http::Api;
use crate::workcopy::{
    Saved, Uploaded, WaitState, WorkingCopy, is_design, is_moved_path, local_history, now,
    sha256_hex,
};

/// The saved versions a move still has to upload, in the state file.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PendingHistory {
    /// The local project's folder, which keeps the versions.
    pub source: String,
    /// The part of it that moved (mitcad#2336), None the whole project.
    #[serde(default)]
    pub part: Option<String>,
    /// Project path → the SHA-256 of each saved version's content that is
    /// not stored yet, oldest first (never empty).
    pub files: BTreeMap<String, Vec<String>>,
    /// How many versions are stored.
    #[serde(default)]
    pub stored: usize,
    /// The designs whose versions could not go, to be told once.
    #[serde(default)]
    pub left_out: Vec<String>,
}

impl PendingHistory {
    /// The local project's path of the project path `path`.
    fn source_path(&self, path: &str) -> String {
        match self.part.as_deref() {
            None | Some("/") => path.to_owned(),
            Some(part) => format!("{part}/{path}"),
        }
    }

    /// The saved versions of `path` in the local project; None when they
    /// cannot be read.
    fn read(&self, path: &str) -> Option<Vec<Saved>> {
        let history = local_history(Path::new(&self.source), &[self.source_path(path)]).ok()?;
        history.into_iter().next().map(|(_, saved)| saved)
    }
}

/// Where the versions `waiting` are among a file's saved `contents`, in that
/// order: versions the local project got since the move are not among them.
/// None when its history does not hold them any more.
fn still_waiting(contents: &[String], waiting: &[String]) -> Option<Range<usize>> {
    if waiting.is_empty() {
        return None;
    }
    let at = contents
        .windows(waiting.len())
        .position(|window| window == waiting)?;
    Some(at..at + waiting.len())
}

/// Whether a failure holds for every file (offline, the storage full, the
/// sign-in ended, cancelled), so that the versions wait; any other is one
/// file's own refusal.
pub(crate) fn stops_every_file(class: ErrorClass) -> bool {
    !matches!(
        class,
        ErrorClass::NotFound
            | ErrorClass::Forbidden
            | ErrorClass::Locked
            | ErrorClass::LockRequired
            | ErrorClass::NotNewest
            | ErrorClass::NameTaken
            | ErrorClass::BadRequest
            | ErrorClass::TooLarge
            | ErrorClass::Invalid
    )
}

impl WorkingCopy {
    /// Notes the saved versions of a move (`history`, read from the local
    /// project `source` or its `part`) as not stored yet, before the first
    /// one goes.
    pub(crate) fn begin_history(
        &mut self,
        source: &Path,
        part: Option<&str>,
        history: &[(String, Vec<Saved>)],
    ) -> Result<()> {
        let files: BTreeMap<String, Vec<String>> = history
            .iter()
            .filter(|(path, saved)| is_moved_path(path) && !saved.is_empty())
            .map(|(path, saved)| {
                let contents: Vec<String> = saved.iter().map(|v| sha256_hex(&v.content)).collect();
                (path.clone(), contents)
            })
            .collect();
        let source = std::path::absolute(source).unwrap_or_else(|_| source.to_path_buf());
        self.update(|_, state| {
            state.history = Some(PendingHistory {
                source: source.to_string_lossy().into_owned(),
                part: part.map(str::to_owned),
                files,
                ..PendingHistory::default()
            });
            Ok(())
        })
    }

    /// The versions of `history` still to go, by file; with no move noted
    /// all of them. A file whose versions are not in `history` any more is
    /// left out.
    pub(crate) fn versions_to_go<'a>(
        &mut self,
        history: &[&'a (String, Vec<Saved>)],
    ) -> Result<Vec<(&'a str, &'a [Saved])>> {
        let mut to_go: Vec<(&'a str, &'a [Saved])> = Vec::new();
        for (path, saved) in history.iter().copied() {
            let Some(pending) = &self.state.history else {
                to_go.push((path.as_str(), saved.as_slice()));
                continue;
            };
            let Some(waiting) = pending.files.get(path) else {
                continue; // stored already
            };
            let contents: Vec<String> = saved.iter().map(|v| sha256_hex(&v.content)).collect();
            match still_waiting(&contents, waiting) {
                Some(versions) => to_go.push((path.as_str(), &saved[versions])),
                None => self.leave_history_out(path)?,
            }
        }
        Ok(to_go)
    }

    /// The next saved version of `path` is stored and recorded: the
    /// folder's own save, which waits behind it, goes on it, or waits no
    /// more when the last version is what the folder holds.
    pub(crate) fn saved_version_stored(&mut self, path: &str) -> Result<()> {
        self.update(|root, state| {
            let mut last = true;
            if let Some(pending) = &mut state.history {
                pending.stored += 1;
                if let Some(waiting) = pending.files.get_mut(path) {
                    if !waiting.is_empty() {
                        waiting.remove(0);
                    }
                    last = waiting.is_empty();
                }
                if last {
                    pending.files.remove(path);
                }
            }
            if let Some(entry) = state.files.get(path) {
                let held = std::fs::read(root.join(path)).map(|data| sha256_hex(&data));
                if last && held.is_ok_and(|sha| sha == entry.content_sha256) {
                    state.queue.retain(|w| w.path != path);
                } else if let Some(waiting) = state.queue.iter_mut().find(|w| w.path == path) {
                    waiting.file_id = Some(entry.file_id.clone());
                    waiting.base_version_id = entry.version_id.clone();
                }
            }
            state.last_upload = Some(now());
            state.last_failure = None;
            Ok(())
        })
    }

    /// The versions of `path` not stored yet cannot go: its newest goes
    /// alone. A design is named by the upload's answer.
    pub(crate) fn leave_history_out(&mut self, path: &str) -> Result<()> {
        self.update(|_, state| {
            if let Some(pending) = &mut state.history {
                pending.files.remove(path);
                if is_design(path) {
                    pending.left_out.push(path.to_owned());
                }
            }
            Ok(())
        })
    }

    /// The upload of the saved versions ended early at `path`: they and the
    /// folder's files wait for the next upload.
    pub(crate) fn history_stopped(&mut self, path: &str, error: &CloudError) -> Result<()> {
        self.update(|_, state| {
            if error.class != ErrorClass::Cancelled {
                state.last_failure = Some(error.class);
            }
            if error.class == ErrorClass::QuotaExceeded
                && let Some(waiting) = state.queue.iter_mut().find(|w| w.path == path)
            {
                waiting.state = WaitState::QuotaFull;
            }
            Ok(())
        })
    }

    /// The designs whose saved versions are not all stored yet.
    pub(crate) fn history_waiting(&self) -> Vec<&str> {
        self.state
            .history
            .iter()
            .flat_map(|pending| pending.files.keys())
            .map(String::as_str)
            .filter(|path| is_design(path))
            .collect()
    }

    /// Goes on with an interrupted move's saved versions, read again from
    /// the local project.
    fn resume_history(
        &mut self,
        api: &Api,
        control: Option<&Control>,
        client_name: &str,
    ) -> Result<()> {
        let Some(pending) = self.state.history.clone() else {
            return Ok(());
        };
        let mut history = Vec::new();
        for path in pending.files.keys() {
            match pending.read(path) {
                Some(saved) => history.push((path.clone(), saved)),
                None => self.leave_history_out(path)?,
            }
        }
        self.upload_history(api, &history, control, client_name)?;
        Ok(())
    }

    /// Uploads what waits: first the saved versions of an interrupted move
    /// (mitcad#6491), then the waiting saves (`upload_queue`).
    /// While saved versions wait, the saves wait behind them.
    pub fn upload(
        &mut self,
        api: &Api,
        control: Option<&Control>,
        client_name: &str,
    ) -> Result<Uploaded> {
        match self.resume_history(api, control, client_name) {
            Ok(()) => {}
            // The session refreshes its token and runs the upload again.
            Err(error)
                if matches!(error.class, ErrorClass::SignInEnded | ErrorClass::Cancelled) =>
            {
                return Err(error);
            }
            Err(error) => {
                return Ok(Uploaded {
                    stopped: Some(error),
                    ..Uploaded::default()
                });
            }
        }
        let mut uploaded = self.upload_queue(api, control, client_name)?;
        if let Some(done) = self.update(|_, state| Ok(state.history.take()))? {
            uploaded.history_versions = done.stored;
            uploaded.history_left_out = done.left_out;
        }
        Ok(uploaded)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contents(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|t| sha256_hex(t.as_bytes())).collect()
    }

    // The local project went on after the move: only the versions of the
    // move go; a rewritten history has them no more.
    #[test]
    fn only_the_moves_own_versions_go_on() {
        let saved = contents(&["one", "two", "three", "after the move"]);
        assert_eq!(
            still_waiting(&saved, &contents(&["two", "three"])),
            Some(1..3)
        );
        assert_eq!(still_waiting(&saved, &contents(&["two", "another"])), None);
        assert_eq!(
            still_waiting(&contents(&["three"]), &contents(&["two", "three"])),
            None
        );
        assert_eq!(still_waiting(&saved, &[]), None);
    }

    #[test]
    fn a_part_reads_its_own_folder() {
        let mut pending = PendingHistory::default();
        assert_eq!(pending.source_path("shade.mitcad"), "shade.mitcad");
        pending.part = Some("/".to_owned());
        assert_eq!(pending.source_path("shade.mitcad"), "shade.mitcad");
        pending.part = Some("parts".to_owned());
        assert_eq!(pending.source_path("shade.mitcad"), "parts/shade.mitcad");
    }
}
