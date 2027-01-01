// SPDX-License-Identifier: MIT
//! A MitCad Cloud project's working copy: a folder laid out as any MitCad
//! project (`.mitcad/project.json`, the designs at their paths, the stores
//! `.mitcad/brep` and `.mitcad/drafting`), so the model's relative links
//! and stores work unchanged, plus its state in `.mitcad/local/cloud.json`,
//! which is never uploaded:
//!
//! - the service, space, project and account it belongs to;
//! - each file's id, the version the folder holds and the user's role;
//! - the files listed in the project that the user cannot read ("No
//!   access"): they are absent from the folder;
//! - the waiting uploads: a save is written locally at once and uploaded
//!   later ([`save`] queues, [`upload`] sends), so saving works offline and
//!   while the storage is full;
//! - the service's hash of each stored file the folder holds.
//!
//! A version on the service is a file's whole content: the design file is
//! its content blob, the B-rep files and the drawings' 2D drafting files it
//! names its blob references (`api/openapi.yaml`, "Store a new version";
//! `stores.rs`). The service never reads the files: it hashes, counts
//! and checks rights. A B-rep file is named by the SHA-256 of its
//! decompressed data (`brep_path`), the service's blob by that of its
//! stored bytes; downloads find a blob's name by decompressing it.
//!
//! A version that lost its race (someone saved first) is never merged: the
//! user chooses for the whole file ([`resolve`]). Only a design in which one
//! side changed nothing but what is hidden or shown (mitcad#7679) is not
//! asked about: the other side's is taken.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use mitcad_model::Sha256;
use mitcad_model::file::{FileExchange, PROJECT_MARKER, same_but_display, write_atomically};
use mitcad_vcs::library::manifest::LIBRARY_MANIFEST;
use mitcad_vcs::releases::RELEASES_DIR;
use mitcad_vcs::remote::Control;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::{CloudError, ErrorClass, Result};
use crate::history::{PendingHistory, stops_every_file};
use crate::http::{Api, Service};
use crate::project_files::{is_app_file, is_sent};
use crate::session;
use crate::stores::{self, StoredFile, copy_stores, stored_files};
use crate::types::{Resource, ResourceKind, Role, Version};

/// The working copy's state, relative to its folder.
pub const STATE_FILE: &str = ".mitcad/local/cloud.json";
/// Where a file the user replaced by someone else's version is kept.
pub const COPIES_DIR: &str = ".mitcad/local/cloud-copies";
const FORMAT: &str = "mitcad-cloud-working-copy";
/// The text of a new project's marker (as `Project::init` writes it).
pub(crate) const MARKER_TEXT: &str = "{\"format\": \"mitcad-project\", \"version\": 1}\n";
/// The largest file uploaded (the service's own limits are checked there).
const MAX_FILE: u64 = 2 << 30;
/// The project's picture, the Community's card (mitcad#2357): the app
/// writes it with each save that changes it. It uploads first among the
/// waiting files, so a save the Community lists has its picture; it is the
/// newest save's picture whoever saved, so it never asks the user a choice
/// (a lost race goes on the newest version, a file someone else holds or
/// that is gone is left to their save) and its edit lock is let go after
/// each version.
pub const PREVIEW_FILE: &str = ".mitcad/preview.png";

/// A file of the project the folder holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileEntry {
    pub file_id: String,
    /// The version the folder holds (None: none uploaded yet).
    pub version_id: Option<String>,
    #[serde(default)]
    pub number: u64,
    /// The service's hash of the folder's copy of that version.
    pub content_sha256: String,
    #[serde(default)]
    pub size: u64,
    pub role: Option<Role>,
    #[serde(default)]
    pub author_name: Option<String>,
    #[serde(default)]
    pub saved_at: Option<String>,
}

/// What the folder's file of a path was before the version it holds now: a
/// save made over that content goes on that version (`State::started_from`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Earlier {
    pub content_sha256: String,
    pub file_id: Option<String>,
    /// The version it was, or the one the user's save it was started from.
    pub version_id: Option<String>,
}

/// How many of them are kept for a path. Only those replaced between a
/// window's look at the file and its save matter: one, as a rule.
const KEPT_EARLIER: usize = 8;

/// What became of a waiting upload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitState {
    /// Waits for the next upload (offline, or not tried yet).
    Waiting,
    /// Someone else saved a newer version first: the user chooses.
    Conflict,
    /// Someone else holds the edit lock.
    Locked,
    /// The storage is full; it uploads when there is space.
    QuotaFull,
    /// The user has no Editor right on the file.
    Forbidden,
    /// The file was deleted in MitCad Cloud, or the user's access to it
    /// was removed: the user chooses (save as a new file, or keep it here
    /// only).
    Gone,
}

impl WaitState {
    /// Whether the save waits for the user's choice ([`Choice`]).
    fn needs_choice(self) -> bool {
        matches!(self, Self::Conflict | Self::Gone | Self::Forbidden)
    }
}

/// The newer version a lost race met.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Newer {
    pub version_id: String,
    pub number: u64,
    pub author_name: Option<String>,
    pub created_at: String,
}

/// A save not uploaded yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Waiting {
    pub path: String,
    /// None: a new file, created at its first upload.
    pub file_id: Option<String>,
    /// The version the user's changes started from (None: a new file).
    pub base_version_id: Option<String>,
    /// Saves since the last upload of the file (each save is one, though
    /// only the newest content is uploaded: a version is a whole file).
    pub saves: u64,
    pub size: u64,
    /// The first and the last save waiting (seconds since 1970, UTC).
    pub first_saved: u64,
    pub last_saved: u64,
    pub state: WaitState,
    #[serde(default)]
    pub newer: Option<Newer>,
    /// Who holds the lock (state `locked`).
    #[serde(default)]
    pub holder: Option<String>,
}

/// The state file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub format: String,
    pub version: u32,
    pub service: String,
    pub space_id: String,
    pub space_name: String,
    /// `personal` or `organisation`.
    #[serde(default)]
    pub space_kind: String,
    /// None for a file shared alone (its project is not readable).
    pub project_id: Option<String>,
    pub project_name: String,
    pub account_id: String,
    /// The user's role on the project (or the lone file).
    pub role: Option<Role>,
    /// The project's licence (an SPDX id) as the service has it.
    #[serde(default)]
    pub license: Option<String>,
    pub files: BTreeMap<String, FileEntry>,
    /// Paths listed in the project that the user cannot read, with their
    /// file ids.
    #[serde(default)]
    pub no_access: BTreeMap<String, String>,
    #[serde(default)]
    pub queue: Vec<Waiting>,
    /// The service's hash of a stored file (B-rep or 2D drafting) → its path
    /// in the folder.
    #[serde(default)]
    pub blobs: BTreeMap<String, String>,
    /// When the last upload finished (seconds since 1970, UTC).
    #[serde(default)]
    pub last_upload: Option<u64>,
    /// Why the last upload stopped (`network`, `quota_exceeded`, …), None
    /// when it went through.
    #[serde(default)]
    pub last_failure: Option<ErrorClass>,
    /// The folder was looked at once for the designs a move by an earlier
    /// MitCad left behind (mitcad#6664), so one put there by hand later is
    /// not taken for one of them. An earlier MitCad drops this when it
    /// writes the state, so the next one looks again.
    #[serde(default)]
    pub move_mended: bool,
    /// The drafting an earlier MitCad fetched into the B-rep store was put
    /// into the drafting store (mitcad#6461). An earlier MitCad drops this
    /// when it writes the state, so the next one looks again.
    #[serde(default)]
    pub drafting_placed: bool,
    /// The saved versions a move to MitCad Cloud still has to upload
    /// (mitcad#6491), None when none wait.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history: Option<PendingHistory>,
    /// What designs' files were before (mitcad#6895), the newest last. An
    /// earlier MitCad drops this when it writes the state: a save then goes
    /// on the version recorded, as it does there.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub earlier: BTreeMap<String, Vec<Earlier>>,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The service's hash of bytes.
pub fn sha256_hex(data: &[u8]) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, data);
    let mut out = String::with_capacity(64);
    for byte in digest.as_ref() {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// The SHA-256 a B-rep file is named by: of its zlib-decompressed data.
pub fn brep_name(stored: &[u8]) -> Result<Sha256> {
    use miniz_oxide::inflate::stream::{InflateState, inflate};
    use miniz_oxide::{DataFormat, MZFlush, MZStatus};
    let mut state = InflateState::new_boxed(DataFormat::Zlib);
    let mut input = stored;
    let mut output = vec![0u8; 64 * 1024];
    let mut context = ring::digest::Context::new(&ring::digest::SHA256);
    loop {
        let result = inflate(&mut state, input, &mut output, MZFlush::None);
        input = &input[result.bytes_consumed..];
        context.update(&output[..result.bytes_written]);
        match result.status {
            Ok(MZStatus::StreamEnd) => break,
            Ok(MZStatus::Ok) if result.bytes_consumed > 0 || result.bytes_written > 0 => {}
            _ => {
                return Err(CloudError::new(
                    ErrorClass::Other,
                    "a B-rep file from MitCad Cloud is not complete zlib data",
                ));
            }
        }
    }
    let digest = context.finish();
    let mut bytes = [0u8; 32];
    bytes.copy_from_slice(digest.as_ref());
    Ok(Sha256(bytes))
}

pub(crate) fn is_design(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("mitcad"))
}

/// Refuses a project's saved history when a saved version of a design
/// holds a chat conversation (mitcad#3289): versions are not changed to
/// take it out, as the version history's push refuses them too, so none
/// goes.
pub(crate) fn refuse_conversations<'a>(
    history: impl IntoIterator<Item = &'a (String, Vec<Saved>)>,
) -> Result<()> {
    let holds = history.into_iter().any(|(path, saved)| {
        is_design(path)
            && saved.iter().any(|version| {
                mitcad_model::file::conversation::has_conversation(&String::from_utf8_lossy(
                    &version.content,
                ))
            })
    });
    if holds {
        return Err(CloudError::invalid(
            "Nothing was uploaded: a saved version of the project holds a chat conversation that \
             was saved in a design file, and versions are never changed afterwards to take it out.",
        ));
    }
    Ok(())
}

/// A chat conversation saved in a design file of the folder, kept in a
/// single-file copy of the design outside the project before the folder's
/// file was written without it (mitcad#3620).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KeptConversation {
    /// The design's project path.
    pub path: String,
    /// Where the copy is.
    pub copy: String,
}

/// What [`WorkingCopy::save`] did.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Queued {
    /// The paths queued for upload.
    pub queued: Vec<String>,
    /// The conversations kept outside the project (mitcad#3620).
    pub kept: Vec<KeptConversation>,
}

/// A design file's `data` as MitCad Cloud gets it (mitcad#3289): without
/// the chat conversation a single-file design may have saved with it (a
/// design copied into the project's folder), the folder's file `full`
/// written so too, so that it matches the version uploaded. With `keep`
/// (the folder's own file, not a copy of one that keeps its own) the
/// conversation is first kept in a single-file copy of the design outside
/// the project (`conversation::keep_outside_project`, mitcad#3620, as
/// recording a local project's version does, mitcad#3472), returned with
/// the data; when no copy can be written, the file is left as it is and
/// not uploaded, the error saying why. A conversation that cannot be taken
/// out (the text is no JSON object) keeps the file from being uploaded.
fn without_conversation(
    path: &str,
    full: &Path,
    data: Vec<u8>,
    keep: bool,
) -> Result<(Vec<u8>, Option<KeptConversation>)> {
    use mitcad_model::file::conversation;
    let Ok(text) = std::str::from_utf8(&data) else {
        return Ok((data, None));
    };
    if !is_design(path) || !conversation::has_conversation(text) {
        return Ok((data, None));
    }
    let clean = conversation::without_conversation(text)
        .ok_or_else(|| {
            CloudError::invalid(format!(
                "{path} has a chat conversation saved in it that cannot be taken out, so it is \
                 not uploaded"
            ))
        })?
        .into_bytes();
    let kept = if keep {
        conversation::keep_outside_project(full, text)
            .map_err(|e| {
                CloudError::invalid(format!(
                    "{path} has a chat conversation saved in it that could not be kept in a copy \
                     outside the project, so it is not uploaded: {e}"
                ))
            })?
            .map(|copy| KeptConversation {
                path: path.to_owned(),
                copy: copy.to_string_lossy().into_owned(),
            })
    } else {
        None
    };
    write_atomically(full, &clean).map_err(|e| {
        CloudError::io(
            &format!("cannot write {path} without the chat conversation saved in it"),
            &e,
        )
    })?;
    Ok((clean, kept))
}

