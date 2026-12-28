// SPDX-License-Identifier: MIT
//! Export on Save (mitcad#7241, `mitcad_model::Document::export_on_save`;
//! see `reference/import-export.md`, "Export on Save"): the
//! `set_export_on_save` command, the `export_on_save` query, and the
//! `write_export_on_save` command that writes the files.
//!
//! A file is written by `export` itself, of the bodies the design shows,
//! with the options the design keeps, so it is the file File › Export
//! writes. It is written under its own name in a temporary folder beside
//! its place (a 3MF's object and a STEP file's product are named after the
//! file) and put in its place when it is whole: whatever fails before that
//! leaves the older file as it was. A file that is there and that the
//! caller does not know as one written for this design is left alone unless
//! the caller says that it may be replaced.
//!
//! The application writes from a copy of the document on a thread of its
//! own ([`ExportOnSaveRun`]); the command writes at once.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::dispatch::named_enum;
use super::exchange::{ExchangeOps, ExportCommand};
use super::{ApiError, limits};
use mitcad_model::file::{Sha256, rename_retrying};
use mitcad_model::kernel::Kernel;
use mitcad_model::monitor::RecomputeMonitor;
use mitcad_model::{
    Document, EXPORT_ON_SAVE_FORMATS, ExportFolder, ExportFolderProblem, ExportOnSave,
    export_folder, file_sha256,
};

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum ExportOnSaveCommand {
        "set_export_on_save" => Set {
            // All the formats a save writes, each with its options of
            // `export` (null: none given); {} turns it off, left out keeps
            // them.
            #[serde(default)]
            formats: Option<BTreeMap<String, Option<Map<String, Value>>>>,
            // {"in": "beside" | "design" | "project" | "computer"}, with
            // the `path` of a folder in the design's folder or project;
            // null is beside the design, left out keeps it.
            #[serde(default, deserialize_with = "limits::present")]
            folder: Option<Value>,
        },
        "write_export_on_save" => Write(Box<WriteRequest>),
    }
}

/// What to write, and what the caller knows of the files.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WriteRequest {
    /// The design file: the files are named after it.
    design: PathBuf,
    /// The folder of its project.
    #[serde(default)]
    project: Option<PathBuf>,
    /// The folder the user of this computer chose for the design.
    #[serde(default)]
    folder: Option<PathBuf>,
    /// Only these of the design's formats.
    #[serde(default)]
    formats: Option<Vec<String>>,
    /// 3MF: the bodies' colours, as `export` takes them.
    #[serde(default)]
    colors: BTreeMap<String, [f64; 3]>,
    /// By format, the file written last.
    #[serde(default)]
    written: BTreeMap<String, WrittenFile>,
    /// Files that are there may be replaced, whoever wrote them: all of
    /// them, or those of the formats listed.
    #[serde(default)]
    replace: Replace,
    /// Only which files would be written, where: nothing is written.
    #[serde(default)]
    plan: bool,
}

/// A file as it was written.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenFile {
    path: PathBuf,
    #[serde(default)]
    sha256: String,
    #[serde(default)]
    signature: String,
    /// The user let the file that was there be replaced, whoever wrote it.
    #[serde(default)]
    replace: bool,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Replace {
    All(bool),
    Formats(Vec<String>),
}

impl Default for Replace {
    fn default() -> Self {
        Self::All(false)
    }
}

impl Replace {
    fn takes(&self, format: &str) -> bool {
        match self {
            Self::All(all) => *all,
            Self::Formats(formats) => formats.iter().any(|f| f == format),
        }
    }
}

/// The options of `export` a format keeps. Nothing else a design file holds
/// reaches the command: not a path, not a list of bodies.
fn option_names(format: &str) -> &'static [&'static str] {
    match format {
        "step" => &["schema", "unit", "coordinates"],
        "stl" => &["refinement", "ascii", "coordinates"],
        "3mf" => &[
            "refinement",
            "coordinates",
            "dialect",
            "on_bed",
            "center",
            "drop",
            "plates",
            "plate",
        ],
        _ => &[],
    }
}

