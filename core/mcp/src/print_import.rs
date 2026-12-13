// SPDX-License-Identifier: MIT
//! MCP print imports: snapshot every source through Workspace, then run
//! the ordinary design import with no filesystem or installed-library reader.
//! The headless server's workspace is its `--workspace`; the live
//! application's is its folders for designs (mitcad#4404). Here, below
//! the bridges, where the unit tests of the folder rules run (mitcad#4488,
//! `print_import_tests.rs`); the import into the document is the bridges'
//! (`core/ffi/src/mcp/print_import.rs`).

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use mitcad_model::print_files::installed::{self, ResolvedPreset};
use mitcad_model::print_files::{self, Imported};
use mitcad_model::print_keys::Dialect;
use mitcad_model::{ModelError, RecomputeMonitor};
use mitcad_model_api::{PrintImportReader, validate_print_import_command};
use serde_json::{Map, Value};

use crate::workspace::{MAX_DOCUMENT_BYTES, Workspace, path_text, read_bounded, shown};

const MAX_PRESET_FILES: usize = 4096;

/// A nonempty string field.
fn string<'a>(value: &'a Value, field: &str) -> Result<&'a str, String> {
    value
        .get(field)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("{field} must be a nonempty string"))
}

/// Whether `command` is one of the print imports, which read files.
pub fn is_print_import(command: &Value) -> bool {
    matches!(
        command["cmd"].as_str(),
        Some("import_print_profile" | "import_slicer_presets")
    )
}

/// A print import's sources, read before the import: the import reads
/// only these.
pub struct PreparedPrintImport {
    source: Option<(String, Vec<u8>, Option<ResolvedPreset>)>,
    presets: BTreeMap<PathBuf, ResolvedPreset>,
}

fn invalid(message: impl Into<String>) -> ModelError {
    ModelError::Invalid(message.into())
}

impl PrintImportReader for PreparedPrintImport {
    fn read_print_file(
        &self,
        path: &str,
        dialect: Option<Dialect>,
    ) -> Result<Imported, ModelError> {
        let Some((source, bytes, resolved)) = &self.source else {
            return Err(invalid("print import source was not prepared"));
        };
        if source != path {
            return Err(invalid(
                "print import source differs from the prepared source",
            ));
        }
        let name = Path::new(path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(path);
        mitcad_model::reader_guard::catch_panic(
            path,
            || {
                let resolved_bytes = resolved
                    .as_ref()
                    .map(|preset| Value::Object(preset.map.clone()).to_string());
                let data = resolved_bytes
                    .as_ref()
                    .map_or(bytes.as_slice(), |text| text.as_bytes());
                let mut imported = print_files::read_file(name, data, dialect).map_err(invalid)?;
                if let Some(resolved) = resolved {
                    for note in &mut imported.report.filaments {
                        note.inherits.clone_from(&resolved.chain);
                        note.missing.clone_from(&resolved.missing);
                    }
                }
                Ok(imported)
            },
            ModelError::Invalid,
        )
    }

    fn resolve_preset(&self, _folder: &Path, path: &Path) -> Result<ResolvedPreset, ModelError> {
        self.presets
            .get(path)
            .cloned()
            .ok_or_else(|| invalid("preset source was not prepared"))
    }
}

/// A shared bound for a whole model_command call, not one array entry.
pub struct PreparationBudget {
    bytes: u64,
    files: usize,
    entries: usize,
    monitor: Option<Arc<RecomputeMonitor>>,
}

impl PreparationBudget {
    /// A new budget; `monitor` cancels the preparation.
    pub fn new(monitor: Option<Arc<RecomputeMonitor>>) -> Self {
        Self {
            bytes: 0,
            files: 0,
            entries: 0,
            monitor,
        }
    }

    /// The monitor's reason when the call was cancelled.
    pub fn check(&self) -> Result<(), String> {
        match self
            .monitor
            .as_ref()
            .and_then(|monitor| monitor.cancel_reason())
        {
            Some(reason) => Err(reason),
            None => Ok(()),
        }
    }

    fn read(&mut self, workspace: &Workspace, path: &Path) -> Result<Vec<u8>, String> {
        self.check()?;
        self.files += 1;
        if self.files > MAX_PRESET_FILES {
            return Err("print sources exceed the MCP file count limit".to_owned());
        }
        let confined = workspace.read_path(path_text(path)?)?;
        let bytes = read_bounded(&confined, MAX_DOCUMENT_BYTES.saturating_sub(self.bytes))
            .map_err(|e| e.to_string())?;
        self.bytes += bytes.len() as u64;
        self.check()?;
        Ok(bytes)
    }