/// Whether a project path is one of the project's files on the service:
/// relative, `/`-separated, no `..`, and not the B-rep or the drafting store
/// (their files go as blob references), per-user state, caches, git or a
/// temporary file.
pub fn is_cloud_path(path: &str) -> bool {
    if path.is_empty()
        || path.len() > 1024
        || path.starts_with('/')
        || path.contains('\\')
        || path.contains('\0')
    {
        return false;
    }
    let parts: Vec<&str> = path.split('/').collect();
    if parts
        .iter()
        .any(|part| part.is_empty() || *part == "." || *part == "..")
    {
        return false;
    }
    let name = parts[parts.len() - 1];
    if name.starts_with('.') && name.ends_with(".tmp") {
        return false;
    }
    if parts[0] == ".git" {
        return false;
    }
    if parts[0] == ".mitcad" {
        return path == PROJECT_MARKER
            || !matches!(
                parts.get(1),
                Some(&("brep" | "drafting" | "local" | "cache")) | None
            );
    }
    true
}

/// Whether a project path goes to MitCad Cloud when a local project is
/// moved there (mitcad#2467): a design (`*.mitcad`) or a file MitCad itself
/// saves in every project (its marker and picture, `is_app_file`). Every
/// other file of the folder (a `.gitignore`, notes, exports) and of its
/// `.mitcad/` folder (the marks of its releases, mitcad#6480) stays on this
/// computer: the service refuses them.
pub fn is_moved_path(path: &str) -> bool {
    if !is_cloud_path(path) {
        return false;
    }
    if path.starts_with(".mitcad/") {
        return is_app_file(path);
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    is_design(name) && name.len() > ".mitcad".len()
}

/// Whether the local project at `source` holds a design to move (the part
/// `part`'s, with one: a top-level folder, "/" the files at its top).
pub(crate) fn has_design(source: &Path, part: Option<&str>) -> bool {
    scan(source).iter().any(|path| {
        !path.starts_with(".mitcad/")
            && match part {
                None => true,
                Some("/") => !path.contains('/'),
                Some(part) => path.starts_with(format!("{part}/").as_str()),
            }
    })
}

/// `path` inside `root`, checked.
pub(crate) fn inside(root: &Path, path: &str) -> Result<PathBuf> {
    if !is_cloud_path(path) && !stores::is_stored_path(path) && !path.starts_with(COPIES_DIR) {
        return Err(CloudError::invalid(format!(
            "not a path of the project: {path}"
        )));
    }
    let relative = Path::new(path);
    if relative
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(CloudError::invalid(format!(
            "not a path of the project: {path}"
        )));
    }
    Ok(root.join(relative))
}

/// The working copy at a folder.
pub struct WorkingCopy {
    pub root: PathBuf,
    pub state: State,
}

/// One change of a working copy's state at a time ([`WorkingCopy::update`]):
/// a window's save and an upload still under way each read, change and
/// write the state file.
static STATE_STEP: Mutex<()> = Mutex::new(());

/// A version stored on the service by an upload.
struct Sent {
    version: Version,
    size: u64,
    /// The service's hash of each stored file it refers to → its path.
    blobs: Vec<(String, String)>,
}

/// The save a choice is about, kept elsewhere before the folder's file is
/// replaced.
struct Own {
    data: Vec<u8>,
    /// How many saves waited then.
    saves: u64,
}

/// Whose design a lost race takes without asking (mitcad#7679).
enum Taken {
    Mine,
    Theirs,
}

/// A version's content and its stored files' names, downloaded: those files
/// are in the stores, the content is not written yet.
struct Fetched {
    data: Vec<u8>,
    blobs: Vec<(String, String)>,
}

impl State {
    fn waiting(&self, path: &str) -> Option<&Waiting> {
        self.queue.iter().find(|w| w.path == path)
    }

    fn waiting_mut(&mut self, path: &str) -> Option<&mut Waiting> {
        self.queue.iter_mut().find(|w| w.path == path)
    }

    /// Whether an update may take the folder's file of `path`, whose content
    /// is `data`, for the version it holds. A design that is not the version
    /// recorded is a save of the user's whose place in the queue is still to
    /// come: the app writes the file first (mitcad#6889). MitCad's own files
    /// (the marker, the project's picture) are nobody's save.
    fn is_version(&self, path: &str, data: &[u8]) -> bool {
        !is_design(path)
            || self
                .files
                .get(path)
                .is_some_and(|entry| entry.content_sha256 == sha256_hex(data))
    }

    /// Removes the folder's file of `path`, no file of the project any more,
    /// unless it is a save of the user's. False: it is, and stays, as does a
    /// file that cannot be read to tell.
    fn remove_version(&self, root: &Path, path: &str) -> bool {
        match look_at(root, path, |data| self.is_version(path, data)) {
            // One that cannot be removed is left behind.
            Ok(Some(file)) => file.remove().unwrap_or(true),
            Ok(None) | Err(_) => false,
        }
    }

    /// The folder holds `entry` of `path` now; what it held is remembered.
    fn put_entry(&mut self, path: &str, entry: FileEntry) {
        if let Some(before) = self.files.insert(path.to_owned(), entry) {
            self.remember_entry(path, before);
        }
    }

    /// `path` is no file of the project any more; what it was is remembered.
    fn drop_entry(&mut self, path: &str) {
        if let Some(before) = self.files.remove(path) {
            self.remember_entry(path, before);
        }
    }

    fn remember_entry(&mut self, path: &str, before: FileEntry) {
        self.remember(
            path,
            Earlier {
                content_sha256: before.content_sha256,
                file_id: Some(before.file_id),
                version_id: before.version_id,
            },
        );
    }

    fn remember(&mut self, path: &str, before: Earlier) {
        // A lone file not fetched yet has no content.
        if !is_design(path) || before.content_sha256.is_empty() {
            return;
        }
        let kept = self.earlier.entry(path.to_owned()).or_default();
        kept.retain(|earlier| earlier.content_sha256 != before.content_sha256);
        kept.push(before);
        if kept.len() > KEPT_EARLIER {
            kept.remove(0);
        }
    }

    /// The file and the version a save of `path` goes on: those recorded,
    /// or, when it was made over the content `from` and an update or a
    /// choice has replaced that since, those `from` was (mitcad#6895).
    fn started_from(&self, path: &str, from: Option<&str>) -> (Option<String>, Option<String>) {
        let known = self.files.get(path);
        if let Some(from) = from
            && known.is_none_or(|entry| entry.content_sha256 != from)
            && let Some(earlier) = self
                .earlier
                .get(path)
                .and_then(|kept| kept.iter().find(|earlier| earlier.content_sha256 == from))
        {
            return (earlier.file_id.clone(), earlier.version_id.clone());
        }
        (
            known.map(|entry| entry.file_id.clone()),
            known.and_then(|entry| entry.version_id.clone()),
        )
    }

    /// Records a save of `path`, made over the content `from` when that is
    /// known; whether it waits for an upload now.
    fn queue_save(
        &mut self,
        path: &str,
        sha256: &str,
        size: u64,
        time: u64,
        from: Option<&str>,
    ) -> bool {
        if let Some(waiting) = self.waiting_mut(path) {
            waiting.saves += 1;
            waiting.size = size;
            waiting.last_saved = time;
            // A file someone else holds may be free now; a full storage
            // may have room: the next upload tries again.
            if matches!(waiting.state, WaitState::Locked | WaitState::QuotaFull) {
                waiting.state = WaitState::Waiting;
            }
            return true;
        }
        let known = self.files.get(path);
        if known.is_some_and(|entry| entry.content_sha256 == sha256) {
            return false;
        }
        let (file_id, base_version_id) = self.started_from(path, from);
        let waiting = Waiting {
            path: path.to_owned(),
            file_id,
            base_version_id,
            saves: 1,
            size,
            first_saved: time,
            last_saved: time,
            state: WaitState::Waiting,
            newer: None,
            holder: None,
        };
        self.queue.push(waiting);
        true
    }

    /// The folder holds `version` of `path` now.
    fn record(&mut self, path: &str, file: &Resource, version: &Version, size: u64) {
        self.put_entry(
            path,
            FileEntry {
                file_id: file.id.clone(),
                version_id: Some(version.id.clone()),
                number: version.number,
                content_sha256: version.content.sha256.clone(),
                size,
                role: file.access,
                author_name: version.author_name.clone(),
                saved_at: Some(version.created_at.clone()),
            },
        );
        self.no_access.remove(path);
    }

    /// The save `waiting` (as the upload took it) is on the service: as the
    /// version `sent`, or as the one the folder held already (None). A save
    /// recorded since then goes on waiting, on that version.
    fn uploaded(&mut self, waiting: &Waiting, sent: Option<Sent>) {
        let path = &waiting.path;
        if let (Some(sent), Some(file_id)) = (sent, waiting.file_id.clone()) {
            self.blobs.extend(sent.blobs);
            let role = self.files.get(path).and_then(|e| e.role).or(self.role);
            self.put_entry(
                path,
                FileEntry {
                    file_id,
                    version_id: Some(sent.version.id),
                    number: sent.version.number,
                    content_sha256: sent.version.content.sha256,
                    size: sent.size,
                    role,
                    author_name: sent.version.author_name,
                    saved_at: Some(sent.version.created_at),
                },
            );
            self.last_upload = Some(now());
            self.last_failure = None;
        }
        let known = self.files.get(path);
        let file_id = known.map(|entry| entry.file_id.clone());
        let base = known.and_then(|entry| entry.version_id.clone());
        match self.waiting_mut(path) {
            Some(later) if later.saves > waiting.saves => {
                later.saves -= waiting.saves;
                later.first_saved = later.last_saved;
                later.file_id = file_id;
                later.base_version_id = base;
                later.state = WaitState::Waiting;
                later.newer = None;
                later.holder = None;
            }
            _ => self.queue.retain(|w| w.path != *path),
        }
    }
}

/// The folder's file of `path`, to be replaced or removed, when `known` says
/// of its content that it may be; a file that is gone may. A save written
/// from here on keeps the file all the same: the exchange then answers false
/// (mitcad#6889).
fn look_at(
    root: &Path,
    path: &str,
    known: impl FnOnce(&[u8]) -> bool,
) -> Result<Option<FileExchange>> {
    let full = inside(root, path)?;
    let file = FileExchange::begin(&full)
        .map_err(|e| CloudError::io(&format!("cannot read {path}"), &e))?;
    if file.current().is_some_and(|data| !known(data)) {
        return Ok(None);
    }
    #[cfg(test)]
    if let Some(step) = AFTER_LOOK.take() {
        step(&full);
    }
    Ok(Some(file))
}

/// Puts a downloaded version's content in the place of the file looked at;
/// false: it was saved since, and stays.
fn put_version(file: FileExchange, path: &str, data: &[u8]) -> Result<bool> {
    file.replace(data)
        .map_err(|e| CloudError::io(&format!("cannot write {path}"), &e))
}

/// What a test does with the file between its comparison and its exchange.
#[cfg(test)]
type AfterLook = Box<dyn FnOnce(&Path)>;

#[cfg(test)]
thread_local! {
    static AFTER_LOOK: std::cell::RefCell<Option<AfterLook>> =
        const { std::cell::RefCell::new(None) };
}

