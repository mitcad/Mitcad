// SPDX-License-Identifier: MIT
//! A library's index (mitcad#6102): an optional file beside the manifest
//! ([`LIBRARY_INDEX`]) with what the lists of libraries read from the
//! designs, so that a component's sizes, options, form fields, part numbers
//! and mount frames are known without its design. The format is in
//! `docs/libraries.md`, "The index".
//!
//! It keeps no answers: for each design the part of it that the options are
//! worked out from ([`mitcad_model::file::design_choices`]) and, for a
//! design of several parts, its mount frames with their bodies. Every
//! reader works on that as on the design itself ([`DesignRead`]), so the
//! answers are the same with and without an index.
//!
//! An entry names the design it was made from by the id git gives the file.
//! One whose design has another id in the version read (a design changed
//! after the index was written) is not used: the design is read, as in a
//! library without an index.

use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use gix::ObjectId;
use mitcad_model::DocState;
use mitcad_model::modeled_threads::DesignThreads;
use mitcad_model::piping_parts::{DesignEnds, design_ends, lacks_open_values, row_ends};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::api;
use super::flow::IndexedFlow;
use super::kept_designs::DesignState;
use super::manifest::{LIBRARY_MANIFEST, Manifest, ManifestComponent, valid_path};
use super::parts::{DesignFrame, design_frames};
use crate::VcsError;

/// The index at a library's root, beside the manifest.
pub const LIBRARY_INDEX: &str = "mitcad-library-index.json";
/// The `format` of an index.
pub const INDEX_FORMAT: &str = "mitcad-library-index";
/// The version of the format this build writes and reads.
pub const INDEX_VERSION: u32 = 1;
/// The largest index read or written.
pub const MAX_INDEX: usize = 32 << 20;

/// What the index keeps of a design.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct IndexedDesign {
    /// The id git gives the design's file: the design the rest is of.
    pub design: String,
    /// Its parameters and configuration table as a design file without
    /// features; none for a design with nothing to choose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choices: Option<Value>,
    /// Its mount frames, for a design of several parts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames: Option<Vec<DesignFrame>>,
    /// Its threads (mitcad#6716); none in an index written before it kept
    /// them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threads: Option<IndexedThreads>,
    /// Its flow data (mitcad#7193); none in an index written before it kept
    /// them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow: Option<IndexedFlow>,
    /// Its pipe ends in each of its sizes (mitcad#7161), for a piping
    /// component; none in an index written before it kept them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pipe_ends: Option<Vec<DesignEnds>>,
}

/// The threads of a design as the index keeps them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexedThreads {
    /// It has a thread.
    pub any: bool,
    /// It has a cosmetic thread, which Modeled Threads builds modeled.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub choice: bool,
    /// Its other rows or options may have other threads: the design says.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub conditional: bool,
}

impl IndexedThreads {
    fn of(state: &DocState) -> Self {
        let threads = DesignThreads::of(state);
        Self {
            any: threads.any,
            choice: threads.choice,
            conditional: DesignThreads::conditional(state),
        }
    }
}

/// `mitcad-library-index.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LibraryIndex {
    pub format: String,
    pub version: u32,
    /// By the design's path in the library.
    #[serde(default)]
    pub designs: BTreeMap<String, IndexedDesign>,
}

fn blob_id(data: &[u8]) -> Result<ObjectId, String> {
    gix::objs::compute_hash(gix::hash::Kind::Sha1, gix::objs::Kind::Blob, data)
        .map_err(|e| e.to_string())
}

impl IndexedDesign {
    /// The entry of a design file's bytes; with its mount frames when
    /// `with_frames`.
    pub fn of(data: &[u8], with_frames: bool) -> Result<Self, String> {
        let text = std::str::from_utf8(data).map_err(|_| "it is not text".to_owned())?;
        let choices =
            mitcad_model_commands::file::design_choices(text).map_err(|e| e.to_string())?;
        let frames = if with_frames {
            let design: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
                .map_err(|e| e.to_string())?;
            Some(design_frames(&design))
        } else {
            None
        };
        let (state, _) = mitcad_model::file::load_state(text).map_err(|e| e.to_string())?;
        Ok(Self {
            design: blob_id(data)?.to_string(),
            choices,
            frames,
            threads: Some(IndexedThreads::of(&state)),
            flow: Some(IndexedFlow::of(&state)),
            pipe_ends: None,
        })
    }