/// `format`'s `export` command with the options kept in the design, without
/// its path: the visible bodies, or those the print plates hold.
fn export_command(format: &str, options: &Map<String, Value>) -> Map<String, Value> {
    let mut command = Map::new();
    command.insert("cmd".to_owned(), json!("export"));
    command.insert("format".to_owned(), json!(format));
    for name in option_names(format) {
        if let Some(value) = options.get(*name).filter(|value| !value.is_null()) {
            command.insert((*name).to_owned(), value.clone());
        }
    }
    if !command.contains_key("plates") && !command.contains_key("plate") {
        command.insert("visible".to_owned(), json!(true));
    }
    command
}

/// Why a save cannot write `format` files with these options.
fn check_options(format: &str, options: &Map<String, Value>) -> Result<(), ApiError> {
    if !EXPORT_ON_SAVE_FORMATS.contains(&format) {
        return Err(ApiError(format!(
            "a save writes step, stl and 3mf files, not {format}"
        )));
    }
    if let Some(name) = options
        .keys()
        .find(|name| !option_names(format).contains(&name.as_str()))
    {
        return Err(ApiError(format!(
            "{name} is no option of the {format} file a save writes: {}",
            option_names(format).join(", ")
        )));
    }
    if options.get("plates").and_then(Value::as_str) == Some("file_per_plate") {
        return Err(ApiError(
            "a save writes one file of each format: choose every plate in one file, or one plate"
                .to_owned(),
        ));
    }
    let mut command = export_command(format, options);
    command.remove("cmd");
    command.insert("path".to_owned(), json!("export"));
    serde_json::from_value::<ExportCommand>(Value::Object(command))
        .map(|_| ())
        .map_err(|e| ApiError(format!("invalid options of the {format} file: {e}")))
}

/// The folder as the command gives it.
fn folder_of(value: Value) -> Result<ExportFolder, ApiError> {
    if value.is_null() {
        return Ok(ExportFolder::Beside);
    }
    serde_json::from_value(value).map_err(|e| ApiError(format!("invalid export folder: {e}")))
}

fn answer(setting: &ExportOnSave) -> Value {
    json!({
        "on": !setting.written().is_empty(),
        "written": setting.written(),
        "formats": setting.formats,
        "folder": setting.folder,
    })
}

/// The `export_on_save` query: `{"on", "written", "formats", "folder"}`.
pub(crate) fn query<K: Kernel>(doc: &Document<K>) -> Value {
    answer(doc.export_on_save())
}

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: ExportOnSaveCommand,
) -> Result<Value, ApiError> {
    match command {
        ExportOnSaveCommand::Set { formats, folder } => {
            let mut setting = doc.export_on_save().clone();
            if let Some(formats) = formats {
                // A newer MitCad's formats stay in the design, not written.
                let mut chosen: BTreeMap<String, Map<String, Value>> = setting
                    .formats
                    .iter()
                    .filter(|(format, _)| !EXPORT_ON_SAVE_FORMATS.contains(&format.as_str()))
                    .map(|(format, options)| (format.clone(), options.clone()))
                    .collect();
                for (format, options) in formats {
                    let options = options.unwrap_or_default();
                    // What is in the design stays as it is there.
                    if setting.formats.get(&format) != Some(&options) {
                        check_options(&format, &options)?;
                    }
                    chosen.insert(format, options);
                }
                setting.formats = chosen;
            }
            if let Some(folder) = folder {
                setting.folder = folder_of(folder)?;
            }
            let changed = doc
                .set_export_on_save(setting)
                .map_err(|e| ApiError(e.to_string()))?;
            let mut result = answer(doc.export_on_save());
            result["changed"] = json!(changed);
            Ok(result)
        }
        ExportOnSaveCommand::Write(request) => {
            let rolled_back = doc.is_rolled_back();
            let mut files = plan(doc, &request)?;
            let results: Vec<Value> = files
                .iter_mut()
                .map(|file| match (&file.result, &file.path) {
                    (None, Ok(_)) if request.plan => file.told("planned"),
                    _ => file.write(doc, &|| false).clone(),
                })
                .collect();
            Ok(json!({"files": results, "rolled_back": rolled_back}))
        }
    }
}

/// A file a save writes, or leaves as it is.
#[derive(Debug)]
struct SavedFile {
    format: &'static str,
    /// Its `export` command without the path.
    command: Map<String, Value>,
    signature: String,
    path: Result<PathBuf, ExportFolderProblem>,
    /// The SHA-256 of the file written last for this design at the path.
    known: Option<String>,
    replace: bool,
    /// What became of it; none before it was tried.
    result: Option<Value>,
}