/// Runs `step` once, on this thread, after the next file was compared and
/// before it is replaced or removed.
#[cfg(test)]
pub(crate) fn after_next_look(step: impl FnOnce(&Path) + 'static) {
    AFTER_LOOK.set(Some(Box::new(step)));
}

fn stop_when_cancelled(control: Option<&Control>) -> Result<()> {
    if control.is_some_and(Control::is_cancelled) {
        return Err(CloudError::new(ErrorClass::Cancelled, "cancelled"));
    }
    Ok(())
}

impl WorkingCopy {
    /// The working copy whose folder is `root` (or contains it).
    pub fn find(dir: &Path) -> Result<Self> {
        for folder in dir.ancestors() {
            let file = folder.join(STATE_FILE);
            if file.is_file() {
                return Self::load(folder);
            }
        }
        Err(CloudError::invalid(
            "the folder is not a MitCad Cloud project on this computer",
        ))
    }

    pub fn load(root: &Path) -> Result<Self> {
        let file = root.join(STATE_FILE);
        let text = fs::read(&file)
            .map_err(|e| CloudError::io("cannot read the MitCad Cloud state", &e))?;
        let state: State = serde_json::from_slice(&text).map_err(|e| {
            CloudError::invalid(format!(
                "the MitCad Cloud state of the project is broken: {e}"
            ))
        })?;
        if state.format != FORMAT || state.version != 1 {
            return Err(CloudError::invalid(
                "the MitCad Cloud state was written by a newer MitCad",
            ));
        }
        let mut copy = Self {
            root: root.to_path_buf(),
            state,
        };
        copy.mend_queue();
        Ok(copy)
    }

    /// Lets an upload an earlier MitCad left stopped go on (mitcad#6480,
    /// mitcad#6461). It queued files the service refuses (a moved project's
    /// releases, its 2D drafting), which stopped everything behind them:
    /// they wait no more. With all saved history the move ended at the
    /// first of them, before the folder's designs were queued: those not in
    /// MitCad Cloud are queued now, once, also when a design was saved or
    /// uploaded there since (mitcad#6664). Only such a move left a project's
    /// releases in a working copy, so a design put into another folder by
    /// hand is never sent. Written with the state's next change.
    fn mend_queue(&mut self) {
        // A move of the newest versions queued the releases with every
        // design: none is missing.
        let all_queued = self
            .state
            .queue
            .iter()
            .any(|w| Path::new(&w.path).starts_with(RELEASES_DIR));
        let library = self.is_library();
        self.state.queue.retain(|w| is_sent(&w.path, library));
        if self.state.move_mended {
            return;
        }
        self.state.move_mended = true;
        if all_queued || self.state.project_id.is_none() || !self.root.join(RELEASES_DIR).is_dir() {
            return;
        }
        for path in scan(&self.root) {
            if self.state.queue.iter().any(|w| w.path == path) {
                continue;
            }
            let Ok(data) = fs::read(self.root.join(&path)) else {
                continue;
            };
            let uploaded = self
                .state
                .files
                .get(&path)
                .is_some_and(|entry| entry.content_sha256 == sha256_hex(&data));
            if !uploaded && !self.state.no_access.contains_key(&path) {
                let waiting = self.first_save(&path, data.len() as u64);
                self.state.queue.push(waiting);
            }
        }
    }

    /// Whether the project is a library's: it holds, or gets with the next
    /// upload, a library's manifest.
    fn is_library(&self) -> bool {
        self.state.files.contains_key(LIBRARY_MANIFEST)
            || self.state.queue.iter().any(|w| w.path == LIBRARY_MANIFEST)
    }

    /// The first waiting save of `path`, on the version the folder holds.
    fn first_save(&self, path: &str, size: u64) -> Waiting {
        let known = self.state.files.get(path);
        let time = now();
        Waiting {
            path: path.to_owned(),
            file_id: known.map(|entry| entry.file_id.clone()),
            base_version_id: known.and_then(|entry| entry.version_id.clone()),
            saves: 1,
            size,
            first_saved: time,
            last_saved: time,
            state: WaitState::Waiting,
            newer: None,
            holder: None,
        }
    }

    pub fn save_state(&self) -> Result<()> {
        let text = serde_json::to_vec_pretty(&self.state)
            .map_err(|e| CloudError::invalid(e.to_string()))?;
        write_atomically(&self.root.join(STATE_FILE), &text)
            .map_err(|e| CloudError::io("cannot write the MitCad Cloud state", &e))
    }

    /// Changes the state as it stands on the disk now, in one step that no
    /// other change comes between, and writes it when it changed. A
    /// transfer takes minutes when the service is slow: what it learned
    /// goes in by such steps, never by the state it began with, so that a
    /// save recorded meanwhile stays (mitcad#6484). Never held over a
    /// request. A `change` that fails leaves the state as it was.
    pub(crate) fn update<T>(
        &mut self,
        change: impl FnOnce(&Path, &mut State) -> Result<T>,
    ) -> Result<T> {
        let _step = STATE_STEP
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let before = Self::load(&self.root)?.state;
        let mut state = before.clone();
        let answer = change(&self.root, &mut state)?;
        let changed = state != before;
        self.state = state;
        if changed {
            self.save_state()?;
        }
        Ok(answer)
    }

    /// Drops a lone file's entry that never got its first version.
    pub(crate) fn drop_files_without_version(&mut self) -> Result<()> {
        self.update(|_, state| {
            state.files.retain(|_, entry| entry.version_id.is_some());
            Ok(())
        })
    }

    pub fn service(&self) -> Result<Service> {
        Service::parse(&self.state.service)
    }

    fn path_of(&self, path: &str) -> Result<PathBuf> {
        inside(&self.root, path)
    }

    /// The project path of a file given absolute or relative.
    pub fn relative(&self, path: &str) -> Result<String> {
        let given = Path::new(path);
        let relative = if given.is_absolute() {
            given
                .strip_prefix(&self.root)
                .map_err(|_| CloudError::invalid("the file is not in the project's folder"))?
                .to_path_buf()
        } else {
            given.to_path_buf()
        };
        let text = relative
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        if is_cloud_path(&text) {
            Ok(text)
        } else {
            Err(CloudError::invalid(format!(
                "not a file of the project: {text}"
            )))
        }
    }

    /// The file id of a path the service knows.
    pub fn file_id(&self, path: &str) -> Result<String> {
        let path = self.relative(path)?;
        if let Some(entry) = self.state.files.get(&path) {
            return Ok(entry.file_id.clone());
        }
        if let Some(id) = self.state.no_access.get(&path) {
            return Ok(id.clone());
        }
        if let Some(id) = self
            .state
            .queue
            .iter()
            .find(|w| w.path == path)
            .and_then(|w| w.file_id.clone())
        {
            return Ok(id);
        }
        Err(CloudError::new(
            ErrorClass::NotFound,
            "the file is not in MitCad Cloud yet",
        ))
    }

    /// The blobs (service hash, size, file) of the stored files a design
    /// file names: its B-rep files and its drawings' 2D drafting.
    fn references(&self, path: &str, content: &[u8]) -> Result<Vec<(String, u64, StoredFile)>> {
        if !is_design(path) {
            return Ok(Vec::new());
        }
        let text = std::str::from_utf8(content).map_err(|_| {
            CloudError::invalid(format!("{path} is not a design file MitCad reads"))
        })?;
        let files = stored_files(text).map_err(|e| {
            CloudError::invalid(format!("{path} is not a design file MitCad reads: {e}"))
        })?;
        let mut out = Vec::new();
        for file in files {
            let data = self.stored_blob(path, file)?;
            out.push((sha256_hex(&data), data.len() as u64, file));
        }
        Ok(out)
    }

    /// A stored file the design `path` names, as the service stores it.
    fn stored_blob(&self, path: &str, file: StoredFile) -> Result<Vec<u8>> {
        let content = file.read(&stores::store_of(&self.root)).ok_or_else(|| {
            CloudError::invalid(match file {
                StoredFile::Brep(_) => format!(
                    "the B-rep data {path} refers to is missing from the project's store"
                ),
                StoredFile::Drafting(_) => format!(
                    "the 2D drafting {path} refers to is missing from the project's store or damaged"
                ),
            })
        })?;
        Ok(file.pack(content))
    }

    /// Records saves of `paths` (absolute or relative) for upload: the
    /// paths queued (a file whose content equals the version the folder
    /// holds is not), and the chat conversations saved in design files of
    /// the folder that were kept in copies outside the project before the
    /// files were written without them (mitcad#3620: a folder of
    /// single-file designs made a MitCad Cloud project, a design file
    /// copied into the folder).
    pub fn save(&mut self, paths: &[String]) -> Result<Queued> {
        self.queue_saves(paths, true, None)
    }

    /// Records a save of `path` as [`WorkingCopy::save`] does, written over
    /// the content whose SHA-256 is `from`: what the window's design
    /// started from (also where its file was missing, mitcad#7035), or what
    /// the user agreed to overwrite. When an update
    /// or a choice replaced that content before the write, the save goes on
    /// the version it was, not on the one recorded since, so that its
    /// upload asks (mitcad#6895).
    pub fn save_over(&mut self, path: &str, from: &str) -> Result<Queued> {
        self.queue_saves(&[path.to_owned()], true, Some(from))
    }

    /// Records saves of `paths` as [`WorkingCopy::save`] does, of files
    /// copied into the folder from files that stay as they are (a local
    /// project moved, a design published, a library's files): a chat
    /// conversation saved in one is left out without a copy, as the file it
    /// was copied from keeps it. Returns the paths queued.
    pub fn save_copies(&mut self, paths: &[String]) -> Result<Vec<String>> {
        Ok(self.queue_saves(paths, false, None)?.queued)
    }

    fn queue_saves(&mut self, paths: &[String], keep: bool, from: Option<&str>) -> Result<Queued> {
        let mut saves = Vec::new();
        let mut kept_copies = Vec::new();
        let time = now();
        let paths = paths
            .iter()
            .map(|given| self.relative(given))
            .collect::<Result<Vec<String>>>()?;
        // A file the service refuses would stop every upload behind it.
        let library = self.is_library() || paths.iter().any(|path| path == LIBRARY_MANIFEST);
        if !paths.iter().all(|path| is_sent(path, library)) {
            return Err(CloudError::invalid(
                "only designs are saved in a MitCad Cloud project: another file stays on this \
                 computer",
            ));
        }
        for path in paths {
            let full = self.path_of(&path)?;
            let data =
                fs::read(&full).map_err(|e| CloudError::io(&format!("cannot read {path}"), &e))?;
            // A project's file holds no saved conversation (mitcad#3289);
            // the folder's own keeps it outside the project (mitcad#3620).
            let (data, kept) = without_conversation(&path, &full, data, keep)?;
            kept_copies.extend(kept);
            saves.push((path, sha256_hex(&data), data.len() as u64));
        }
        let queued = self.update(|_, state| {
            saves.retain(|(path, sha256, size)| state.queue_save(path, sha256, *size, time, from));
            Ok(saves.into_iter().map(|(path, _, _)| path).collect())
        })?;
        Ok(Queued {
            queued,
            kept: kept_copies,
        })
    }