    fn resolved(&mut self, resolved: &ResolvedPreset) -> Result<(), String> {
        // Count expanded maps too: many children can share one large base.
        // Counting serialization avoids allocating another copy to measure it.
        struct Counter {
            remaining: u64,
            written: u64,
        }
        impl Write for Counter {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                if bytes.len() as u64 > self.remaining {
                    return Err(std::io::Error::other(
                        "prepared print sources exceed the MCP file size limit",
                    ));
                }
                self.remaining -= bytes.len() as u64;
                self.written += bytes.len() as u64;
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        self.check()?;
        let mut counter = Counter {
            remaining: MAX_DOCUMENT_BYTES.saturating_sub(self.bytes),
            written: 0,
        };
        serde_json::to_writer(&mut counter, &resolved.map).map_err(|e| e.to_string())?;
        self.bytes += counter.written;
        self.check()
    }

    fn visit(&mut self) -> Result<(), String> {
        self.check()?;
        self.entries += 1;
        if self.entries > MAX_PRESET_FILES {
            return Err("preset directory entries exceed the MCP file count limit".to_owned());
        }
        Ok(())
    }
}

/// An in-memory input set; reads are charged to the call's shared budget.
#[derive(Default)]
struct PresetFiles {
    files: BTreeMap<PathBuf, Map<String, Value>>,
}

impl PresetFiles {
    fn read(
        &mut self,
        workspace: &Workspace,
        path: &Path,
        budget: &mut PreparationBudget,
    ) -> Result<(), String> {
        if self.files.contains_key(path) {
            return Ok(());
        }
        let bytes = budget.read(workspace, path)?;
        if let Ok(map) = serde_json::from_slice(&bytes) {
            self.files.insert(path.to_path_buf(), map);
        }
        Ok(())
    }

    fn tree(
        &mut self,
        workspace: &Workspace,
        path: &Path,
        depth: usize,
        seen: &mut BTreeSet<PathBuf>,
        budget: &mut PreparationBudget,
    ) -> Result<(), String> {
        let canonical = match std::fs::canonicalize(path) {
            Ok(path) => workspace.confined(path)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(format!("cannot open preset folder: {error}")),
        };
        if !canonical.is_dir() {
            return Err("preset folder must be a directory".to_owned());
        }
        if !seen.insert(canonical) {
            return Err("preset folders contain a directory cycle".to_owned());
        }
        let mut entries = Vec::new();
        for entry in std::fs::read_dir(path).map_err(|e| e.to_string())? {
            budget.visit()?;
            entries.push(entry.map_err(|e| e.to_string())?);
        }
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let path = entry.path();
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            if kind.is_dir() || kind.is_symlink() {
                // Check a link before following it, even if it names a folder.
                let target =
                    workspace.confined(std::fs::canonicalize(&path).map_err(|e| e.to_string())?)?;
                if target.is_dir() {
                    if depth > 0 {
                        self.tree(workspace, &path, depth - 1, seen, budget)?;
                    }
                    continue;
                }
            }
            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
            {
                self.read(workspace, &path, budget)?;
            }
        }
        Ok(())
    }

    fn resolve(&self, folder: &Path, path: &Path) -> Result<ResolvedPreset, String> {
        let resolved = installed::resolve_preset_from_files(folder, path, &self.files)?;
        if let Some(missing) = &resolved.missing {
            return Err(format!(
                "inherited preset {missing} is missing from the confined workspace sources"
            ));
        }
        Ok(resolved)
    }
}

/// Whether a file is a Bambu-family preset (`.json`) that inherits from
/// another (`inherits`) or includes templates (`include`, mitcad#2008):
/// such a preset is resolved through the confined slicer folder.
fn builds_on_another(path: &Path, bytes: &[u8]) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        && serde_json::from_slice::<Map<String, Value>>(bytes)
            .is_ok_and(|map| installed::builds_on_another(&map))
}

impl Workspace {
    fn preset_folder(&self, path: &str) -> Result<PathBuf, String> {
        let candidate = self.candidate(path)?;
        let canonical = std::fs::canonicalize(&candidate).map_err(|e| {
            // The live application's words (mitcad#4404).
            if self.listed.is_some() {
                format!("The folder {} does not exist.", shown(&candidate))
            } else {
                e.to_string()
            }
        })?;
        let path = self.confined(canonical)?;
        if !path.is_dir() {
            return Err("preset folder must be a directory".to_owned());
        }
        Ok(path)
    }

    fn preset_sources(
        &self,
        folder: &Path,
        paths: &[PathBuf],
        budget: &mut PreparationBudget,
    ) -> Result<PresetFiles, String> {
        let mut files = PresetFiles::default();
        for path in paths {
            files.read(self, path, budget)?;
        }
        let mut accounts = BTreeSet::new();
        for path in paths {
            if let Ok(relative) = path.strip_prefix(folder.join("user"))
                && let Some(account) = relative.components().next()
            {
                accounts.insert(folder.join("user").join(account.as_os_str()));
            }
        }
        for account in accounts {
            files.tree(self, &account, 2, &mut BTreeSet::new(), budget)?;
        }
        if !paths.is_empty() {
            files.tree(
                self,
                &folder.join("system"),
                4,
                &mut BTreeSet::new(),
                budget,
            )?;
        }
        Ok(files)
    }