/// The files of the design's formats, those that would come out as they are
/// marked `unchanged`.
fn plan<K: Kernel>(doc: &Document<K>, request: &WriteRequest) -> Result<Vec<SavedFile>, ApiError> {
    let setting = doc.export_on_save();
    if let Some(format) = request
        .formats
        .iter()
        .flatten()
        .find(|format| !setting.written().contains(&format.as_str()))
    {
        return Err(ApiError(format!(
            "the design does not write {format} files on save"
        )));
    }
    let stem = request
        .design
        .file_stem()
        .filter(|_| request.design.is_absolute())
        .ok_or_else(|| ApiError("the design has no file to export beside yet".to_owned()))?;
    let formats: Vec<&'static str> = setting
        .written()
        .into_iter()
        .filter(|format| {
            request
                .formats
                .as_ref()
                .is_none_or(|only| only.iter().any(|f| f == format))
        })
        .collect();
    if formats.is_empty() {
        return Ok(Vec::new());
    }
    let folder = export_folder(
        &setting.folder,
        &request.design,
        request.project.as_deref(),
        request.folder.as_deref(),
        !request.plan,
    );
    Ok(formats
        .into_iter()
        .map(|format| {
            let options = &setting.formats[format];
            let mut command = export_command(format, options);
            if format == "3mf" && !request.colors.is_empty() {
                command.insert("colors".to_owned(), json!(request.colors));
            }
            // The options first: a file of other options is another file.
            let print = ["dialect", "on_bed", "plates", "plate"]
                .iter()
                .any(|name| command.contains_key(*name));
            let frame = command
                .get("coordinates")
                .and_then(|c| c.get("frame"))
                .and_then(|frame| serde_json::from_value(frame.clone()).ok());
            let signature = format!(
                "{}-{}",
                &Sha256::of(Value::Object(command.clone()).to_string().as_bytes()).to_string()
                    [..16],
                doc.export_signature(frame, print)
            );
            let path = folder.clone().map(|folder| {
                let mut name = stem.to_owned();
                name.push(".");
                name.push(format);
                folder.join(name)
            });
            let mut file = SavedFile {
                format,
                command,
                signature,
                known: None,
                replace: request.replace.takes(format),
                path,
                result: None,
            };
            file.know(&request.written);
            file
        })
        .collect())
}

/// Why a file was not written: `why`, by which the application words it,
/// and the detail.
struct Failure {
    why: &'static str,
    detail: String,
}

impl Failure {
    fn new(why: &'static str, detail: impl Into<String>) -> Self {
        Self {
            why,
            detail: detail.into(),
        }
    }

    fn io(error: &io::Error) -> Self {
        let why = match error.kind() {
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => "not_allowed",
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => "disk_full",
            io::ErrorKind::NotFound => "folder_missing",
            // Sharing and lock violations: another program has it open.
            _ if cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33)) => "in_use",
            _ => "other",
        };
        Self::new(why, error.to_string())
    }
}

impl SavedFile {
    /// Takes what is known of the files written last, by format: a file
    /// that would come out as it is there is settled.
    fn know(&mut self, written: &BTreeMap<String, WrittenFile>) {
        let last = written
            .get(self.format)
            .filter(|last| self.path.as_ref().is_ok_and(|path| *path == last.path));
        let unchanged = last.is_some_and(|last| {
            last.signature == self.signature && fs::metadata(&last.path).is_ok_and(|m| m.is_file())
        });
        self.known = last.map(|last| last.sha256.clone());
        self.replace |= last.is_some_and(|last| last.replace);
        self.result = unchanged.then(|| self.told("unchanged"));
    }

    fn told(&self, status: &str) -> Value {
        let mut result = json!({
            "format": self.format,
            "status": status,
            "signature": self.signature,
        });
        if let Ok(path) = &self.path {
            result["path"] = json!(path.display().to_string());
        }
        result
    }