    /// Downloads a version of `path`; the stored files it names go into the
    /// folder's stores, which only grow, its content stays for the caller to write
    /// ([`put_version`]).
    fn fetch_version(
        &self,
        api: &Api,
        path: &str,
        file_id: &str,
        version: &Version,
    ) -> Result<Fetched> {
        let mut blobs = Vec::new();
        let data = api.blob(file_id, &version.id, &version.content.sha256)?;
        if sha256_hex(&data) != version.content.sha256 {
            return Err(CloudError::new(
                ErrorClass::Other,
                format!("the download of {path} was damaged"),
            ));
        }
        let drafting = if is_design(path) {
            stores::drafting_of(&data)
        } else {
            BTreeSet::new()
        };
        for blob in &version.blob_refs {
            let known = self
                .state
                .blobs
                .get(&blob.sha256)
                .is_some_and(|local| self.root.join(local).is_file());
            if known {
                continue;
            }
            let stored = api.blob(file_id, &version.id, &blob.sha256)?;
            if sha256_hex(&stored) != blob.sha256 {
                return Err(CloudError::new(
                    ErrorClass::Other,
                    format!("a file {path} refers to was damaged in the download"),
                ));
            }
            let (relative, content) = stores::unpack(stored, &drafting)?;
            let full = self.path_of(&relative)?;
            if !full.is_file() {
                write_atomically(&full, &content)
                    .map_err(|e| CloudError::io("cannot write a file of the design", &e))?;
            }
            blobs.push((blob.sha256.clone(), relative));
        }
        // Drafting an earlier MitCad fetched into the B-rep store.
        stores::place_drafting(&self.root, &data)?;
        Ok(Fetched { data, blobs })
    }

    /// Brings the folder up to the service's newest versions: files with
    /// no waiting upload are replaced by newer versions, new ones are
    /// added, files deleted on the service or no longer readable are
    /// listed (and removed from the folder when they had no local change).
    /// Each file is written and recorded in one step, so a pull that stops
    /// half-way leaves a folder whose state is true (mitcad#6484); once
    /// cancelled it writes no further file. A design that is not the version
    /// recorded, or is saved while it is exchanged, is a save of the user's
    /// that is not queued yet: it stays, with its entry, so that the save
    /// goes on the version it started from and its upload asks
    /// (mitcad#6889).
    pub fn pull(&mut self, api: &Api, control: Option<&Control>) -> Result<Pulled> {
        if !self.state.drafting_placed {
            for path in self.state.files.keys().filter(|path| is_design(path)) {
                if let Ok(content) = self.path_of(path).map(fs::read)? {
                    stores::place_drafting(&self.root, &content)?;
                }
            }
            self.update(|_, state| {
                state.drafting_placed = true;
                Ok(())
            })?;
        }
        let mut project_now = None;
        let listing = match &self.state.project_id {
            Some(project) => {
                project_now = Some(api.resource(project)?);
                api.children(project)?
            }
            None => {
                let ids: Vec<String> = self
                    .state
                    .files
                    .values()
                    .map(|f| f.file_id.clone())
                    .collect();
                let mut listing = Vec::new();
                for id in ids {
                    match api.resource(&id) {
                        Ok(resource) => listing.push(resource),
                        Err(error) if error.class == ErrorClass::NotFound => {}
                        Err(error) => return Err(error),
                    }
                }
                listing
            }
        };
        let mut pulled = Pulled::default();
        let files: Vec<&Resource> = listing
            .iter()
            .filter(|r| r.kind == ResourceKind::File)
            .collect();
        let total = files.len();
        stop_when_cancelled(control)?;
        // What the listing alone tells: the rights, the files not readable
        // any more. A file's name is its path inside the project.
        (pulled.lost_access, pulled.kept) = self.update(|root, state| {
            if let Some(project) = project_now {
                state.role = project.access;
                state.license = project.licence;
            }
            let (mut lost, mut kept) = (Vec::new(), Vec::new());
            for file in files.iter().filter(|f| is_cloud_path(&f.name)) {
                if file.access.is_some_and(Role::can_read) {
                    if let Some(entry) = state.files.get_mut(&file.name) {
                        entry.role = file.access;
                    }
                    continue;
                }
                if state.waiting(&file.name).is_some() {
                    state.files.remove(&file.name);
                } else if state.files.contains_key(&file.name) {
                    if state.remove_version(root, &file.name) {
                        state.drop_entry(&file.name);
                        lost.push(file.name.clone());
                    } else {
                        kept.push(file.name.clone());
                    }
                }
                state.no_access.insert(file.name.clone(), file.id.clone());
            }
            Ok((lost, kept))
        })?;
        let mut listed = BTreeSet::new();
        for (index, file) in files.into_iter().enumerate() {
            stop_when_cancelled(control)?;
            let path = file.name.clone();
            if !is_cloud_path(&path) {
                pulled.skipped.push(path);
                continue;
            }
            listed.insert(path.clone());
            if !file.access.is_some_and(Role::can_read) {
                continue;
            }
            let Some(head) = &file.head_version_id else {
                continue;
            };
            let current = self
                .state
                .files
                .get(&path)
                .and_then(|e| e.version_id.clone());
            if current.as_deref() == Some(head.as_str()) || self.state.waiting(&path).is_some() {
                continue;
            }
            if let Some(control) = control {
                control.report(
                    &format!("Getting {} of {total} files", index + 1),
                    Some(((index * 100) / total.max(1)) as u8),
                );
            }
            let version = api.version(&file.id, head)?;
            let fetched = self.fetch_version(api, &path, &file.id, &version)?;
            stop_when_cancelled(control)?;
            let taken = self.update(|root, state| {
                // Saved here while it came: the save goes on top of the
                // version it started from, and its upload asks.
                if state.waiting(&path).is_some() {
                    return Ok(false);
                }
                // The same of a save whose place in the queue is still to
                // come: the file tells.
                let known = |data: &[u8]| data == fetched.data || state.is_version(&path, data);
                let Some(held) = look_at(root, &path, known)? else {
                    return Ok(false);
                };
                if !put_version(held, &path, &fetched.data)? {
                    return Ok(false);
                }
                state.blobs.extend(fetched.blobs);
                state.record(&path, file, &version, version.content.size);
                Ok(true)
            })?;
            if !taken {
                pulled.kept.push(path);
                continue;
            }
            if current.is_some() {
                pulled.updated.push(path);
            } else {
                pulled.added.push(path);
            }
        }
        // Files gone from the listing: deleted, moved, or no longer seen.
        if self.state.project_id.is_some() {
            let (removed, kept) = self.update(|root, state| {
                let gone: Vec<String> = state
                    .files
                    .keys()
                    .filter(|path| !listed.contains(*path))
                    .cloned()
                    .collect();
                let (mut removed, mut kept) = (Vec::new(), Vec::new());
                for path in gone {
                    if let Some(waiting) = state.waiting_mut(&path) {
                        waiting.state = WaitState::Gone;
                    } else if !state.remove_version(root, &path) {
                        // Its entry stays too: the save's upload finds the
                        // file gone and asks.
                        kept.push(path);
                        continue;
                    }
                    state.drop_entry(&path);
                    removed.push(path);
                }
                state.no_access.retain(|path, _| listed.contains(path));
                Ok((removed, kept))
            })?;
            pulled.removed = removed;
            pulled.kept.extend(kept);
        }
        pulled.no_access = self.state.no_access.keys().cloned().collect();
        Ok(pulled)
    }

    /// Uploads the waiting saves, oldest first: missing blobs, then each
    /// file's version on the version it started from. Stops at the first
    /// failure that holds for every file (offline, the storage full, the
    /// sign-in ended); a file's own refusal (a lost race, a lock, no
    /// right) waits for the user and the rest go on. What became of each
    /// file is recorded at once, into the state as it is by then: a save
    /// made while its file went waits for the next upload (mitcad#6484).
    pub(crate) fn upload_queue(
        &mut self,
        api: &Api,
        control: Option<&Control>,
        client_name: &str,
    ) -> Result<Uploaded> {
        let mut uploaded = Uploaded::default();
        let space = self.state.space_id.clone();
        let mut paths: Vec<String> = self.state.queue.iter().map(|w| w.path.clone()).collect();
        // The project's picture first (stable: the rest oldest first).
        paths.sort_by_key(|path| path != PREVIEW_FILE);
        let total = paths.len();
        for (index, path) in paths.into_iter().enumerate() {
            stop_when_cancelled(control)?;
            // As it is now, not as the upload began.
            self.state = Self::load(&self.root)?.state;
            let Some(mut waiting) = self.state.waiting(&path).cloned() else {
                continue;
            };
            if matches!(
                waiting.state,
                WaitState::Conflict | WaitState::Gone | WaitState::Forbidden
            ) {
                uploaded.held.push(path);
                continue;
            }
            if let Some(control) = control {
                control.report(
                    &format!("Uploading {} of {total} files", index + 1),
                    Some(((index * 100) / total.max(1)) as u8),
                );
            }
            match self.upload_one(api, &space, &mut waiting, client_name, &mut uploaded) {
                Ok(sent) => {
                    let stored = sent.is_some();
                    self.update(|_, state| {
                        state.uploaded(&waiting, sent);
                        Ok(())
                    })?;
                    if !stored {
                        continue;
                    }
                    if path == PREVIEW_FILE
                        && let Some(file_id) = &waiting.file_id
                    {
                        // Let go, so that the next save of anyone else in
                        // the project writes its picture (a failure here
                        // only waits for the lock's end).
                        let _ = api.release_lock(file_id, None, false);
                    }
                    uploaded.sent.push(path);
                }
                // The picture is left to the save that holds or removed
                // it (one that went on the newest version and still lost
                // too); a file gone is made again by the next save.
                Err(error)
                    if path == PREVIEW_FILE
                        && matches!(
                            error.class,
                            ErrorClass::NotNewest
                                | ErrorClass::Locked
                                | ErrorClass::Forbidden
                                | ErrorClass::NotFound
                        ) =>
                {
                    self.update(|_, state| {
                        state.queue.retain(|w| w.path != path);
                        if error.class == ErrorClass::NotFound {
                            state.files.remove(&path);
                        }
                        Ok(())
                    })?;
                }
                Err(error) => {
                    let held = match error.class {
                        ErrorClass::NotNewest => Some(WaitState::Conflict),
                        ErrorClass::Locked => Some(WaitState::Locked),
                        ErrorClass::Forbidden => Some(WaitState::Forbidden),
                        ErrorClass::NotFound => Some(WaitState::Gone),
                        ErrorClass::QuotaExceeded => Some(WaitState::QuotaFull),
                        _ => None,
                    };
                    // The storage full, offline, the sign-in ended: the
                    // rest would fail as it did.
                    let stops = matches!(held, None | Some(WaitState::QuotaFull));
                    self.update(|_, state| {
                        if let Some(entry) = state.waiting_mut(&path) {
                            entry.state = held.unwrap_or(entry.state);
                            entry.newer = waiting.newer;
                            entry.holder = waiting.holder;
                        }
                        if stops {
                            state.last_failure = Some(error.class);
                        }
                        Ok(())
                    })?;
                    if held.is_some() {
                        uploaded.held.push(path);
                    }
                    if stops {
                        uploaded.stopped = Some(error);
                        return Ok(uploaded);
                    }
                }
            }
        }
        Ok(uploaded)
    }