    /// The entry read as the design is.
    pub(super) fn read(&self) -> DesignRead {
        DesignRead {
            json: self.choices.clone().unwrap_or_else(
                || json!({"format": "mitcad", "version": 2, "parameters": [], "features": []}),
            ),
            text: None,
            frames: self.frames.clone(),
            threads: self.threads,
            flow: self.flow.clone(),
            pipe_ends: self.pipe_ends.clone(),
            state: OnceCell::new(),
        }
    }
}

impl LibraryIndex {
    /// An index's file read; one of another format or version is an error.
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        if data.len() > MAX_INDEX {
            return Err("it is too large".to_owned());
        }
        let index: Self = serde_json::from_slice(data).map_err(|e| e.to_string())?;
        if index.format != INDEX_FORMAT || index.version != INDEX_VERSION {
            return Err("it is not of a format this MitCad reads".to_owned());
        }
        Ok(index)
    }

    /// The index of the designs a manifest lists, read by `read`; and what
    /// is wrong with the designs that have no entry, each by its component.
    /// Every entry is checked: a component answers with it as with its
    /// design.
    pub fn of(
        manifest: &Manifest,
        read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
    ) -> (Self, Vec<String>) {
        let mut index = Self {
            format: INDEX_FORMAT.to_owned(),
            version: INDEX_VERSION,
            designs: BTreeMap::new(),
        };
        let mut problems = Vec::new();
        for component in &manifest.components {
            let entry = read(&component.path)
                .and_then(|data| indexed_component(manifest, component, &data));
            match entry {
                Ok(entry) => {
                    index.designs.insert(component.path.clone(), entry);
                }
                Err(e) => problems.push(format!("{}: {}: {e}", component.id, component.path)),
            }
        }
        (index, problems)
    }

    /// The file's text: each design on a line of its own, so that a new
    /// version of a library changes the lines of the designs that changed.
    pub fn text(&self) -> String {
        let quoted = |text: &str| Value::from(text).to_string();
        let mut out = format!(
            "{{\n  \"format\": {},\n  \"version\": {},\n  \"designs\": {{",
            quoted(&self.format),
            self.version
        );
        for (i, (path, entry)) in self.designs.iter().enumerate() {
            let entry = serde_json::to_string(entry).expect("an index's entry serializes");
            out.push_str(if i == 0 { "\n    " } else { ",\n    " });
            out.push_str(&format!("{}: {entry}", quoted(path)));
        }
        out.push_str(if self.designs.is_empty() {
            "}\n}\n"
        } else {
            "\n  }\n}\n"
        });
        out
    }
}

/// The entry of a component's design, checked against the design.
fn indexed_component(
    manifest: &Manifest,
    component: &ManifestComponent,
    data: &[u8],
) -> Result<IndexedDesign, String> {
    // Components of one design share its entry.
    let of_parts = manifest
        .components
        .iter()
        .any(|c| c.path == component.path && !c.parts.is_empty());
    let mut entry = IndexedDesign::of(data, of_parts)?;
    let whole = DesignRead::of(data).ok_or_else(|| "it is not a design".to_owned())?;
    // A piping component's ends in every size (mitcad#7161).
    let piping = manifest
        .components
        .iter()
        .find(|c| c.path == component.path && c.piping.is_some());
    if let Some(piping) = piping
        && let Some(state) = whole.state()
    {
        let length = super::piping::length_option(piping);
        entry.pipe_ends = Some(design_ends(state, &piping.name, length.as_deref())?);
    }
    if api::answers(manifest, component, &whole) != api::answers(manifest, component, &entry.read())
    {
        return Err("its sizes and options cannot be kept in the index".to_owned());
    }
    Ok(entry)
}

