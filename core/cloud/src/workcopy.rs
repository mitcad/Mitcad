// SPDX-License-Identifier: MIT
//! A MitCad Cloud project's working copy: a folder laid out as any MitCad
//! project (`.mitcad/project.json`, the designs at their paths, the B-rep
//! store `.mitcad/brep`), so the model's relative links and B-rep store
//! work unchanged, plus its state in `.mitcad/local/cloud.json`, which is
//! never uploaded:
//!
//! - the service, space, project and account it belongs to;
//! - each file's id, the version the folder holds and the user's role;
//! - the files listed in the project that the user cannot read ("No
//!   access"): they are absent from the folder;
//! - the waiting uploads: a save is written locally at once and uploaded
//!   later ([`save`] queues, [`upload`] sends), so saving works offline and
//!   while the storage is full;
//! - the service's hash of each B-rep file the folder holds.
//!
//! A version on the service is a file's whole content: the design file is
//! its content blob, the B-rep files it refers to its blob references
//! (`api/openapi.yaml`, "Store a new version"). The service never reads
//! the files: it hashes, counts and checks rights. A B-rep file is named
//! by the SHA-256 of its decompressed data (`brep_path`), the service's
//! blob by that of its stored bytes; downloads find a blob's name by
//! decompressing it.
//!
//! A version that lost its race (someone saved first) is never merged: the
//! user chooses for the whole file ([`resolve`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use mitcad_model::Sha256;
use mitcad_model::file::{PROJECT_MARKER, brep_path, brep_references, write_atomically};
use mitcad_vcs::remote::Control;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::{CloudError, ErrorClass, Result};
use crate::http::{Api, Service};
use crate::session;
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
    /// The service's hash of a B-rep file → its path in the folder.
    #[serde(default)]
    pub blobs: BTreeMap<String, String>,
    /// When the last upload finished (seconds since 1970, UTC).
    #[serde(default)]
    pub last_upload: Option<u64>,
    /// Why the last upload stopped (`network`, `quota_exceeded`, …), None
    /// when it went through.
    #[serde(default)]
    pub last_failure: Option<ErrorClass>,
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

fn is_design(path: &str) -> bool {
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
/// relative, `/`-separated, no `..`, and not the B-rep store (its files go
/// as blob references), per-user state, caches, git or a temporary file.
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
            || !matches!(parts.get(1), Some(&("brep" | "local" | "cache")) | None);
    }
    true
}