    /// Uploads the save `waiting`; a conversation kept outside the project
    /// and an edit lock taken on the way go to `uploaded` (also when the
    /// upload then fails). The
    /// version stored, None when the folder's file is the one it holds on
    /// the service already; `waiting` learns the file's id and what a
    /// refusal told (who saved first, who holds the lock).
    fn upload_one(
        &mut self,
        api: &Api,
        space: &str,
        waiting: &mut Waiting,
        client_name: &str,
        uploaded: &mut Uploaded,
    ) -> Result<Option<Sent>> {
        let path = waiting.path.clone();
        let full = self.path_of(&path)?;
        let meta =
            fs::metadata(&full).map_err(|e| CloudError::io(&format!("cannot read {path}"), &e))?;
        if meta.len() > MAX_FILE {
            return Err(CloudError::new(
                ErrorClass::QuotaExceeded,
                format!("{path} is too large"),
            ));
        }
        let data =
            fs::read(&full).map_err(|e| CloudError::io(&format!("cannot read {path}"), &e))?;
        // Changed since it was queued: still no saved conversation goes
        // (mitcad#3289), and the folder's file keeps it outside the project
        // (mitcad#3620).
        let (data, kept_copy) = without_conversation(&path, &full, data, true)?;
        uploaded.kept.extend(kept_copy);
        let content = sha256_hex(&data);
        let references = self.references(&path, &data)?;
        // A save made while the upload before went, which had read its
        // content already: nothing new to send.
        if self.state.files.get(&path).is_some_and(|known| {
            known.version_id.is_some()
                && known.version_id == waiting.base_version_id
                && known.content_sha256 == content
        }) {
            return Ok(None);
        }
        // The file: created at its first upload.
        let file_id = match waiting.file_id.clone() {
            Some(id) => id,
            None => {
                let parent = self.state.project_id.clone().ok_or_else(|| {
                    CloudError::new(
                        ErrorClass::Forbidden,
                        "new files cannot be added to a file shared alone",
                    )
                })?;
                let created = match api.create_resource(&parent, "file", &path) {
                    Ok(created) => created,
                    // Someone else made the same path first: its newest
                    // version is the one to compare with.
                    Err(error) if error.class == ErrorClass::NameTaken => api
                        .children(&parent)?
                        .into_iter()
                        .find(|r| r.kind == ResourceKind::File && r.name == path)
                        .ok_or(error)?,
                    Err(error) => return Err(error),
                };
                waiting.file_id = Some(created.id.clone());
                self.update(|_, state| {
                    if let Some(entry) = state.waiting_mut(&path) {
                        entry.file_id = Some(created.id.clone());
                    }
                    Ok(())
                })?;
                created.id
            }
        };
        let mut blobs = vec![(content.clone(), data.len() as u64)];
        blobs.extend(references.iter().map(|(sha, size, _)| (sha.clone(), *size)));
        let missing = api.missing_blobs(space, &blobs)?;
        for blob in &missing.missing {
            let bytes = if blob.sha256 == content {
                data.clone()
            } else {
                let file = references
                    .iter()
                    .find(|(sha, _, _)| *sha == blob.sha256)
                    .map(|(_, _, file)| *file)
                    .ok_or_else(|| {
                        CloudError::new(
                            ErrorClass::Other,
                            "MitCad Cloud asked for a blob MitCad did not send",
                        )
                    })?;
                self.stored_blob(&path, file)?
            };
            api.upload_blob(space, blob, bytes)?;
        }
        let refs: Vec<String> = references.iter().map(|(sha, _, _)| sha.clone()).collect();
        let base = waiting.base_version_id.clone();
        let version = match api.create_version(&file_id, base.as_deref(), &content, &refs, "") {
            Err(error) if error.class == ErrorClass::LockRequired => {
                // Saving needs the edit lock: take it when nobody holds it.
                api.acquire_lock(&file_id, client_name, false)?;
                if path != PREVIEW_FILE {
                    uploaded.locks.push(path.clone());
                }
                api.create_version(&file_id, base.as_deref(), &content, &refs, "")
            }
            other => other,
        };
        let version = match version {
            Ok(version) => version,
            Err(error) if error.class == ErrorClass::NotNewest => {
                match api.versions(&file_id, 1)?.into_iter().next() {
                    // The newest version is this very content: an upload
                    // whose answer never came (MitCad ended meanwhile, the
                    // connection broke; mitcad#6484). It is stored, and
                    // there is nothing to choose.
                    Some(newest) if newest.content.sha256 == content => newest,
                    // The project's picture is the newest save's: on
                    // whoever's version came first, never a choice.
                    newest if path == PREVIEW_FILE => {
                        let newest = newest.map(|v| v.id);
                        api.create_version(&file_id, newest.as_deref(), &content, &refs, "")?
                    }
                    newest => {
                        let taken = newest.as_ref().and_then(|newest| {
                            self.taken_unasked(api, &path, &file_id, base.as_deref(), newest, &data)
                        });
                        match (taken, &newest) {
                            // On theirs, which hides or shows something else.
                            (Some(Taken::Mine), Some(newest)) => {
                                let sent = api.create_version(
                                    &file_id,
                                    Some(&newest.id),
                                    &content,
                                    &refs,
                                    "",
                                )?;
                                return Ok(Some(Self::sent(sent, data.len(), references)));
                            }
                            (Some(Taken::Theirs), _) => {
                                self.keep_copy(&path, &data)?;
                                let own = Own {
                                    data,
                                    saves: waiting.saves,
                                };
                                if !self.take_newest(api, &path, Some(&file_id), &own, None)? {
                                    uploaded.taken.push(path);
                                }
                                return Ok(None);
                            }
                            _ => {}
                        }
                        if let Some(newest) = newest {
                            waiting.newer = Some(Newer {
                                version_id: newest.id,
                                number: newest.number,
                                author_name: newest.author_name,
                                created_at: newest.created_at,
                            });
                        }
                        return Err(error);
                    }
                }
            }
            Err(error) if error.class == ErrorClass::Locked => {
                let holder = api
                    .lock(&file_id)
                    .ok()
                    .and_then(|s| s.lock)
                    .map(|l| l.holder_name);
                waiting.holder = holder;
                return Err(error);
            }
            Err(error) => return Err(error),
        };
        Ok(Some(Self::sent(version, data.len(), references)))
    }

    /// The version stored of a file of `size` bytes with its `references`.
    fn sent(version: Version, size: usize, references: Vec<(String, u64, StoredFile)>) -> Sent {
        Sent {
            version,
            size: size as u64,
            blobs: references
                .into_iter()
                .map(|(sha, _, file)| (sha, file.path()))
                .collect(),
        }
    }

    /// Whose design is taken without asking when a save of `path`, `mine`,
    /// made on the version `base`, met `newest`: the one that changed more
    /// than what is hidden or shown (mitcad#7679), theirs when neither did. A
    /// newer version that is the design of `base` again changed nothing.
    /// None: both changed more, it is no design, or the versions cannot be
    /// read now to tell.
    fn taken_unasked(
        &self,
        api: &Api,
        path: &str,
        file_id: &str,
        base: Option<&str>,
        newest: &Version,
        mine: &[u8],
    ) -> Option<Taken> {
        if !is_design(path) {
            return None;
        }
        let text = |version: &Version| {
            let data = api
                .blob(file_id, &version.id, &version.content.sha256)
                .ok()?;
            String::from_utf8(data).ok()
        };
        let mine = std::str::from_utf8(mine).ok()?;
        let theirs = text(newest)?;
        if same_but_display(mine, &theirs) {
            return Some(Taken::Theirs);
        }
        let before = text(&api.version(file_id, base?).ok()?)?;
        if same_but_display(&before, mine) {
            Some(Taken::Theirs)
        } else if same_but_display(&before, &theirs) {
            Some(Taken::Mine)
        } else {
            None
        }
    }

    /// The user's choice for a file whose upload is held (a lost race, a
    /// file gone or not editable). `asked` is how many saves waited there
    /// when the user was asked (None: as many as do now): the choice is
    /// about those, and a save made since stays in the folder's file and
    /// goes on waiting (mitcad#6838).
    pub fn resolve(
        &mut self,
        api: &Api,
        path: &str,
        choice: Choice,
        asked: Option<u64>,
    ) -> Result<Resolved> {
        let path = self.relative(path)?;
        let waiting = self
            .state
            .waiting(&path)
            .cloned()
            .ok_or_else(|| CloudError::invalid("no save of that file waits"))?;
        // Where no second file can be saved, mine stays here.
        let choice = if choice == Choice::SaveCopy && !self.can_save_copy(&path) {
            Choice::KeepLocal
        } else {
            choice
        };
        let mut resolved = Resolved {
            path: path.clone(),
            choice,
            copy: None,
            queued: Vec::new(),
            saved_again: false,
        };
        let saves = asked.unwrap_or(waiting.saves);
        if choice != Choice::KeepMine && waiting.saves != saves {
            // Saved again before the choice's turn came: nothing is done
            // about a save the user was not asked about.
            resolved.saved_again = true;
            return Ok(resolved);
        }
        // The service's file, for a choice that takes it: none when it is
        // gone there.
        let theirs = match waiting.state {
            WaitState::Gone => None,
            _ => waiting.file_id.as_deref(),
        };
        match choice {
            Choice::KeepMine => {
                let newest = match &waiting.newer {
                    Some(newer) => Some(newer.version_id.clone()),
                    None => match &waiting.file_id {
                        Some(id) => api.versions(id, 1)?.into_iter().next().map(|v| v.id),
                        None => None,
                    },
                };
                self.update(|_, state| {
                    if let Some(entry) = state.waiting_mut(&path) {
                        entry.base_version_id = newest;
                        entry.newer = None;
                        entry.state = WaitState::Waiting;
                    }
                    Ok(())
                })?;
                resolved.queued.push(path.clone());
            }
            Choice::TakeTheirs => {
                let data = self.read_own(&path)?;
                resolved.copy = Some(self.keep_copy(&path, &data)?);
                let own = Own { data, saves };
                let file_id = waiting.file_id.as_deref();
                resolved.saved_again = self.take_newest(api, &path, file_id, &own, None)?;
            }
            Choice::SaveCopy => {
                let new_path = self.free_name(&path, "mine");
                let data = self.read_own(&path)?;
                write_atomically(&self.path_of(&new_path)?, &data)
                    .map_err(|e| CloudError::io(&format!("cannot write {new_path}"), &e))?;
                let time = now();
                let mine = Waiting {
                    path: new_path.clone(),
                    file_id: None,
                    base_version_id: None,
                    saves: 1,
                    size: data.len() as u64,
                    first_saved: time,
                    last_saved: time,
                    state: WaitState::Waiting,
                    newer: None,
                    holder: None,
                };
                resolved.copy = Some(new_path.clone());
                resolved.queued.push(new_path);
                let own = Own { data, saves };
                resolved.saved_again = self.take_newest(api, &path, theirs, &own, Some(mine))?;
            }
            Choice::KeepLocal => {
                // The save stays on this computer only (a copy in the
                // per-user folder); the folder takes the service's state.
                let data = self.read_own(&path)?;
                resolved.copy = Some(self.keep_copy(&path, &data)?);
                let own = Own { data, saves };
                resolved.saved_again = self.take_newest(api, &path, theirs, &own, None)?;
            }
        }
        Ok(resolved)
    }

    /// Whether a held save of `path` can be saved as a new file beside it
    /// ([`Choice::SaveCopy`]): not of a file the service takes at its own
    /// path only (the project's marker), and not where the user cannot add
    /// a file (one shared alone, a project they only read).
    fn can_save_copy(&self, path: &str) -> bool {
        self.state.project_id.is_some()
            && self.state.role.is_none_or(Role::can_edit)
            && is_sent(&self.free_name(path, "mine"), self.is_library())
    }

    /// The save of `path` waits no more and the folder takes the service's
    /// newest version of the file `file_id` (None: there is none, the
    /// folder's file goes); `mine` waits in its place under a new name. In
    /// one step, once the version is here. A save made since the choice
    /// about `own` keeps the file and its place in the queue: the user is
    /// asked about it next (mitcad#6838). Whether there was one.
    fn take_newest(
        &mut self,
        api: &Api,
        path: &str,
        file_id: Option<&str>,
        own: &Own,
        mine: Option<Waiting>,
    ) -> Result<bool> {
        let mut newest = None;
        if let Some(file_id) = file_id {
            let file = api.resource(file_id)?;
            if let Some(version) = api.versions(file_id, 1)?.into_iter().next() {
                let fetched = self.fetch_version(api, path, file_id, &version)?;
                newest = Some((file, version, fetched));
            }
        }
        self.update(|root, state| {
            // The file is written before its save is queued: either tells,
            // also of a save written while the file is exchanged.
            let queued_again = state.waiting(path).is_some_and(|w| w.saves != own.saves);
            let held = if queued_again {
                None
            } else {
                look_at(root, path, |data| data == own.data)?
            };
            let exchanged = match (held, &newest) {
                (None, _) => false,
                (Some(held), Some((_, _, fetched))) => put_version(held, path, &fetched.data)?,
                // A file that cannot be removed is left behind.
                (Some(held), None) if file_id.is_none() => held.remove().unwrap_or(true),
                // The service has the file and no version of it.
                (Some(_), None) => true,
            };
            if !exchanged {
                state.queue.extend(mine);
                return Ok(true);
            }
            let started = state
                .waiting(path)
                .map(|w| (w.file_id.clone(), w.base_version_id.clone()));
            if let Some((file, version, fetched)) = newest {
                state.blobs.extend(fetched.blobs);
                state.record(path, &file, &version, version.content.size);
            } else if file_id.is_none() {
                state.drop_entry(path);
            }
            // A save made over the one taken away goes where that one went.
            if let Some((file_id, version_id)) = started {
                let content_sha256 = sha256_hex(&own.data);
                state.remember(
                    path,
                    Earlier {
                        content_sha256,
                        file_id,
                        version_id,
                    },
                );
            }
            state.queue.retain(|w| w.path != path);
            state.queue.extend(mine);
            Ok(false)
        })
    }