    /// Writes the file unless it is settled already, and tells what became
    /// of it. `stopped`: whether to give up, leaving the older file.
    fn write<K: Kernel>(&mut self, doc: &mut Document<K>, stopped: &dyn Fn() -> bool) -> &Value {
        if self.result.is_none() {
            let result = match self.written(doc, stopped) {
                Ok(result) => result,
                Err(_) if stopped() => self.told("stopped"),
                Err(failure) if failure.why == "foreign" => self.told("foreign"),
                Err(failure) => {
                    let mut result = self.told("failed");
                    result["why"] = json!(failure.why);
                    result["detail"] = json!(failure.detail);
                    result
                }
            };
            self.result = Some(result);
        }
        self.result.as_ref().unwrap_or(&Value::Null)
    }

    fn written<K: Kernel>(
        &self,
        doc: &mut Document<K>,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Value, Failure> {
        let path = self
            .path
            .as_ref()
            .map_err(|problem| Failure::new(problem.as_str(), ""))?;
        let there = self.may_replace(path)?;
        if stopped() {
            return Err(Failure::new("stopped", ""));
        }
        let name = path
            .file_name()
            .ok_or_else(|| Failure::new("other", "the file has no name"))?;
        let folder = TemporaryFolder::beside(path).map_err(|e| Failure::io(&e))?;
        let temporary = folder.0.join(name);
        let text = temporary
            .to_str()
            .ok_or_else(|| Failure::new("other", "the path is not Unicode text"))?;
        let mut command = self.command.clone();
        command.insert("path".to_owned(), json!(text));
        command.remove("cmd");
        let result = serde_json::from_value::<ExportCommand>(Value::Object(command))
            .map_err(|e| ApiError(e.to_string()))
            .and_then(|command| doc.export_command(command))
            .map_err(|e| {
                // Where the user's file goes, not where it was written first.
                let shown = path.display().to_string();
                Failure::new("export", e.to_string().replace(text, &shown))
            })?;
        let sha256 = whole(&temporary, self.format)?;
        // Skipped, or somebody put a file there meanwhile.
        if stopped() {
            return Err(Failure::new("stopped", ""));
        }
        if !there && !self.replace && path.symlink_metadata().is_ok() {
            return Err(Failure::new("foreign", ""));
        }
        rename_retrying(&temporary, path).map_err(|e| Failure::io(&e))?;
        let mut told = self.told("written");
        told["sha256"] = json!(sha256);
        told["bodies"] = json!(result["bodies"].as_array().map_or(0, Vec::len));
        told["warnings"] = match &result["warnings"] {
            Value::Array(warnings) => json!(warnings),
            _ => json!([]),
        };
        Ok(told)
    }

    /// Whether a file is there; an error when it must stay.
    fn may_replace(&self, path: &Path) -> Result<bool, Failure> {
        match path.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(Failure::io(&e)),
            Ok(there) if there.is_dir() => return Err(Failure::new("is_folder", "")),
            Ok(_) => {}
        }
        if !self.replace {
            let ours = match &self.known {
                Some(known) if !known.is_empty() => {
                    file_sha256(path).map_err(|e| Failure::io(&e))? == *known
                }
                _ => false,
            };
            if !ours {
                return Err(Failure::new("foreign", ""));
            }
        }
        // A rename goes over a write-protected file on some systems; the
        // protection is the user's word that it stays.
        if fs::metadata(path).is_ok_and(|m| m.permissions().readonly()) {
            return Err(Failure::new("read_only", ""));
        }
        Ok(true)
    }
}

/// Checks that the file just written is whole and on the disk, and gives
/// its SHA-256.
fn whole(path: &Path, format: &str) -> Result<String, Failure> {
    let unfinished = || Failure::new("unfinished", "");
    let mut file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => unfinished(),
            _ => Failure::io(&e),
        })?;
    // A full disk can show itself only here.
    file.sync_all().map_err(|e| Failure::io(&e))?;
    let length = file.metadata().map_err(|e| Failure::io(&e))?.len();
    if length == 0 {
        return Err(unfinished());
    }
    if format == "step" {
        let end = "END-ISO-10303-21;";
        file.seek(SeekFrom::Start(length.saturating_sub(64)))
            .map_err(|e| Failure::io(&e))?;
        let mut last = Vec::new();
        file.read_to_end(&mut last).map_err(|e| Failure::io(&e))?;
        if !String::from_utf8_lossy(&last).trim_end().ends_with(end) {
            return Err(unfinished());
        }
    }
    drop(file);
    file_sha256(path).map_err(|e| Failure::io(&e))
}