/// Whether a project path goes to MitCad Cloud when a local project is
/// moved there (mitcad#2467): a design (`*.mitcad`) or a file of the
/// project's own `.mitcad/` folder (its marker, libraries, picture), as
/// [`is_cloud_path`] takes them. Every other file of the folder (a
/// `.gitignore`, notes, exports) stays on this computer.
pub fn is_moved_path(path: &str) -> bool {
    if !is_cloud_path(path) {
        return false;
    }
    if path.starts_with(".mitcad/") {
        return true;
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
    if !is_cloud_path(path) && !path.starts_with(".mitcad/brep/") && !path.starts_with(COPIES_DIR) {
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
        Ok(Self {
            root: root.to_path_buf(),
            state,
        })
    }

    pub fn save_state(&self) -> Result<()> {
        let text = serde_json::to_vec_pretty(&self.state)
            .map_err(|e| CloudError::invalid(e.to_string()))?;
        write_atomically(&self.root.join(STATE_FILE), &text)
            .map_err(|e| CloudError::io("cannot write the MitCad Cloud state", &e))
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

    /// The B-rep blobs (service hash, size, path) a design file refers to.
    fn references(&self, path: &str, content: &[u8]) -> Result<Vec<(String, u64, String)>> {
        if !is_design(path) {
            return Ok(Vec::new());
        }
        let text = std::str::from_utf8(content).map_err(|_| {
            CloudError::invalid(format!("{path} is not a design file MitCad reads"))
        })?;
        let names = brep_references(text).map_err(|e| {
            CloudError::invalid(format!("{path} is not a design file MitCad reads: {e}"))
        })?;
        let mut out = Vec::new();
        for name in names {
            let relative = brep_path(&name);
            let data = fs::read(self.root.join(&relative)).map_err(|_| {
                CloudError::invalid(format!(
                    "the B-rep data {path} refers to is missing from the project's store"
                ))
            })?;
            out.push((sha256_hex(&data), data.len() as u64, relative));
        }
        Ok(out)
    }

    /// Records saves of `paths` (absolute or relative) for upload: the
    /// paths queued (a file whose content equals the version the folder
    /// holds is not), and the chat conversations saved in design files of
    /// the folder that were kept in copies outside the project before the
    /// files were written without them (mitcad#3620: a folder of
    /// single-file designs made a MitCad Cloud project, a design file
    /// copied into the folder).
    pub fn save(&mut self, paths: &[String]) -> Result<Queued> {
        self.queue_saves(paths, true)
    }

    /// Records saves of `paths` as [`WorkingCopy::save`] does, of files
    /// copied into the folder from files that stay as they are (a local
    /// project moved, a design published, a library's files): a chat
    /// conversation saved in one is left out without a copy, as the file it
    /// was copied from keeps it. Returns the paths queued.
    pub fn save_copies(&mut self, paths: &[String]) -> Result<Vec<String>> {
        Ok(self.queue_saves(paths, false)?.queued)
    }

    fn queue_saves(&mut self, paths: &[String], keep: bool) -> Result<Queued> {
        let mut queued = Vec::new();
        let mut kept_copies = Vec::new();
        let time = now();
        for given in paths {
            let path = self.relative(given)?;
            let full = self.path_of(&path)?;
            let data =
                fs::read(&full).map_err(|e| CloudError::io(&format!("cannot read {path}"), &e))?;
            // A project's file holds no saved conversation (mitcad#3289);
            // the folder's own keeps it outside the project (mitcad#3620).
            let (data, kept) = without_conversation(&path, &full, data, keep)?;
            kept_copies.extend(kept);
            let sha = sha256_hex(&data);
            let size = data.len() as u64;
            if let Some(waiting) = self.state.queue.iter_mut().find(|w| w.path == path) {
                waiting.saves += 1;
                waiting.size = size;
                waiting.last_saved = time;
                // A file someone else holds may be free now; a full storage
                // may have room: the next upload tries again.
                if matches!(waiting.state, WaitState::Locked | WaitState::QuotaFull) {
                    waiting.state = WaitState::Waiting;
                }
                queued.push(path);
                continue;
            }
            let known = self.state.files.get(&path);
            if known.is_some_and(|entry| entry.content_sha256 == sha) {
                continue;
            }
            self.state.queue.push(Waiting {
                path: path.clone(),
                file_id: known.map(|entry| entry.file_id.clone()),
                base_version_id: known.and_then(|entry| entry.version_id.clone()),
                saves: 1,
                size,
                first_saved: time,
                last_saved: time,
                state: WaitState::Waiting,
                newer: None,
                holder: None,
            });
            queued.push(path);
        }
        self.save_state()?;
        Ok(Queued {
            queued,
            kept: kept_copies,
        })
    }

    /// Writes a downloaded version of `path` and its B-rep files into the
    /// folder.
    fn write_version(
        &mut self,
        api: &Api,
        path: &str,
        file_id: &str,
        version: &Version,
    ) -> Result<()> {
        let data = api.blob(file_id, &version.id, &version.content.sha256)?;
        if sha256_hex(&data) != version.content.sha256 {
            return Err(CloudError::new(
                ErrorClass::Other,
                format!("the download of {path} was damaged"),
            ));
        }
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
                    format!("a B-rep file of {path} was damaged in the download"),
                ));
            }
            let relative = brep_path(&brep_name(&stored)?);
            let full = self.path_of(&relative)?;
            if !full.is_file() {
                write_atomically(&full, &stored)
                    .map_err(|e| CloudError::io("cannot write a B-rep file", &e))?;
            }
            self.state.blobs.insert(blob.sha256.clone(), relative);
        }
        let full = self.path_of(path)?;
        write_atomically(&full, &data)
            .map_err(|e| CloudError::io(&format!("cannot write {path}"), &e))?;
        Ok(())
    }

    fn record(&mut self, path: &str, file: &Resource, version: &Version, size: u64) {
        self.state.files.insert(
            path.to_owned(),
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
        self.state.no_access.remove(path);
    }

    /// Brings the folder up to the service's newest versions: files with
    /// no waiting upload are replaced by newer versions, new ones are
    /// added, files deleted on the service or no longer readable are
    /// listed (and removed from the folder when they had no local change).
    pub fn pull(&mut self, api: &Api, control: Option<&Control>) -> Result<Pulled> {
        let listing = match &self.state.project_id {
            Some(project) => {
                let project_resource = api.resource(project)?;
                self.state.role = project_resource.access;
                self.state.license = project_resource.licence.clone();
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
        let waiting: BTreeSet<String> = self.state.queue.iter().map(|w| w.path.clone()).collect();
        let mut listed = BTreeSet::new();
        let total = listing
            .iter()
            .filter(|r| r.kind == ResourceKind::File)
            .count();
        for (index, file) in listing
            .iter()
            .filter(|r| r.kind == ResourceKind::File)
            .enumerate()
        {
            if control.is_some_and(Control::is_cancelled) {
                return Err(CloudError::new(ErrorClass::Cancelled, "cancelled"));
            }
            // A file's name is its path inside the project.
            let path = file.name.clone();
            if !is_cloud_path(&path) {
                pulled.skipped.push(path);
                continue;
            }
            listed.insert(path.clone());
            if !file.access.is_some_and(Role::can_read) {
                if self.state.files.remove(&path).is_some() && !waiting.contains(&path) {
                    remove_file(&self.root, &path);
                    pulled.lost_access.push(path.clone());
                }
                self.state.no_access.insert(path.clone(), file.id.clone());
                continue;
            }
            if let Some(entry) = self.state.files.get_mut(&path) {
                entry.role = file.access;
            }
            let Some(head) = &file.head_version_id else {
                continue;
            };
            let current = self
                .state
                .files
                .get(&path)
                .and_then(|e| e.version_id.clone());
            if current.as_deref() == Some(head.as_str()) || waiting.contains(&path) {
                continue;
            }
            if let Some(control) = control {
                control.report(
                    &format!("Getting {} of {total} files", index + 1),
                    Some(((index * 100) / total.max(1)) as u8),
                );
            }
            let version = api.version(&file.id, head)?;
            self.write_version(api, &path, &file.id, &version)?;
            self.record(&path, file, &version, version.content.size);
            if current.is_some() {
                pulled.updated.push(path);
            } else {
                pulled.added.push(path);
            }
        }
        // Files gone from the listing: deleted, moved, or no longer seen.
        if self.state.project_id.is_some() {
            let gone: Vec<String> = self
                .state
                .files
                .keys()
                .filter(|path| !listed.contains(*path))
                .cloned()
                .collect();
            for path in gone {
                self.state.files.remove(&path);
                if waiting.contains(&path) {
                    if let Some(w) = self.state.queue.iter_mut().find(|w| w.path == path) {
                        w.state = WaitState::Gone;
                    }
                } else {
                    remove_file(&self.root, &path);
                }
                pulled.removed.push(path);
            }
            self.state.no_access.retain(|path, _| listed.contains(path));
        }
        pulled.no_access = self.state.no_access.keys().cloned().collect();
        self.save_state()?;
        Ok(pulled)
    }

    /// Uploads the waiting saves, oldest first: missing blobs, then each
    /// file's version on the version it started from. Stops at the first
    /// failure that holds for every file (offline, the storage full, the
    /// sign-in ended); a file's own refusal (a lost race, a lock, no
    /// right) waits for the user and the rest go on.
    pub fn upload(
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
            if control.is_some_and(Control::is_cancelled) {
                return Err(CloudError::new(ErrorClass::Cancelled, "cancelled"));
            }
            let Some(at) = self.state.queue.iter().position(|w| w.path == path) else {
                continue;
            };
            if matches!(
                self.state.queue[at].state,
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
            match self.upload_one(api, &space, at, client_name, &mut uploaded.kept) {
                Ok(()) => {
                    uploaded.sent.push(path);
                    self.state.last_upload = Some(now());
                    self.state.last_failure = None;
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
                    self.state.queue.retain(|w| w.path != path);
                    if error.class == ErrorClass::NotFound {
                        self.state.files.remove(&path);
                    }
                }
                Err(error) => {
                    let state = match error.class {
                        ErrorClass::NotNewest => Some(WaitState::Conflict),
                        ErrorClass::Locked => Some(WaitState::Locked),
                        ErrorClass::Forbidden => Some(WaitState::Forbidden),
                        ErrorClass::NotFound => Some(WaitState::Gone),
                        ErrorClass::QuotaExceeded => Some(WaitState::QuotaFull),
                        _ => None,
                    };
                    match state {
                        Some(state) => {
                            if let Some(waiting) =
                                self.state.queue.iter_mut().find(|w| w.path == path)
                            {
                                waiting.state = state;
                            }
                            uploaded.held.push(path);
                            if state == WaitState::QuotaFull {
                                self.state.last_failure = Some(ErrorClass::QuotaExceeded);
                                self.save_state()?;
                                uploaded.stopped = Some(error);
                                return Ok(uploaded);
                            }
                        }
                        None => {
                            self.state.last_failure = Some(error.class);
                            self.save_state()?;
                            uploaded.stopped = Some(error);
                            return Ok(uploaded);
                        }
                    }
                }
            }
            self.save_state()?;
        }
        self.save_state()?;
        Ok(uploaded)
    }

    /// Uploads the waiting save at `at`; a conversation kept outside the
    /// project on the way goes to `kept` (also when the upload then fails).
    fn upload_one(
        &mut self,
        api: &Api,
        space: &str,
        at: usize,
        client_name: &str,
        kept: &mut Vec<KeptConversation>,
    ) -> Result<()> {
        let path = self.state.queue[at].path.clone();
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
        kept.extend(kept_copy);
        let content = sha256_hex(&data);
        let references = self.references(&path, &data)?;
        // The file: created at its first upload.
        let file_id = match self.state.queue[at].file_id.clone() {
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
                self.state.queue[at].file_id = Some(created.id.clone());
                self.save_state()?;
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
                let local = references
                    .iter()
                    .find(|(sha, _, _)| *sha == blob.sha256)
                    .map(|(_, _, path)| path.clone())
                    .ok_or_else(|| {
                        CloudError::new(
                            ErrorClass::Other,
                            "MitCad Cloud asked for a blob MitCad did not send",
                        )
                    })?;
                fs::read(self.root.join(&local))
                    .map_err(|e| CloudError::io("cannot read a B-rep file", &e))?
            };
            api.upload_blob(space, blob, bytes)?;
        }
        let refs: Vec<String> = references.iter().map(|(sha, _, _)| sha.clone()).collect();
        let base = self.state.queue[at].base_version_id.clone();
        let version = match api.create_version(&file_id, base.as_deref(), &content, &refs, "") {
            Err(error) if error.class == ErrorClass::LockRequired => {
                // Saving needs the edit lock: take it when nobody holds it.
                api.acquire_lock(&file_id, client_name, false)?;
                api.create_version(&file_id, base.as_deref(), &content, &refs, "")
            }
            other => other,
        };
        // The project's picture is the newest save's: on whoever's version
        // came first, never a choice.
        let version = match version {
            Err(error) if error.class == ErrorClass::NotNewest && path == PREVIEW_FILE => {
                let newest = api.versions(&file_id, 1)?.into_iter().next().map(|v| v.id);
                api.create_version(&file_id, newest.as_deref(), &content, &refs, "")
            }
            other => other,
        };
        let version = match version {
            Ok(version) => version,
            Err(error) if error.class == ErrorClass::NotNewest => {
                let newest = api.versions(&file_id, 1)?.into_iter().next();
                if let Some(newest) = newest {
                    self.state.queue[at].newer = Some(Newer {
                        version_id: newest.id,
                        number: newest.number,
                        author_name: newest.author_name,
                        created_at: newest.created_at,
                    });
                }
                return Err(error);
            }
            Err(error) if error.class == ErrorClass::Locked => {
                let holder = api
                    .lock(&file_id)
                    .ok()
                    .and_then(|s| s.lock)
                    .map(|l| l.holder_name);
                self.state.queue[at].holder = holder;
                return Err(error);
            }
            Err(error) => return Err(error),
        };
        for (sha, _, local) in references {
            self.state.blobs.insert(sha, local);
        }
        let role = self
            .state
            .files
            .get(&path)
            .and_then(|e| e.role)
            .or(self.state.role);
        self.state.files.insert(
            path.clone(),
            FileEntry {
                file_id,
                version_id: Some(version.id.clone()),
                number: version.number,
                content_sha256: content,
                size: data.len() as u64,
                role,
                author_name: version.author_name.clone(),
                saved_at: Some(version.created_at.clone()),
            },
        );
        self.state.queue.retain(|w| w.path != path);
        if path == PREVIEW_FILE {
            // Let go, so that the next save of anyone else in the project
            // writes its picture (a failure here only waits for the lock's
            // end).
            let _ = api.release_lock(&self.state.files[&path].file_id, None, false);
        }
        Ok(())
    }

    /// The user's choice for a file whose upload is held (a lost race, a
    /// file gone or not editable).
    pub fn resolve(&mut self, api: &Api, path: &str, choice: Choice) -> Result<Resolved> {
        let path = self.relative(path)?;
        let at = self
            .state
            .queue
            .iter()
            .position(|w| w.path == path)
            .ok_or_else(|| CloudError::invalid("no save of that file waits"))?;
        let waiting = self.state.queue[at].clone();
        let mut resolved = Resolved {
            path: path.clone(),
            copy: None,
            queued: Vec::new(),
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
                let entry = &mut self.state.queue[at];
                entry.base_version_id = newest;
                entry.newer = None;
                entry.state = WaitState::Waiting;
                resolved.queued.push(path.clone());
            }
            Choice::TakeTheirs => {
                let copy = self.keep_copy(&path)?;
                resolved.copy = Some(copy);
                self.state.queue.remove(at);
                self.take_newest(api, &path, waiting.file_id.as_deref())?;
            }
            Choice::SaveCopy => {
                let new_path = self.free_name(&path, "mine");
                let data = fs::read(self.path_of(&path)?)
                    .map_err(|e| CloudError::io(&format!("cannot read {path}"), &e))?;
                write_atomically(&self.path_of(&new_path)?, &data)
                    .map_err(|e| CloudError::io(&format!("cannot write {new_path}"), &e))?;
                self.state.queue.remove(at);
                let time = now();
                self.state.queue.push(Waiting {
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
                });
                resolved.copy = Some(new_path.clone());
                resolved.queued.push(new_path);
                if waiting.state == WaitState::Gone {
                    remove_file(&self.root, &path);
                } else {
                    self.take_newest(api, &path, waiting.file_id.as_deref())?;
                }
            }
            Choice::KeepLocal => {
                // The save stays on this computer only (a copy in the
                // per-user folder); the folder takes the service's state.
                let copy = self.keep_copy(&path)?;
                resolved.copy = Some(copy);
                self.state.queue.remove(at);
                if waiting.state == WaitState::Gone {
                    remove_file(&self.root, &path);
                } else {
                    self.take_newest(api, &path, waiting.file_id.as_deref())?;
                }
            }
        }
        self.save_state()?;
        Ok(resolved)
    }

    /// The service's newest version of `path` written into the folder.
    fn take_newest(&mut self, api: &Api, path: &str, file_id: Option<&str>) -> Result<()> {
        let Some(file_id) = file_id else {
            remove_file(&self.root, path);
            self.state.files.remove(path);
            return Ok(());
        };
        let file = api.resource(file_id)?;
        let Some(version) = api.versions(file_id, 1)?.into_iter().next() else {
            return Ok(());
        };
        self.write_version(api, path, file_id, &version)?;
        self.record(path, &file, &version, version.content.size);
        Ok(())
    }

    /// The user's copy of a file kept in the per-user folder.
    fn keep_copy(&self, path: &str) -> Result<String> {
        let name = path.rsplit('/').next().unwrap_or(path);
        let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
        let copy = format!(
            "{COPIES_DIR}/{stem} {}{}{extension}",
            now(),
            if extension.is_empty() { "" } else { "." }
        );
        let data = fs::read(self.path_of(path)?)
            .map_err(|e| CloudError::io(&format!("cannot read {path}"), &e))?;
        write_atomically(&self.root.join(&copy), &data)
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

fn remove_file(root: &Path, path: &str) {
    if let Ok(full) = inside(root, path) {
        let _ = fs::remove_file(full);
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
    /// Save mine as a new file next to it ("… (mine)") and take theirs.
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
    /// Why the upload stopped before the end (offline, storage full).
    pub stopped: Option<CloudError>,
    /// The chat conversations saved in design files of the folder that
    /// were kept in copies outside the project before the files were
    /// uploaded without them (mitcad#3620).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<KeptConversation>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Resolved {
    pub path: String,
    /// The copy kept (a project path, or one in the per-user folder).
    pub copy: Option<String>,
    pub queued: Vec<String>,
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
        },
    };
    copy.save_state()?;
    Ok(copy)
}

/// The paths of a folder's files that go to MitCad Cloud (a project moved
/// there): its designs and its `.mitcad/` folder's own files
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
                        ".git" | ".mitcad/brep" | ".mitcad/local" | ".mitcad/cache"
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

/// Copies a local project's designs, its `.mitcad/` files and its B-rep
/// store into `dir` (Move to MitCad Cloud); per-user state, caches, git and
/// every file that is not a design stay behind (mitcad#2467).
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
    copy_brep_store(source, dir)
}