    /// The folder's file of `path`, the user's own.
    fn read_own(&self, path: &str) -> Result<Vec<u8>> {
        fs::read(self.path_of(path)?)
            .map_err(|e| CloudError::io(&format!("cannot read {path}"), &e))
    }

    /// The user's file of `path`, `data`, kept as a copy in the per-user
    /// folder, never over an earlier copy.
    fn keep_copy(&self, path: &str, data: &[u8]) -> Result<String> {
        let name = path.rsplit('/').next().unwrap_or(path);
        let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
        let dot = if extension.is_empty() { "" } else { "." };
        let time = now();
        let mut copy = format!("{COPIES_DIR}/{stem} {time}{dot}{extension}");
        let mut number = 2;
        while self.root.join(&copy).exists() {
            copy = format!("{COPIES_DIR}/{stem} {time} ({number}){dot}{extension}");
            number += 1;
        }
        write_atomically(&self.root.join(&copy), data)
            .map_err(|e| CloudError::io("cannot keep a copy of your file", &e))?;
        Ok(copy)
    }

    /// `dir/stem (mine).ext`, or with a number when that is taken.
    fn free_name(&self, path: &str, word: &str) -> String {
        let (dir, name) = path.rsplit_once('/').map_or(("", path), |(d, n)| (d, n));
        let (stem, extension) = name
            .rsplit_once('.')
            .map_or((name, String::new()), |(s, e)| (s, format!(".{e}")));
        for n in 1..1000 {
            let candidate_name = if n == 1 {
                format!("{stem} ({word}){extension}")
            } else {
                format!("{stem} ({word} {n}){extension}")
            };
            let candidate = if dir.is_empty() {
                candidate_name
            } else {
                format!("{dir}/{candidate_name}")
            };
            let taken = self.root.join(&candidate).exists()
                || self.state.files.contains_key(&candidate)
                || self.state.no_access.contains_key(&candidate);
            if !taken {
                return candidate;
            }
        }
        format!("{path}.{}", now())
    }
}

/// A choice for a held upload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    /// Upload mine as the newest version (the other stays in history).
    KeepMine,
    /// Take the newest version; mine is kept as a copy on this computer.
    TakeTheirs,
    /// Save mine as a new file next to it ("… (mine)") and take theirs;
    /// where no second file can be saved (the status's `can_save_copy`),
    /// mine is kept as `KeepLocal` keeps it.
    SaveCopy,
    /// Keep mine on this computer only and take the service's state.
    KeepLocal,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Pulled {
    pub added: Vec<String>,
    pub updated: Vec<String>,
    pub removed: Vec<String>,
    /// Files the user could read before and cannot now.
    pub lost_access: Vec<String>,
    /// Files saved here meanwhile, whose newer version was not taken, or
    /// that stay though they are gone or not readable on the service: the
    /// save's upload asks (mitcad#6889).
    pub kept: Vec<String>,
    /// Every listed path the user cannot read.
    pub no_access: Vec<String>,
    /// Names the folder cannot hold (not a project path).
    pub skipped: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Uploaded {
    pub sent: Vec<String>,
    /// Waiting for the user's choice (a lost race, a lock, no right).
    pub held: Vec<String>,
    /// Designs whose newer version was taken in place of the save, which
    /// had changed nothing but what is hidden or shown (mitcad#7679); the
    /// save is kept as a copy on this computer.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub taken: Vec<String>,
    /// Why the upload stopped before the end (offline, storage full).
    pub stopped: Option<CloudError>,
    /// The chat conversations saved in design files of the folder that
    /// were kept in copies outside the project before the files were
    /// uploaded without them (mitcad#3620).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<KeptConversation>,
    /// The files nobody held, whose edit lock the upload took for its
    /// version and still holds: a design open in no window is let go by the
    /// app (mitcad#6898).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub locks: Vec<String>,
    /// How many saved versions of a move with all saved history were
    /// stored in all, once none waits any more (mitcad#6491).
    #[serde(skip_serializing_if = "is_zero")]
    pub history_versions: usize,
    /// The designs of such a move whose saved versions could not all go:
    /// MitCad Cloud gets their newest version without them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub history_left_out: Vec<String>,
}

/// Whether a count is left out of an answer.
fn is_zero(count: &usize) -> bool {
    *count == 0
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Resolved {
    pub path: String,
    /// What was done: `KeepLocal` for a `SaveCopy` that cannot be.
    pub choice: Choice,
    /// The copy kept (a project path, or one in the per-user folder).
    pub copy: Option<String>,
    pub queued: Vec<String>,
    /// The file was saved again since the choice: that save is the folder's
    /// file still and waits for a choice of its own; the service's version
    /// was not taken (mitcad#6838).
    pub saved_again: bool,
}

/// A new working copy's state.
pub(crate) struct Origin<'a> {
    pub service: &'a Service,
    pub space_id: &'a str,
    pub space_name: &'a str,
    pub space_kind: &'a str,
    pub project_id: Option<&'a str>,
    pub project_name: &'a str,
    pub role: Option<Role>,
    pub license: Option<String>,
}

/// Makes the folder `dir` a working copy (the marker written when the
/// folder has none). A folder that is the working copy of another project
/// or of another account is refused.
pub(crate) fn init(dir: &Path, origin: Origin<'_>) -> Result<WorkingCopy> {
    let account = session::account_id(origin.service).ok_or_else(|| {
        CloudError::new(
            ErrorClass::SignedOut,
            "you are not signed in to MitCad Cloud",
        )
    })?;
    if dir.join(STATE_FILE).is_file() {
        let existing = WorkingCopy::load(dir)?;
        if existing.state.project_id.as_deref() == origin.project_id
            && existing.state.service == origin.service.address
            && existing.state.account_id == account
        {
            return Ok(existing);
        }
        return Err(CloudError::invalid(
            "the folder holds another MitCad Cloud project",
        ));
    }
    fs::create_dir_all(dir).map_err(|e| CloudError::io("cannot make the project's folder", &e))?;
    let marker = dir.join(PROJECT_MARKER);
    if !marker.is_file() {
        write_atomically(&marker, MARKER_TEXT.as_bytes())
            .map_err(|e| CloudError::io("cannot make the project's folder", &e))?;
    }
    let copy = WorkingCopy {
        root: dir.to_path_buf(),
        state: State {
            format: FORMAT.to_owned(),
            version: 1,
            service: origin.service.address.clone(),
            space_id: origin.space_id.to_owned(),
            space_name: origin.space_name.to_owned(),
            space_kind: origin.space_kind.to_owned(),
            project_id: origin.project_id.map(str::to_owned),
            project_name: origin.project_name.to_owned(),
            account_id: account,
            role: origin.role,
            license: origin.license,
            files: BTreeMap::new(),
            no_access: BTreeMap::new(),
            queue: Vec::new(),
            blobs: BTreeMap::new(),
            last_upload: None,
            last_failure: None,
            move_mended: true,
            drafting_placed: true,
            history: None,
            earlier: BTreeMap::new(),
        },
    };
    copy.save_state()?;
    Ok(copy)
}

/// The paths of a folder's files that go to MitCad Cloud (a project moved
/// there): its designs, its marker and its picture
/// ([`is_moved_path`], mitcad#2467), sorted. Every other file stays.
pub(crate) fn scan(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(relative) = stack.pop() {
        let Ok(entries) = fs::read_dir(root.join(&relative)) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = relative.join(&name);
            let text = path
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => {
                    if !matches!(
                        text.as_str(),
                        ".git"
                            | ".mitcad/brep"
                            | ".mitcad/drafting"
                            | ".mitcad/local"
                            | ".mitcad/cache"
                    ) {
                        stack.push(path);
                    }
                }
                Ok(kind) if kind.is_file() && is_moved_path(&text) => out.push(text),
                _ => {}
            }
        }
        if out.len() > 100_000 {
            break;
        }
    }
    out.sort();
    out
}

/// Copies a local project's designs, its marker and picture and its stores
/// (B-rep and 2D drafting) into `dir` (Move to MitCad Cloud); per-user
/// state, caches, git, the marks of its releases (mitcad#6480) and every
/// file that is not a design stay behind (mitcad#2467).
pub(crate) fn copy_project(source: &Path, dir: &Path) -> Result<()> {
    let copy = |relative: &str| -> Result<()> {
        let data = fs::read(source.join(relative))
            .map_err(|e| CloudError::io(&format!("cannot read {relative}"), &e))?;
        write_atomically(&dir.join(relative), &data)
            .map_err(|e| CloudError::io(&format!("cannot write {relative}"), &e))
    };
    for path in scan(source) {
        copy(&path)?;
    }
    copy_stores(source, dir)
}

/// One design read for Publish Design to MitCad Cloud (mitcad#2470): its
/// file's name and saved bytes, and the stored files it names (their
/// project paths and contents: B-rep files and its drawings' 2D drafting)
/// from its own project's stores.
#[derive(Debug)]
pub(crate) struct DesignCopy {
    name: String,
    data: Vec<u8>,
    blobs: Vec<(String, Vec<u8>)>,
}

/// Reads the design at `design` as it is saved, with the B-rep files and the
/// 2D drafting it refers to from the stores of the project that holds it (a
/// design outside a project keeps its data inside and refers to none).
/// Nothing is written; a file that is not a design, or stored data that
/// cannot be read, is refused before anything is made in MitCad Cloud.
/// Its instructions for AI assistants and its Notebook are in the copy only
/// when asked for ([`without_unchosen`]).
pub(crate) fn read_design(
    design: &Path,
    with_instructions: bool,
    with_notebook: bool,
) -> Result<DesignCopy> {
    let not_design = || CloudError::invalid("only a design (a .mitcad file) is published");
    let name = design
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| is_moved_path(name))
        .ok_or_else(not_design)?
        .to_owned();
    let data =
        fs::read(design).map_err(|e| CloudError::io("cannot read the design to publish", &e))?;
    let unreadable = || CloudError::invalid("the design is not a design file MitCad reads");
    let text = std::str::from_utf8(&data).map_err(|_| unreadable())?;
    let references = stored_files(text).map_err(|_| unreadable())?;
    // The design's instructions for AI assistants (mitcad#5776) go only
    // when the publisher chose them, and so does its Notebook
    // (mitcad#8137): otherwise the copy is the design without them, the
    // source file as it is.
    let data = without_unchosen(text, with_instructions, with_notebook)
        .map_err(|_| unreadable())?
        .map_or(data, String::into_bytes);
    let mut blobs = Vec::new();
    if !references.is_empty() {
        let missing = |file: StoredFile| {
            CloudError::invalid(match file {
                StoredFile::Brep(_) => "the B-rep data the design refers to is missing",
                StoredFile::Drafting(_) => {
                    "the 2D drafting the design refers to is missing or damaged"
                }
            })
        };
        let project = design
            .ancestors()
            .skip(1)
            .find(|folder| folder.join(PROJECT_MARKER).is_file())
            .ok_or_else(|| missing(references[0]))?;
        let store = stores::store_of(project);
        for file in references {
            let content = file.read(&store).ok_or_else(|| missing(file))?;
            blobs.push((file.path(), content));
        }
    }
    Ok(DesignCopy { name, data, blobs })
}