/// A folder of its own beside the file, on the same disk, so that the whole
/// file is put in its place by a rename. Gone with what is in it when
/// dropped; one a stopped program left is used up by the next save.
struct TemporaryFolder(PathBuf);

impl TemporaryFolder {
    fn beside(path: &Path) -> io::Result<Self> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let folder = parent.join(format!(
            ".mitcad-export-{}",
            &Sha256::of(name.as_bytes()).to_string()[..12]
        ));
        // What is left there is never written through (it could be a link).
        match folder.symlink_metadata() {
            Ok(left) if left.is_dir() => fs::remove_dir_all(&folder)?,
            Ok(_) => fs::remove_file(&folder)?,
            Err(_) => {}
        }
        fs::create_dir(&folder)?;
        Ok(Self(folder))
    }
}

impl Drop for TemporaryFolder {
    fn drop(&mut self) {
        // One that stays is used up by the next save.
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A save's files written from a copy of the document
/// (`Document::fork_for_export`), on another thread than the document's.
pub struct ExportOnSaveRun<K: Kernel> {
    /// None when every file is as it was.
    doc: Option<Document<K>>,
    files: Vec<SavedFile>,
    rolled_back: bool,
}

/// The run of a save (see [`ExportOnSaveRun`]), made on the document's own
/// thread right after the design was written; `request` as the
/// `write_export_on_save` command takes it. Progress and cancel go through
/// `monitor`.
pub fn prepare_export_on_save<K: Kernel>(
    doc: &Document<K>,
    request: &str,
    monitor: Option<Arc<RecomputeMonitor>>,
) -> Result<ExportOnSaveRun<K>, ApiError> {
    let request: WriteRequest = serde_json::from_str(request)
        .map_err(|e| ApiError(format!("invalid export on save request: {e}")))?;
    let files = plan(doc, &request)?;
    let waiting: Vec<&SavedFile> = files.iter().filter(|f| f.result.is_none()).collect();
    let copy = if waiting.is_empty() {
        None
    } else {
        // The plates' bodies may be hidden ones.
        let all = waiting
            .iter()
            .any(|f| f.command.contains_key("plates") || f.command.contains_key("plate"));
        let mut copy = doc
            .fork_for_export(all)
            .map_err(|e| ApiError(e.to_string()))?
            .ok_or_else(|| {
                ApiError("the design cannot be exported in the background".to_owned())
            })?;
        copy.set_monitor(monitor);
        Some(copy)
    };
    Ok(ExportOnSaveRun {
        doc: copy,
        files,
        rolled_back: doc.is_rolled_back(),
    })
}

impl<K: Kernel> ExportOnSaveRun<K> {
    /// Whether every file is as it was: nothing to run.
    pub fn is_settled(&self) -> bool {
        self.files.iter().all(|file| file.result.is_some())
    }

    /// Writes the files not settled yet; `stopped` asks whether to give up.
    /// Returns the command's answer.
    pub fn run(&mut self, stopped: &dyn Fn() -> bool) -> Value {
        if let Some(doc) = &mut self.doc {
            for file in &mut self.files {
                file.write(doc, stopped);
            }
        }
        json!({
            "files": self.files.iter().map(|f| f.result.clone()).collect::<Vec<_>>(),
            "rolled_back": self.rolled_back,
        })
    }

    /// Takes the files written since the run was made (another save's, that
    /// this one waited for), as the request's `written`, so that they are
    /// known as this design's and not written again when nothing changed.
    pub fn know(&mut self, written: &str) -> Result<(), ApiError> {
        let written: BTreeMap<String, WrittenFile> = serde_json::from_str(written)
            .map_err(|e| ApiError(format!("invalid export on save request: {e}")))?;
        for file in &mut self.files {
            file.know(&written);
        }
        Ok(())
    }

    /// The user lets the files that MitCad did not write be replaced: the
    /// next [`ExportOnSaveRun::run`] writes them, and answers of them alone.
    pub fn replace(&mut self) {
        self.files.retain(|file| {
            file.result
                .as_ref()
                .is_some_and(|r| r["status"] == "foreign")
        });
        for file in &mut self.files {
            file.replace = true;
            file.result = None;
        }
    }
}