/// One design read for Publish Design to MitCad Cloud (mitcad#2470): its
/// file's name and saved bytes, and the B-rep files it refers to (their
/// project paths and stored bytes) from its own project's store.
#[derive(Debug)]
pub(crate) struct DesignCopy {
    name: String,
    data: Vec<u8>,
    blobs: Vec<(String, Vec<u8>)>,
}

/// Reads the design at `design` as it is saved, with the B-rep files it
/// refers to from the store of the project that holds it (a design outside
/// a project keeps its data inside and refers to none). Nothing is written;
/// a file that is not a design, or B-rep data that cannot be read, is
/// refused before anything is made in MitCad Cloud.
pub(crate) fn read_design(design: &Path, with_instructions: bool) -> Result<DesignCopy> {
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
    let references = brep_references(text).map_err(|_| unreadable())?;
    // The design's instructions for AI assistants (mitcad#5776) go only
    // when the publisher chose them: otherwise the copy is the design
    // without them, the source file as it is.
    let data = if with_instructions {
        data
    } else {
        without_design_instructions(text)
            .map_err(|_| unreadable())?
            .map_or(data, String::into_bytes)
    };
    let mut blobs = Vec::new();
    if !references.is_empty() {
        let missing = || CloudError::invalid("the B-rep data the design refers to is missing");
        let project = design
            .ancestors()
            .skip(1)
            .find(|folder| folder.join(PROJECT_MARKER).is_file())
            .ok_or_else(missing)?;
        for sha256 in references {
            let relative = brep_path(&sha256);
            let stored = fs::read(project.join(&relative)).map_err(|_| missing())?;
            blobs.push((relative, stored));
        }
    }
    Ok(DesignCopy { name, data, blobs })
}