/// What of a design file's Notebook is no page: which component a to-do is
/// pinned to (the to-dos are the comments, which go with every copy), the
/// annotations' numbers and the numbers given so far.
const KEPT_OF_NOTEBOOK: [&str; 6] = [
    "component_todos",
    "annotations",
    "next_annotation",
    "next_page",
    "next_place",
    "next_file",
];

/// A design file's text without what its publisher did not choose, or None
/// when it has none of it (the file then goes as it is): its instructions for
/// AI assistants (mitcad#5776); its Notebook (mitcad#8137), which is its
/// pages, Named Places, pictures and files, and the frames on its drawings'
/// sheets that show a page.
pub(crate) fn without_unchosen(
    text: &str,
    instructions: bool,
    notebook: bool,
) -> serde_json::Result<Option<String>> {
    let instructions = !instructions && text.contains("\"design_instructions\"");
    let notebook = !notebook && text.contains("\"notebook\"");
    if !instructions && !notebook {
        return Ok(None);
    }
    let mut file: serde_json::Value = serde_json::from_str(text)?;
    let Some(fields) = file.as_object_mut() else {
        return Ok(None);
    };
    let mut changed = instructions && fields.remove("design_instructions").is_some();
    if notebook && let Some(kept) = fields.get_mut("notebook") {
        changed = true;
        if let Some(kept) = kept.as_object_mut() {
            kept.retain(|name, _| KEPT_OF_NOTEBOOK.contains(&name.as_str()));
        }
        if kept.as_object().is_none_or(serde_json::Map::is_empty) {
            fields.remove("notebook");
        }
        let drawings = fields.get_mut("drawings").and_then(|d| d.as_array_mut());
        for drawing in drawings.into_iter().flatten() {
            let sheets = drawing.get_mut("sheets").and_then(|s| s.as_array_mut());
            for sheet in sheets.into_iter().flatten() {
                if let Some(notes) = sheet.get_mut("notes").and_then(|n| n.as_array_mut()) {
                    notes.retain(|note| note.get("notebook_page").is_none());
                }
            }
        }
    }
    if !changed {
        return Ok(None);
    }
    let mut written = serde_json::to_string_pretty(&file)?;
    written.push('\n');
    Ok(Some(written))
}
/// The project's instructions for AI assistants written into the new
/// project's marker of a published design (mitcad#5776), when the
/// publisher chose them; versioned and uploaded with the design.
pub(crate) fn write_project_instructions(dir: &Path, text: &str) -> Result<()> {
    let (mut settings, _) = mitcad_model::file::settings::ProjectSettings::read(dir);
    settings.shared.instructions = mitcad_model::normalized_instructions(text);
    mitcad_model::check_instructions(&settings.shared.instructions).map_err(CloudError::invalid)?;
    mitcad_model::file::settings::write_shared(dir, &settings.shared)
        .map_err(|e| CloudError::io("cannot write the project's instructions", &e))?;
    Ok(())
}

/// Writes a design read by [`read_design`] into `dir` as the only design of
/// a new project (Publish Design to MitCad Cloud, mitcad#2470): the file at
/// the project's top under its own name, and the stored files it names in
/// the new project's stores.
pub(crate) fn write_design(copy: &DesignCopy, dir: &Path) -> Result<()> {
    for (relative, stored) in &copy.blobs {
        write_atomically(&dir.join(relative), stored)
            .map_err(|e| CloudError::io("cannot write the design's stored data", &e))?;
    }
    write_atomically(&dir.join(&copy.name), &copy.data)
        .map_err(|e| CloudError::io("cannot write the design's copy", &e))
}

/// A part of a local project to move (mitcad#2336): a top-level folder's
/// name, or "/" for the files at its top.
pub(crate) fn check_part(part: &str) -> Result<()> {
    if part.is_empty() || (part.contains('/') && part != "/") || part.starts_with('.') {
        return Err(CloudError::invalid(
            "a part is a top-level folder of the project",
        ));
    }
    Ok(())
}

/// The designs of a part of the local project at `source` (mitcad#2336),
/// each with its path in the source and in the part's own project: `part`
/// "/" is the files at the source's top, else a top-level folder whose
/// contents are the part's top.
fn part_files(source: &Path, part: &str) -> Vec<(String, String)> {
    let folder = format!("{part}/");
    scan(source)
        .into_iter()
        .filter(|path| !path.starts_with(".mitcad/"))
        .filter_map(|path| {
            let inside = if part == "/" {
                (!path.contains('/')).then(|| path.clone())
            } else {
                path.strip_prefix(folder.as_str()).map(str::to_owned)
            }?;
            Some((path, inside))
        })
        .collect()
}

/// Copies one part of a local project into `dir` (Move to MitCad Cloud as
/// a project per folder, mitcad#2336): a top-level folder's files as the
/// new project's top, or with `part` "/" the files at the source's top
/// alone; the project's marker and its stores go with each part.
pub(crate) fn copy_part(source: &Path, dir: &Path, part: &str) -> Result<()> {
    check_part(part)?;
    let copy = |from: &str, to: &str| -> Result<()> {
        let data = fs::read(source.join(from))
            .map_err(|e| CloudError::io(&format!("cannot read {from}"), &e))?;
        write_atomically(&dir.join(to), &data)
            .map_err(|e| CloudError::io(&format!("cannot write {to}"), &e))
    };
    let marker = mitcad_model::file::PROJECT_MARKER;
    copy(marker, marker)?;
    for (path, inside) in part_files(source, part) {
        copy(&path, &inside)?;
    }
    copy_stores(source, dir)
}

/// The saved history of a part's files, read from the source project under
/// the part's folder, each under its path in the part's own project.
pub(crate) fn part_history(source: &Path, part: &str) -> Result<Vec<(String, Vec<Saved>)>> {
    let (paths, inside): (Vec<String>, Vec<String>) = part_files(source, part).into_iter().unzip();
    let names: BTreeMap<String, String> = paths.iter().cloned().zip(inside).collect();
    Ok(local_history(source, &paths)?
        .into_iter()
        .map(|(path, saved)| (names.get(&path).cloned().unwrap_or(path), saved))
        .collect())
}

/// Seconds since 1970 of an RFC 3339 time (`2026-11-18T14:02:00Z`,
/// fractions and offsets read), or None.
pub fn rfc3339_seconds(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() < 20
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !matches!(bytes[10], b'T' | b't' | b' ')
    {
        return None;
    }
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    let mut rest = &text[19..];
    if let Some(fraction) = rest.strip_prefix('.') {
        rest = fraction.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    let offset = match rest {
        "Z" | "z" => 0,
        _ if rest.len() == 6 && (rest.starts_with('+') || rest.starts_with('-')) => {
            let sign = if rest.starts_with('-') { -1 } else { 1 };
            sign * (rest.get(1..3)?.parse::<i64>().ok()? * 3600
                + rest.get(4..6)?.parse::<i64>().ok()? * 60)
        }
        _ => return None,
    };
    // Days from 1970-01-01 (Howard Hinnant's days_from_civil).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second - offset)
}

/// The working copy as `project_tree` answers for a project with history
/// (`core/vcs`, "Folders and designs"): its folders and designs, each with
/// the version the folder holds and whether it changed since; the kind
/// `mitcad_cloud`, no git fields, and `mitcad_cloud` with the space, the
/// project and the waiting saves (the Projects panel's row).
pub(crate) fn tree_json(copy: &WorkingCopy) -> serde_json::Value {
    let state = &copy.state;
    // Designs untouched since an earlier read are not read again
    // (mitcad#6128).
    let mut reads = mitcad_vcs::projects::ProjectReads::open(&copy.root);
    let mut folders = BTreeSet::new();
    let mut designs = Vec::new();
    let mut truncated = false;
    let mut stack = vec![(copy.root.clone(), String::new())];
    let mut seen = 0usize;
    while let Some((folder, prefix)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > 50_000 || designs.len() >= 1000 {
                truncated = true;
                break;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let path = format!("{prefix}{name}");
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => {
                    folders.insert(path.clone());
                    stack.push((entry.path(), format!("{path}/")));
                }
                Ok(kind) if kind.is_file() && is_design(&path) => {
                    let known = state.files.get(&path);
                    let waiting = state.queue.iter().any(|w| w.path == path);
                    let changed = waiting
                        || known.is_none_or(|entry| {
                            let full = entry_path(&copy.root, &path);
                            let digest = fs::metadata(&full).ok().and_then(|metadata| {
                                reads.digest(&path, "sha256", &metadata, || {
                                    fs::read(&full).ok().map(|data| sha256_hex(&data))
                                })
                            });
                            digest.as_ref() != Some(&entry.content_sha256)
                        });
                    let modified = entry
                        .metadata()
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| mitcad_model::file::utc_text(d.as_secs()));
                    let version = known.and_then(|entry| entry.version_id.as_ref().map(|id| (entry, id))).map(|(entry, id)| {
                        let date = entry.saved_at.clone().unwrap_or_default();
                        json!({"id": id, "short_id": id.chars().take(8).collect::<String>(),
                               "time": rfc3339_seconds(&date), "date": date, "number": entry.number,
                               "author": {"name": entry.author_name.clone().unwrap_or_default(), "email": ""}})
                    });
                    designs.push(
                        json!({"path": path, "modified": modified, "recorded": known.is_some(),
                                        "changed": changed, "version": version, "lock": null,
                                        "role": known.and_then(|e| e.role).or(state.role)}),
                    );
                }
                _ => {}
            }
        }
    }
    designs.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    json!({
        "root": copy.root.to_string_lossy(),
        "name": copy.root.file_name().map(|n| n.to_string_lossy().into_owned()),
        "display_name": state.project_name,
        "kind": "mitcad_cloud",
        "branch": null, "head": null, "remote": null, "remotes": [], "ahead": null, "behind": null,
        "edit_locks": true,
        "folders": folders.into_iter().collect::<Vec<_>>(),
        "designs": designs,
        "truncated": truncated,
        "history_truncated": false,
        "read": reads.keep(),
        "mitcad_cloud": {
            "service": state.service, "space": state.space_name, "space_kind": state.space_kind,
            "space_id": state.space_id, "project_id": state.project_id,
            "project": state.project_name, "role": state.role,
            "waiting_files": state.queue.len(),
            "needs_choice": state.queue.iter().filter(|w| w.state.needs_choice()).count(),
            "last_failure": state.last_failure,
            "no_access": state.no_access.keys().collect::<Vec<_>>(),
        },
    })
}

fn entry_path(root: &Path, path: &str) -> PathBuf {
    root.join(path)
}

/// One saved version of a local project's file (Move to MitCad Cloud with
/// all its saved history): its content, the stored files it names (their
/// project paths, and their contents as the service stores them) and its
/// message.
pub(crate) struct Saved {
    pub content: Vec<u8>,
    pub stored: Vec<(String, Vec<u8>)>,
    pub message: String,
}