/// A component's design as the lists read it: the design itself, or what
/// the library's index keeps of it.
pub(super) struct DesignRead {
    /// The design file's JSON (of an index without the rest of it).
    pub json: Value,
    /// Its text, when it was read from the design.
    text: Option<String>,
    /// Its mount frames, when they are the index's.
    frames: Option<Vec<DesignFrame>>,
    /// Its threads, when they are the index's.
    threads: Option<IndexedThreads>,
    /// Its flow data, when they are the index's.
    flow: Option<IndexedFlow>,
    /// Its pipe ends, when they are the index's (mitcad#7161).
    pipe_ends: Option<Vec<DesignEnds>>,
    /// Read when it is first asked for.
    state: OnceCell<Option<DocState>>,
}

impl DesignRead {
    pub fn of(data: &[u8]) -> Option<Self> {
        let text = std::str::from_utf8(data)
            .ok()?
            .trim_start_matches('\u{feff}')
            .to_owned();
        Some(Self {
            json: serde_json::from_str(&text).ok()?,
            text: Some(text),
            frames: None,
            threads: None,
            flow: None,
            pipe_ends: None,
            state: OnceCell::new(),
        })
    }

    /// The design's state (of an index: its parameters and table).
    pub fn state(&self) -> Option<&DocState> {
        let read = || {
            let state = match &self.text {
                Some(text) => mitcad_model::file::load_state(text),
                None => mitcad_model::file::load_state(&self.json.to_string()),
            };
            state.ok().map(|(state, _)| state)
        };
        self.state.get_or_init(read).as_ref()
    }

    /// The design's threads as it is saved (mitcad#6716); None when an
    /// index that does not keep them is all that was read.
    pub fn threads(&self) -> Option<IndexedThreads> {
        if self.text.is_none() {
            return self.threads;
        }
        self.state().map(IndexedThreads::of)
    }

    /// The design's flow data as the index keeps them (mitcad#7193); None
    /// when an index that does not keep them is all that was read.
    pub fn flow(&self) -> Option<IndexedFlow> {
        if self.text.is_none() {
            return self.flow.clone();
        }
        self.state().map(IndexedFlow::of)
    }

    /// How long the design's text is; nothing for an index's.
    pub fn text_bytes(&self) -> usize {
        self.text.as_ref().map_or(0, String::len)
    }

    /// Its state alone, the rest let go; None for a design that has none.
    pub fn into_state(self) -> Option<DesignState> {
        self.state()?;
        Some(DesignState {
            whole: self.text.is_some(),
            threads: self.threads,
            state: self.state.into_inner()??,
        })
    }

    /// The design's pipe ends in each of its sizes (mitcad#7161), `length`
    /// the option its pipe is cut to length by; None when they cannot be
    /// read, or an index that does not keep them is all that was read.
    pub fn pipe_ends(&self, label: &str, length: Option<&str>) -> Option<Vec<DesignEnds>> {
        if self.text.is_none() {
            return self.pipe_ends.clone();
        }
        let state = self.state()?;
        // (A component does not leave Piping for its many choices: its rows
        // are there, as in an index written before it had the choices.)
        design_ends(state, label, length)
            .or_else(|_| row_ends(state, label, length))
            .ok()
    }

    /// Whether these are an index's pipe ends written before an index had
    /// the values of the options that the rows leave open (mitcad#7429):
    /// the design says the rest.
    pub fn lacks_open_values(&self, length: Option<&str>) -> bool {
        self.text.is_none()
            && self.pipe_ends.as_ref().is_some_and(|sizes| {
                self.state()
                    .is_some_and(|state| lacks_open_values(state, sizes, length))
            })
    }

    /// Whether the design itself was read, with its features.
    pub fn is_whole(&self) -> bool {
        self.text.is_some()
    }

    /// The design's mount frames.
    pub fn frames(&self) -> Vec<DesignFrame> {
        match &self.frames {
            Some(frames) => frames.clone(),
            None => design_frames(&self.json),
        }
    }
}