/// A design file's text without its instructions for AI assistants
/// (mitcad#5776), or None when it has none (the file then goes as it is).
pub(crate) fn without_design_instructions(text: &str) -> serde_json::Result<Option<String>> {
    if !text.contains("\"design_instructions\"") {
        return Ok(None);
    }
    let mut file: serde_json::Value = serde_json::from_str(text)?;
    let Some(fields) = file.as_object_mut() else {
        return Ok(None);
    };
    if fields.remove("design_instructions").is_none() {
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
/// the project's top under its own name, and the B-rep files it refers to
/// in the new project's store.
pub(crate) fn write_design(copy: &DesignCopy, dir: &Path) -> Result<()> {
    for (relative, stored) in &copy.blobs {
        write_atomically(&dir.join(relative), stored)
            .map_err(|e| CloudError::io("cannot write the design's B-rep data", &e))?;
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

/// The source's path of a part's file (mitcad#2336): `part` "/" is the
/// files at the source's top, else a top-level folder whose contents are
/// the part's top.
fn part_source(part: &str, path: &str) -> String {
    if part == "/" {
        path.to_owned()
    } else {
        format!("{part}/{path}")
    }
}

/// Copies one part of a local project into `dir` (Move to MitCad Cloud as
/// a project per folder, mitcad#2336): a top-level folder's files as the
/// new project's top, or with `part` "/" the files at the source's top
/// alone; the project's marker and its B-rep store go with each part.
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
    for path in scan(source) {
        if path == marker || path.starts_with(".mitcad/") {
            continue;
        }
        if part == "/" {
            if !path.contains('/') {
                copy(&path, &path)?;
            }
        } else if let Some(inside) = path.strip_prefix(format!("{part}/").as_str()) {
            copy(&path, inside)?;
        }
    }
    copy_brep_store(source, dir)
}

/// The saved history of a part's files (`paths` as the part's working copy
/// has them), read from the source project under the part's folder.
pub(crate) fn part_history(
    source: &Path,
    part: &str,
    paths: &[String],
) -> Result<Vec<(String, Vec<Saved>)>> {
    let marker = mitcad_model::file::PROJECT_MARKER;
    let mapped: Vec<String> = paths
        .iter()
        .filter(|path| path.as_str() != marker)
        .map(|path| part_source(part, path))
        .collect();
    let history = local_history(source, &mapped)?;
    Ok(history
        .into_iter()
        .map(|(path, saved)| {
            let prefix = format!("{part}/");
            let inside = match path.strip_prefix(prefix.as_str()) {
                Some(inside) if part != "/" => inside.to_owned(),
                _ => path.clone(),
            };
            (inside, saved)
        })
        .collect())
}

/// Copies a local project's B-rep store into `dir`.
pub(crate) fn copy_brep_store(source: &Path, dir: &Path) -> Result<()> {
    let copy = |relative: &str| -> Result<()> {
        let data = fs::read(source.join(relative))
            .map_err(|e| CloudError::io(&format!("cannot read {relative}"), &e))?;
        write_atomically(&dir.join(relative), &data)
            .map_err(|e| CloudError::io(&format!("cannot write {relative}"), &e))
    };
    let mut stack = vec![PathBuf::from(".mitcad/brep")];
    while let Some(relative) = stack.pop() {
        let Ok(entries) = fs::read_dir(source.join(&relative)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = relative.join(entry.file_name());
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => stack.push(path),
                Ok(kind) if kind.is_file() => {
                    let text = path
                        .components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("/");
                    copy(&text)?;
                }
                _ => {}
            }
        }
    }
    Ok(())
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
            "needs_choice": state.queue.iter().filter(|w| matches!(w.state, WaitState::Conflict | WaitState::Gone | WaitState::Forbidden)).count(),
            "last_failure": state.last_failure,
            "no_access": state.no_access.keys().collect::<Vec<_>>(),
        },
    })
}