/// The saved versions of each of `paths` in the local project at
/// `source`, oldest first (its git history on the first-parent chain,
/// through recorded renames); a file without history has none.
pub(crate) fn local_history(source: &Path, paths: &[String]) -> Result<Vec<(String, Vec<Saved>)>> {
    let repo = mitcad_vcs::ProjectRepo::open(source).map_err(|e| {
        CloudError::invalid(format!("the project's saved history cannot be read: {e}"))
    })?;
    let mut out = Vec::new();
    for path in paths {
        let full = repo.root().join(path);
        let Ok(mut versions) = repo.history(&full) else {
            continue;
        };
        versions.reverse();
        let mut saved = Vec::new();
        for version in versions {
            if version.blob.is_none() {
                continue; // deleted in that version
            }
            let content = repo
                .read(&version.id, &repo.root().join(&version.path))
                .map_err(|e| {
                    CloudError::invalid(format!("{path}: a saved version cannot be read: {e}"))
                })?;
            let mut stored = Vec::new();
            if is_design(path) {
                let files = std::str::from_utf8(&content)
                    .ok()
                    .and_then(|text| stored_files(text).ok())
                    .unwrap_or_default();
                if !files.is_empty() {
                    let store = repo.store_at(&version.id).map_err(|e| {
                        CloudError::invalid(format!("{path}: a saved version cannot be read: {e}"))
                    })?;
                    for file in files {
                        let data = file.read(&store).ok_or_else(|| {
                            CloudError::invalid(match file {
                                StoredFile::Brep(_) => format!(
                                    "the B-rep data a saved version of {path} refers to is missing from its history"
                                ),
                                StoredFile::Drafting(_) => format!(
                                    "the 2D drafting a saved version of {path} refers to is missing from its history or damaged"
                                ),
                            })
                        })?;
                        stored.push((file.path(), file.pack(data)));
                    }
                }
            }
            saved.push(Saved {
                content,
                stored,
                message: version.summary.clone(),
            });
        }
        if !saved.is_empty() {
            out.push((path.clone(), saved));
        }
    }
    Ok(out)
}

impl WorkingCopy {
    /// Uploads every saved version of each file, oldest first, each on the
    /// one before it; the folder's state then holds each file's newest.
    /// Only designs, the project's marker and its picture go
    /// ([`is_moved_path`], mitcad#2467): another file's history is left
    /// out. Returns how many versions were stored.
    ///
    /// Of a move noted with [`WorkingCopy::begin_history`] only the
    /// versions not stored yet go, so it can be run again (mitcad#6491): a
    /// failure that holds for every file ends it with the rest waiting, one
    /// file's own refusal leaves that file's versions out.
    pub(crate) fn upload_history(
        &mut self,
        api: &Api,
        history: &[(String, Vec<Saved>)],
        control: Option<&Control>,
        client_name: &str,
    ) -> Result<usize> {
        let project = self
            .state
            .project_id
            .clone()
            .ok_or_else(|| CloudError::invalid("a file shared alone takes no history"))?;
        let history: Vec<&(String, Vec<Saved>)> = history
            .iter()
            .filter(|(path, _)| is_moved_path(path))
            .collect();
        refuse_conversations(history.iter().copied())?;
        let to_go = self.versions_to_go(&history)?;
        let total: usize = to_go.iter().map(|(_, saved)| saved.len()).sum();
        let mut progress = (0, total);
        for (path, saved) in to_go {
            let sent = self.upload_versions(
                api,
                &project,
                path,
                saved,
                control,
                client_name,
                &mut progress,
            );
            match sent {
                Ok(()) => {}
                Err(error) if stops_every_file(error.class) => {
                    self.history_stopped(path, &error)?;
                    return Err(error);
                }
                // Its newest version, which waits, goes alone.
                Err(_) if self.state.history.is_some() => self.leave_history_out(path)?,
                Err(error) => return Err(error),
            }
        }
        Ok(progress.0)
    }

    /// Uploads the saved versions `saved` of one file, `progress` the
    /// versions stored and all that go.
    #[allow(clippy::too_many_arguments)]
    fn upload_versions(
        &mut self,
        api: &Api,
        project: &str,
        path: &str,
        saved: &[Saved],
        control: Option<&Control>,
        client_name: &str,
        progress: &mut (usize, usize),
    ) -> Result<()> {
        let known = self.state.files.get(path).map(|e| e.file_id.clone());
        let file = match known {
            Some(id) => api.resource(&id)?,
            None => match api.create_resource(project, "file", path) {
                Ok(file) => file,
                Err(error) if error.class == ErrorClass::NameTaken => api
                    .children(project)?
                    .into_iter()
                    .find(|r| r.kind == ResourceKind::File && r.name == path)
                    .ok_or(error)?,
                Err(error) => return Err(error),
            },
        };
        api.acquire_lock(&file.id, client_name, false)?;
        let sent = self.send_versions(api, &file, path, saved, control, progress);
        // Let go also when it ended early, unless nothing can be reached.
        if !matches!(&sent, Err(error) if error.class == ErrorClass::Network) {
            let _ = api.release_lock(&file.id, None, false);
        }
        sent
    }

    /// The versions of [`WorkingCopy::upload_versions`], each on the one
    /// before it, while the user holds the file's edit lock.
    fn send_versions(
        &mut self,
        api: &Api,
        file: &Resource,
        path: &str,
        saved: &[Saved],
        control: Option<&Control>,
        progress: &mut (usize, usize),
    ) -> Result<()> {
        let space = self.state.space_id.clone();
        let mut saved = saved;
        let newest = api.versions(&file.id, 1)?.into_iter().next();
        let mut base = newest.as_ref().map(|v| v.id.clone());
        let ours = self
            .state
            .files
            .get(path)
            .and_then(|e| e.version_id.clone());
        if let Some(newest) = newest
            && base != ours
        {
            match saved.split_first() {
                // Stored before the interruption, only the answer was lost.
                Some((first, rest)) if newest.content.sha256 == sha256_hex(&first.content) => {
                    self.version_kept(path, file, &newest, first)?;
                    progress.0 += 1;
                    saved = rest;
                }
                // Someone else saved it: older versions never go on theirs.
                _ => {
                    return Err(CloudError::new(
                        ErrorClass::NotNewest,
                        "someone else saved a newer version first",
                    ));
                }
            }
        }
        for version in saved {
            if control.is_some_and(Control::is_cancelled) {
                return Err(CloudError::new(ErrorClass::Cancelled, "cancelled"));
            }
            if let Some(control) = control {
                let (stored, total) = *progress;
                control.report(
                    &format!("Uploading saved version {} of {total}", stored + 1),
                    Some(((stored * 100) / total.max(1)) as u8),
                );
            }
            let content = sha256_hex(&version.content);
            let mut blobs = vec![(content.clone(), version.content.len() as u64)];
            let mut by_sha: BTreeMap<String, &Vec<u8>> = BTreeMap::new();
            by_sha.insert(content.clone(), &version.content);
            let mut refs = Vec::new();
            for (_, data) in &version.stored {
                let sha = sha256_hex(data);
                if !by_sha.contains_key(&sha) {
                    blobs.push((sha.clone(), data.len() as u64));
                    by_sha.insert(sha.clone(), data);
                }
                refs.push(sha);
            }
            for blob in api.missing_blobs(&space, &blobs)?.missing {
                let data = by_sha
                    .get(&blob.sha256)
                    .map(|data| (*data).clone())
                    .ok_or_else(|| {
                        CloudError::new(
                            ErrorClass::Other,
                            "MitCad Cloud asked for a blob MitCad did not send",
                        )
                    })?;
                api.upload_blob(&space, &blob, data)?;
            }
            let created =
                api.create_version(&file.id, base.as_deref(), &content, &refs, &version.message)?;
            base = Some(created.id.clone());
            self.version_kept(path, file, &created, version)?;
            progress.0 += 1;
        }
        Ok(())
    }

    /// The saved version `version` of `path` is in MitCad Cloud as `created`.
    fn version_kept(
        &mut self,
        path: &str,
        file: &Resource,
        created: &Version,
        version: &Saved,
    ) -> Result<()> {
        self.update(|_, state| {
            for (local, data) in &version.stored {
                state.blobs.insert(sha256_hex(data), local.clone());
            }
            state.record(path, file, created, version.content.len() as u64);
            Ok(())
        })?;
        self.saved_version_stored(path)
    }
}

/// What a waiting upload shows the application.
pub(crate) fn status_json(copy: &WorkingCopy) -> serde_json::Value {
    let state = &copy.state;
    let waiting_bytes: u64 = state.queue.iter().map(|w| w.size).sum();
    let saves: u64 = state.queue.iter().map(|w| w.saves).sum();
    let waiting: Vec<serde_json::Value> = state
        .queue
        .iter()
        .map(|w| {
            let mut entry = json!(w);
            if w.state.needs_choice() {
                entry["can_save_copy"] = json!(copy.can_save_copy(&w.path));
            }
            entry
        })
        .collect();
    json!({
        "root": copy.root.to_string_lossy(),
        "service": state.service,
        "space": {"id": state.space_id, "name": state.space_name, "kind": state.space_kind},
        "project": {"id": state.project_id, "name": state.project_name},
        "account_id": state.account_id,
        "role": state.role,
        "license": state.license,
        "licence": state.license,
        "files": state.files.len(),
        "no_access": state.no_access.keys().collect::<Vec<_>>(),
        "waiting": waiting,
        "waiting_files": state.queue.len(),
        "waiting_saves": saves,
        "waiting_bytes": waiting_bytes,
        "needs_choice": state.queue.iter().filter(|w| w.state.needs_choice()).count(),
        "last_upload": state.last_upload,
        "last_failure": state.last_failure,
        "history_waiting": copy.history_waiting(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Move to MitCad Cloud takes designs and the `.mitcad/` folder's own
    // files only (mitcad#2467).
    #[test]
    fn moved_paths_are_designs_only() {
        assert!(is_moved_path("bracket.mitcad"));
        assert!(is_moved_path("parts/arms/Bracket.MITCAD"));
        assert!(is_moved_path(".mitcad/project.json"));
        assert!(is_moved_path(PREVIEW_FILE));
        for other in [
            ".gitignore",
            ".gitattributes",
            "parts/.gitkeep",
            "README.md",
            "parts/bracket.step",
            "notes.txt",
            "parts/.mitcad",
            "parts/bracket.mitcad.bak",
            ".mitcad/libraries.json",
            ".mitcad/releases/0123456789ab.json",
            ".mitcad/brep/ab/x.brep.zlib",
            ".mitcad/drafting/ab/x.json",
            ".mitcad/local/cloud.json",
            ".git/config",
            "parts/.bracket.mitcad.1.0.tmp",
        ] {
            assert!(!is_moved_path(other), "{other}");
        }
    }

    #[test]
    fn scan_takes_designs_and_the_project_files_only() {
        // The test's own folder, removed when the guard drops (mitcad#5025).
        let root = crate::tests::scratch("scan-designs");
        for (path, text) in [
            (".mitcad/project.json", MARKER_TEXT),
            (".mitcad/brep/ab/x.brep.zlib", "x"),
            (".mitcad/drafting/ab/x.json", "{}"),
            (".mitcad/local/cloud.json", "{}"),
            (".mitcad/releases/0123456789ab.json", "{}"),
            ("lamp.mitcad", "{}"),
            ("parts/shade.mitcad", "{}"),
            (".gitignore", "build/\n"),
            (".gitattributes", "* text=auto\n"),
            ("parts/.gitkeep", ""),
            ("notes.txt", "notes"),
            (".git/HEAD", "ref: refs/heads/main\n"),
        ] {
            let full = root.join(path);
            fs::create_dir_all(full.parent().expect("folder")).expect("folder");
            fs::write(full, text).expect("file");
        }
        assert_eq!(
            scan(&root),
            [".mitcad/project.json", "lamp.mitcad", "parts/shade.mitcad"]
        );
        assert!(has_design(&root, None));
        assert!(has_design(&root, Some("/")));
        assert!(has_design(&root, Some("parts")));
        fs::remove_file(root.join("lamp.mitcad")).expect("removed");
        assert!(!has_design(&root, Some("/")));
        fs::remove_file(root.join("parts/shade.mitcad")).expect("removed");
        assert!(!has_design(&root, None), "the marker alone is no design");
    }

    #[test]
    fn brep_name_is_of_decompressed_data() {
        let data = b"some B-rep text".repeat(100);
        let stored = miniz_oxide::deflate::compress_to_vec_zlib(&data, 6);
        assert_eq!(brep_name(&stored).unwrap(), Sha256::of(&data));
        assert!(brep_name(&stored[..stored.len() / 2]).is_err());
    }
}