/// A design's bytes in a library folder.
fn folder_design(dir: &Path, path: &str) -> Result<Vec<u8>, String> {
    if !valid_path(path) {
        return Err("it is not a path inside the library".to_owned());
    }
    let full = dir.join(path);
    let meta = fs::symlink_metadata(&full).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("it is not a file".to_owned());
    }
    fs::read(&full).map_err(|e| e.to_string())
}

/// `library_index`: writes the index of the library in `dir` from its
/// designs as they are now. Nothing is written when a design cannot be
/// indexed (`errors`): a library with an index has every design in it.
pub(super) fn index_command(command: &Value) -> Result<Value, VcsError> {
    let dir = crate::absolute(Path::new(crate::api::text(command, "dir")?))?;
    let manifest: Manifest = super::manifest::read_json(
        &super::read_file(&dir.join(LIBRARY_MANIFEST))?,
        LIBRARY_MANIFEST,
    )
    .map_err(VcsError::File)?;
    let (index, mut errors) = LibraryIndex::of(&manifest, &|path| folder_design(&dir, path));
    let text = index.text();
    if text.len() > MAX_INDEX {
        errors.push("the library's index would be too large".to_owned());
    }
    if errors.is_empty() {
        let path = dir.join(LIBRARY_INDEX);
        mitcad_model::file::write_atomically(&path, text.as_bytes())
            .map_err(|e| crate::io_error("write", &path, e))?;
    }
    Ok(json!({
        "dir": dir.to_string_lossy(),
        "id": manifest.id,
        "file": LIBRARY_INDEX,
        "ok": errors.is_empty(),
        "designs": index.designs.len(),
        "bytes": text.len(),
        "errors": errors,
    }))
}

/// What is wrong with the index of a library folder, in words: None when it
/// has none or the one it has is that of its designs.
pub(super) fn folder_problem(dir: &Path, manifest: &Manifest) -> Option<String> {
    let path = dir.join(LIBRARY_INDEX);
    if fs::symlink_metadata(&path).is_err() {
        return None;
    }
    let read = fs::read(&path)
        .map_err(|e| e.to_string())
        .and_then(|data| LibraryIndex::parse(&data));
    match read {
        Err(e) => Some(format!(
            "the library's index cannot be read: {e}. Write it again with mitcad-cli library index"
        )),
        // A design that cannot be indexed is the rest of the check's to
        // name; it has no entry in either.
        Ok(index) => {
            let mut whole = LibraryIndex::of(manifest, &|p| folder_design(dir, p)).0;
            // An index written before it kept the threads (mitcad#6716) or
            // the flow data (mitcad#7193) still answers for the rest.
            for (path, entry) in &mut whole.designs {
                if index.designs.get(path).is_some_and(|e| e.threads.is_none()) {
                    entry.threads = None;
                }
                if index.designs.get(path).is_some_and(|e| e.flow.is_none()) {
                    entry.flow = None;
                }
                // Nor the pipe ends (mitcad#7161).
                if index
                    .designs
                    .get(path)
                    .is_some_and(|e| e.pipe_ends.is_none())
                {
                    entry.pipe_ends = None;
                }
            }
            (index != whole).then(|| {
                "the library's index does not match its designs: write it again with mitcad-cli \
                 library index"
                    .to_owned()
            })
        }
    }
}

/// The index of a library folder after a component's design became `design`
/// (`library_add`), to be written with it: None for a library without an
/// index, or one whose index or design the check has to name.
pub(super) fn with_design(
    dir: &Path,
    manifest: &Manifest,
    component: &ManifestComponent,
    design: &str,
) -> Option<(PathBuf, Vec<u8>)> {
    let path = dir.join(LIBRARY_INDEX);
    let mut index = LibraryIndex::parse(&fs::read(&path).ok()?).ok()?;
    let entry = indexed_component(manifest, component, design.as_bytes()).ok()?;
    index.designs.insert(component.path.clone(), entry);
    // A component moved to another path leaves its old design's entry.
    index
        .designs
        .retain(|path, _| manifest.components.iter().any(|c| &c.path == path));
    Some((path, index.text().into_bytes()))
}