fn entry_path(root: &Path, path: &str) -> PathBuf {
    root.join(path)
}

/// One saved version of a local project's file (Move to MitCad Cloud with
/// all its saved history): its content, the B-rep files it refers to (as
/// stored) and its message.
pub(crate) struct Saved {
    pub content: Vec<u8>,
    pub breps: Vec<Vec<u8>>,
    pub message: String,
}

/// The saved versions of each of `paths` in the local project at
/// `source`, oldest first (its git history on the first-parent chain,
/// through recorded renames); a file without history has none.
pub(crate) fn local_history(source: &Path, paths: &[String]) -> Result<Vec<(String, Vec<Saved>)>> {
    use mitcad_model::BlobStore as _;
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
            let mut breps = Vec::new();
            if is_design(path) {
                let names = std::str::from_utf8(&content)
                    .ok()
                    .and_then(|text| brep_references(text).ok())
                    .unwrap_or_default();
                if !names.is_empty() {
                    let store = repo.store_at(&version.id).map_err(|e| {
                        CloudError::invalid(format!("{path}: a saved version cannot be read: {e}"))
                    })?;
                    for name in names {
                        match store.get(&name) {
                            Ok(Some(data)) => breps.push(data),
                            _ => {
                                return Err(CloudError::invalid(format!(
                                    "the B-rep data a saved version of {path} refers to is missing from its history"
                                )));
                            }
                        }
                    }
                }
            }
            saved.push(Saved {
                content,
                breps,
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
    /// Only designs and the `.mitcad/` folder's own files go
    /// ([`is_moved_path`], mitcad#2467): another file's history is left
    /// out. Returns how many versions were stored.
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
        let space = self.state.space_id.clone();
        let mut stored = 0;
        let history: Vec<&(String, Vec<Saved>)> = history
            .iter()
            .filter(|(path, _)| is_moved_path(path))
            .collect();
        refuse_conversations(history.iter().copied())?;
        let total: usize = history.iter().map(|(_, saved)| saved.len()).sum();
        for (path, saved) in history {
            let file = match api.create_resource(&project, "file", path) {
                Ok(file) => file,
                Err(error) if error.class == ErrorClass::NameTaken => api
                    .children(&project)?
                    .into_iter()
                    .find(|r| r.kind == ResourceKind::File && r.name == *path)
                    .ok_or(error)?,
                Err(error) => return Err(error),
            };
            api.acquire_lock(&file.id, client_name, false)?;
            let mut base = api.versions(&file.id, 1)?.into_iter().next().map(|v| v.id);
            for version in saved {
                if control.is_some_and(Control::is_cancelled) {
                    return Err(CloudError::new(ErrorClass::Cancelled, "cancelled"));
                }
                if let Some(control) = control {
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
                for data in &version.breps {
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
                let created = api.create_version(
                    &file.id,
                    base.as_deref(),
                    &content,
                    &refs,
                    &version.message,
                )?;
                for data in &version.breps {
                    if let Ok(name) = brep_name(data) {
                        self.state.blobs.insert(sha256_hex(data), brep_path(&name));
                    }
                }
                base = Some(created.id.clone());
                self.record(path, &file, &created, version.content.len() as u64);
                stored += 1;
            }
            let _ = api.release_lock(&file.id, None, false);
            self.save_state()?;
        }
        Ok(stored)
    }
}

/// What a waiting upload shows the application.
pub(crate) fn status_json(copy: &WorkingCopy) -> serde_json::Value {
    let state = &copy.state;
    let waiting_bytes: u64 = state.queue.iter().map(|w| w.size).sum();
    let saves: u64 = state.queue.iter().map(|w| w.saves).sum();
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
        "waiting": state.queue,
        "waiting_files": state.queue.len(),
        "waiting_saves": saves,
        "waiting_bytes": waiting_bytes,
        "needs_choice": state.queue.iter().filter(|w| matches!(w.state, WaitState::Conflict | WaitState::Gone | WaitState::Forbidden)).count(),
        "last_upload": state.last_upload,
        "last_failure": state.last_failure,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_paths() {
        assert!(is_cloud_path("bracket.mitcad"));
        assert!(is_cloud_path("parts/bracket.mitcad"));
        assert!(is_cloud_path(".mitcad/project.json"));
        assert!(is_cloud_path(".mitcad/libraries.json"));
        assert!(!is_cloud_path(".mitcad/brep/ab/x.brep.zlib"));
        assert!(!is_cloud_path(".mitcad/local/cloud.json"));
        assert!(!is_cloud_path(".mitcad/cache/x"));
        assert!(!is_cloud_path(".git/config"));
        assert!(!is_cloud_path("../x.mitcad"));
        assert!(!is_cloud_path("a//b"));
        assert!(!is_cloud_path("/abs"));
        assert!(!is_cloud_path("a\\b"));
        assert!(!is_cloud_path("parts/.bracket.mitcad.1.0.tmp"));
    }

    // Move to MitCad Cloud takes designs and the `.mitcad/` folder's own
    // files only (mitcad#2467).
    #[test]
    fn moved_paths_are_designs_only() {
        assert!(is_moved_path("bracket.mitcad"));
        assert!(is_moved_path("parts/arms/Bracket.MITCAD"));
        assert!(is_moved_path(".mitcad/project.json"));
        assert!(is_moved_path(".mitcad/libraries.json"));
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
            ".mitcad/brep/ab/x.brep.zlib",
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
            (".mitcad/local/cloud.json", "{}"),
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
    fn rfc3339_times() {
        assert_eq!(rfc3339_seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(rfc3339_seconds("2026-11-18T14:02:00Z"), Some(1_795_010_520));
        assert_eq!(
            rfc3339_seconds("2026-11-18T16:02:00.123456+02:00"),
            Some(1_795_010_520)
        );
        assert_eq!(rfc3339_seconds("2000-02-29T00:00:00Z"), Some(951_782_400));
        assert_eq!(rfc3339_seconds("yesterday"), None);
    }

    #[test]
    fn brep_name_is_of_decompressed_data() {
        let data = b"some B-rep text".repeat(100);
        let stored = miniz_oxide::deflate::compress_to_vec_zlib(&data, 6);
        assert_eq!(brep_name(&stored).unwrap(), Sha256::of(&data));
        assert!(brep_name(&stored[..stored.len() / 2]).is_err());
    }
}