    /// A print import's sources read from the workspace under `budget`
    /// (the file, or the preset folder with each selected and inherited
    /// preset), and the command with their resolved paths.
    pub fn prepare_print_import(
        &self,
        command: &Value,
        budget: &mut PreparationBudget,
    ) -> Result<(Value, PreparedPrintImport), String> {
        validate_print_import_command(command).map_err(|e| e.to_string())?;
        let mut command = command.clone();
        let mut prepared = PreparedPrintImport {
            source: None,
            presets: BTreeMap::new(),
        };
        if command["cmd"] == "import_print_profile" {
            let path = self.read_path(string(&command, "path")?)?;
            let source = path_text(&path)?.to_owned();
            let bytes = budget.read(self, &path)?;
            let resolved = if builds_on_another(&path, &bytes) {
                // Infer only a local slicer layout. Never discover installed
                // folders, or search ancestors beyond the workspace root.
                let folder = path.ancestors().skip(1).take_while(|p| self.contains(p))
                    .find(|p| matches!(p.file_name().and_then(|n| n.to_str()), Some("user" | "system"))
                        && path.strip_prefix(p).is_ok_and(|r| r.components().count() >= 3))
                    .and_then(Path::parent)
                    .filter(|p| self.contains(p))
                    .ok_or_else(|| "JSON that inherits or includes presets requires a confined slicer folder; use import_slicer_presets with folder".to_owned())?;
                let files = self.preset_sources(folder, std::slice::from_ref(&path), budget)?;
                let resolved = files.resolve(folder, &path)?;
                budget.resolved(&resolved)?;
                Some(resolved)
            } else {
                None
            };
            command["path"] = Value::String(source.clone());
            prepared.source = Some((source, bytes, resolved));
        } else {
            let folder = self.preset_folder(string(&command, "folder")?)?;
            let presets = command["presets"]
                .as_array_mut()
                .ok_or_else(|| "presets must be an array".to_owned())?;
            let mut paths = Vec::new();
            for preset in presets {
                let path = self.read_path(string(preset, "path")?)?;
                preset["path"] = Value::String(path_text(&path)?.to_owned());
                paths.push(path);
            }
            let files = self.preset_sources(&folder, &paths, budget)?;
            for path in paths {
                let resolved = files.resolve(&folder, &path)?;
                budget.resolved(&resolved)?;
                prepared.presets.insert(path, resolved);
            }
            command["folder"] = Value::String(path_text(&folder)?.to_owned());
        }
        Ok((command, prepared))
    }
}

/// The field the live application adds to an agent's print import
/// (mitcad#4404, `app/MainWindowMcp.cpp#MainWindow::mcpCommand`): its
/// folders for designs, the only places the import reads from. The live
/// validation refuses it from the agent (the import's fields are closed).
pub const FOLDERS_FIELD: &str = "mcp_folders";

/// Whether `command` is a live agent's print import (mitcad#4404): one
/// the application gave its folders for designs.
pub fn is_folder_print_import(command: &Value) -> bool {
    is_print_import(command) && command.get(FOLDERS_FIELD).is_some()
}

/// The folders for designs the application gave a live agent's print
/// import ([`FOLDERS_FIELD`], taken out of `command`) as the workspace its
/// sources are read from (mitcad#4404).
pub fn take_folder_workspace(command: &mut Value) -> Result<Workspace, String> {
    let folders = command
        .as_object_mut()
        .and_then(|map| map.remove(FOLDERS_FIELD))
        .unwrap_or(Value::Null);
    let folders: Vec<String> = serde_json::from_value(folders)
        .map_err(|_| format!("{FOLDERS_FIELD} must be a list of folders"))?;
    Workspace::for_folders(&folders)
}

/// A live agent's print import (mitcad#4404) before the application adds
/// its folders for designs ([`FOLDERS_FIELD`]): into the design only
/// (`into` left out or `design`, no `project`), with the import's own
/// fields only, and without references to earlier entries, as the
/// headless server takes it.
pub fn validate_live_print_import(request: &Value) -> Result<(), String> {
    let mut plain = request.clone();
    if let Some(map) = plain.as_object_mut() {
        map.remove("as");
    }
    if crate::has_refs(&plain) {
        return Err(
            "a print import reads the files it names, so it takes no references to earlier entries"
                .to_owned(),
        );
    }
    validate_print_import_command(&plain).map_err(|error| error.to_string())
}
