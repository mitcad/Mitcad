// SPDX-License-Identifier: MIT
//! The library sources of a design (`library_sources`): each library part
//! that BUILD placed, kept once whatever its row or length, with the
//! library record, the design's text and the manifest's `build`,
//! `supplier`, `part_number` and `supplier_url` as they were at that
//! version. A single-file design keeps the text inside; a design in a
//! project keeps it in the project's store, as base features keep their
//! B-rep data (`file/mod.rs`). Derived parts are made from it, so the design
//! needs no library to open or recompute.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::SourceId;
use crate::document::DocState;
use crate::file::{BlobStore, Sha256};
use crate::library::{LibraryRef, LibraryRow, LibrarySource, SupplierPart};

/// Largest design text of a library source, read from a project's store
/// or taken from a library (mitcad#928): a library component's design with
/// its B-rep data inside, far below this.
pub const MAX_DESIGN_TEXT: u64 = 512 << 20;

/// Most design text all library sources of one design may decode from a
/// project's store together (mitcad#928).
pub const MAX_DESIGN_TEXTS: u64 = 2 << 30;

/// Why a store file's design text is not read.
#[derive(Debug, PartialEq)]
enum Inflated {
    /// It decodes to more than the limit.
    TooLarge,
    /// It is not complete zlib data of UTF-8 text.
    Damaged,
}

/// The text in a store file, decoded to at most `limit` bytes: the
/// inflating stops at the limit and the text's buffer never grows past it,
/// so a zlib bomb allocates no more.
fn inflate_design(mut stored: &[u8], limit: u64) -> Result<String, Inflated> {
    use miniz_oxide::{DataFormat, MZFlush, MZStatus, inflate::stream};
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let mut state = stream::InflateState::new_boxed(DataFormat::Zlib);
    let mut chunk = [0u8; 64 * 1024];
    let mut out: Vec<u8> = Vec::new();
    loop {
        let result = stream::inflate(&mut state, stored, &mut chunk, MZFlush::None);
        stored = &stored[result.bytes_consumed..];
        let written = &chunk[..result.bytes_written];
        if written.len() > limit - out.len() {
            return Err(Inflated::TooLarge);
        }
        if out.capacity() - out.len() < written.len() {
            let wanted = out
                .capacity()
                .saturating_mul(2)
                .max(out.len() + written.len())
                .min(limit);
            out.reserve_exact(wanted - out.len());
        }
        out.extend_from_slice(written);
        match result.status {
            Ok(MZStatus::StreamEnd) => break,
            Ok(MZStatus::Ok) if result.bytes_consumed > 0 || result.bytes_written > 0 => {}
            _ => return Err(Inflated::Damaged),
        }
    }
    if !stored.is_empty() {
        return Err(Inflated::Damaged);
    }
    String::from_utf8(out).map_err(|_| Inflated::Damaged)
}

/// A source's design: its text (none while a project's reference is not
/// resolved) and the definition state read from it once.
#[derive(Clone)]
pub struct SourceDesign {
    pub sha256: Sha256,
    text: Option<Arc<str>>,
    state: Arc<OnceLock<Result<Arc<DocState>, String>>>,
}

impl SourceDesign {
    /// A design with its text.
    pub fn new(text: String) -> Self {
        Self {
            sha256: Sha256::of(text.as_bytes()),
            text: Some(Arc::from(text)),
            state: Arc::default(),
        }
    }

    /// A reference into a project's store, not yet read.
    pub fn reference(sha256: Sha256) -> Self {
        Self {
            sha256,
            text: None,
            state: Arc::default(),
        }
    }

    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }

    pub fn is_reference(&self) -> bool {
        self.text.is_none()
    }

    /// The design's definition state, read once.
    pub fn state(&self) -> Result<Arc<DocState>, String> {
        let Some(text) = &self.text else {
            return Err(format!(
                "its design {} is missing from the project store",
                self.sha256
            ));
        };
        self.state
            .get_or_init(|| {
                crate::file::load_state(text)
                    .map(|(state, _)| Arc::new(state))
                    .map_err(|e| format!("its design cannot be read: {e}"))
            })
            .clone()
    }
}

impl fmt::Debug for SourceDesign {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SourceDesign")
            .field("sha256", &self.sha256)
            .field("resolved", &self.text.is_some())
            .finish()
    }
}

impl PartialEq for SourceDesign {
    fn eq(&self, other: &Self) -> bool {
        self.sha256 == other.sha256 && self.text.is_some() == other.text.is_some()
    }
}

/// One library source (`S1`).
#[derive(Debug, Clone, PartialEq)]
pub struct LibrarySourceDef {
    pub id: SourceId,
    /// The library, its version, the component and its path, licence and
    /// authors; `designation` is the library's pattern (`Profile 30x30
    /// B8 L={L}`), `config` is left out (each derived part has its row).
    pub library: LibraryRef,
    /// The component's name and standard in the library.
    pub name: String,
    pub standard: String,
    pub design: SourceDesign,
    /// The manifest's `build` block at that version.
    pub build: Option<Value>,
    pub supplier: String,
    pub part_number: String,
    pub supplier_url: String,
    /// The standards and the suppliers' articles of the design's
    /// configuration rows (mitcad#949), by the row's name, as the manifest
    /// gives them: what `{standard}` is in a part's designation
    /// (mitcad#6281), and the articles a component with options records
    /// (mitcad#6298). Empty when the manifest gives none, and in a design
    /// saved before they were kept (then `standard`, and no articles).
    pub rows: BTreeMap<String, LibraryRow>,
    /// A section of a sketch of the design (mitcad#5762, Profile's Custom
    /// Sketch Profile): the sketch and the region its design is made of
    /// and follows (`sketch_section.rs`); None for a library's part.
    pub section: Option<super::SketchSection>,
    /// The manifest's `piping` block at that version (mitcad#7161): what
    /// the Piping tool reads of a placed part without its library. None for
    /// a part that is no piping component.
    pub piping: Option<Value>,
}

/// The standards and suppliers' articles of a library component's rows
/// (mitcad#949), by the row's name; a row with neither is left out.
fn row_blocks(source: &LibrarySource) -> BTreeMap<String, LibraryRow> {
    source
        .rows
        .iter()
        .filter(|(_, row)| !row.standards.is_empty() || !row.supplier_parts.is_empty())
        .map(|(name, row)| (name.clone(), row.clone()))
        .collect()
}

impl LibrarySourceDef {
    /// What derived parts read of it, for the recompute cache: its design,
    /// its `build` and the sketch region it is a section of; None while its
    /// design is not resolved.
    pub(crate) fn version(&self) -> Option<u128> {
        self.design.text()?;
        let mut fingerprint = crate::fingerprint::Fingerprint::new("library source");
        fingerprint.str(&self.design.sha256.to_string());
        serde_json::to_writer(&mut fingerprint, &self.build).expect("JSON values serialize");
        // (A library's part as before: its key unchanged.)
        if let Some(section) = &self.section {
            serde_json::to_writer(&mut fingerprint, section).expect("sections serialize");
        }
        Some(fingerprint.finish())
    }

    /// The source as BUILD reads it from a library (the class `remote`
    /// commands): a design whose B-rep data is in the library's store is
    /// written again as a single file, so the text holds everything.
    pub fn from_library(id: SourceId, source: &LibrarySource) -> Result<Self, String> {
        let text = if source.store.is_empty() {
            source.text.clone()
        } else {
            let (state, _) = crate::file::load_state_in(&source.text, &source.store)
                .map_err(|e| format!("{} in {}: {e}", source.path, source.library))?;
            if crate::file::has_references(&state) {
                return Err(format!(
                    "{} in {}: B-rep data it refers to is missing",
                    source.path, source.library
                ));
            }
            crate::file::single_file(&state)
        };
        // A larger text would not be read back from a project's store.
        if text.len() as u64 > MAX_DESIGN_TEXT {
            return Err(format!(
                "{} in {}: its design is {} bytes, more than {MAX_DESIGN_TEXT}",
                source.path,
                source.library,
                text.len()
            ));
        }
        Ok(Self {
            id,
            library: LibraryRef {
                library: source.library.clone(),
                url: source.url.clone(),
                rev: source.rev.clone(),
                label: source.label.clone(),
                component: source.component.clone(),
                path: source.path.clone(),
                config: None,
                license: source.license.clone(),
                authors: source.authors.clone(),
                designation: source.designation.clone(),
                supplier: source.supplier.clone().unwrap_or_default(),
                part_number: source.part_number.clone().unwrap_or_default(),
                supplier_url: source.supplier_url.clone().unwrap_or_default(),
                // A source stands for every row (mitcad#949): its parts
                // record their own row's standard and articles.
                standard: String::new(),
                supplier_parts: Vec::new(),
                // Not for print services (mitcad#2214): every part made of
                // the source records it.
                non_printable: source.non_printable,
                // Not sectioned in drawings (mitcad#3135), the same way.
                not_sectioned: source.not_sectioned,
                // Each component made of the source records its own part
                // (mitcad#2909).
                part: None,
                // A source's options are its parts' (`DerivedPart`).
                options: false,
            },
            name: source.name.clone(),
            standard: source.standard.clone(),
            design: SourceDesign::new(text),
            build: source.build.clone(),
            supplier: source.supplier.clone().unwrap_or_default(),
            part_number: source.part_number.clone().unwrap_or_default(),
            supplier_url: source.supplier_url.clone().unwrap_or_default(),
            rows: row_blocks(source),
            // A library's part, not a sketch's section (mitcad#5762).
            section: None,
            // Given where the library is asked for it (mitcad#7161).
            piping: None,
        })
    }

    /// Takes the rows' standards and articles as `source`, the same
    /// component at the same version, gives them: the source may have been
    /// saved without them (mitcad#6281, mitcad#6298).
    pub fn take_rows(&mut self, source: &LibrarySource) {
        let rows = row_blocks(source);
        if !rows.is_empty() {
            self.rows = rows;
        }
    }

    /// The suppliers' articles of the row `row` (mitcad#6298); none for a
    /// combination that is no row.
    pub fn row_supplier_parts(&self, row: Option<&str>) -> Vec<SupplierPart> {
        row.and_then(|name| self.rows.get(name))
            .map(|row| row.supplier_parts.clone())
            .unwrap_or_default()
    }

    /// Its design's state as its options are read: a component cut to
    /// length (its `build.length`) with its length an option even when the
    /// design at its version has none for it (mitcad#4462,
    /// [`crate::part_options::with_cut_length_option`]); else the design's
    /// own state.
    pub fn state(&self) -> Result<Arc<DocState>, String> {
        let design = self.design.state()?;
        Ok(
            crate::part_options::with_cut_length_option(&design, self.build.as_ref())
                .map_or(design, Arc::new),
        )
    }

    /// The parameter it is cut to length by, if any: its `build` block's, or
    /// a pipe's `piping` block's (mitcad#7161).
    pub fn length_parameter(&self) -> Option<&str> {
        [&self.build, &self.piping]
            .into_iter()
            .flatten()
            .find_map(|block| block.get("length")?.get("parameter")?.as_str())
            .filter(|name| !name.is_empty())
    }

    /// The source's name for people: the component's name, else its id in
    /// the library.
    pub fn label(&self) -> String {
        if self.name.trim().is_empty() {
            self.library.component.clone()
        } else {
            self.name.clone()
        }
    }
}

/// The design's sources, in the order they were added.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LibrarySources(pub Vec<LibrarySourceDef>);

impl LibrarySources {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &LibrarySourceDef> {
        self.0.iter()
    }

    pub fn get(&self, id: SourceId) -> Option<&LibrarySourceDef> {
        self.0.iter().find(|s| s.id == id)
    }

    pub fn get_mut(&mut self, id: SourceId) -> Option<&mut LibrarySourceDef> {
        self.0.iter_mut().find(|s| s.id == id)
    }

    /// The id the next source takes.
    pub fn next_id(&self) -> SourceId {
        SourceId(self.0.iter().map(|s| s.id.0).max().unwrap_or(0) + 1)
    }

    /// The source of a library's component at a commit, if the design has
    /// it; never a sketch's section (mitcad#5762), which no library has.
    pub fn find(&self, library: &str, component: &str, rev: &str) -> Option<SourceId> {
        self.0
            .iter()
            .find(|s| {
                s.section.is_none()
                    && s.library.library == library
                    && s.library.component == component
                    && s.library.rev == rev
            })
            .map(|s| s.id)
    }

    /// Keeps `source` under its id: added when the design has none of that
    /// id, else the one it has takes the rows' standards and articles
    /// when it was saved without articles (mitcad#6281, mitcad#6298).
    pub fn keep(&mut self, source: &LibrarySourceDef) {
        match self.get_mut(source.id) {
            Some(kept) => {
                let articles = |row: &LibraryRow| !row.supplier_parts.is_empty();
                if !source.rows.is_empty() && !kept.rows.values().any(articles) {
                    kept.rows.clone_from(&source.rows);
                }
                // One placed before it was a piping component's (mitcad#7161).
                if source.piping.is_some() {
                    kept.piping.clone_from(&source.piping);
                }
            }
            None => self.0.push(source.clone()),
        }
    }

    pub(crate) fn version(&self, id: SourceId) -> Option<u128> {
        self.get(id).and_then(LibrarySourceDef::version)
    }

    /// Removes the given sources.
    pub(crate) fn remove_all(&mut self, ids: &BTreeSet<SourceId>) {
        self.0.retain(|s| !ids.contains(&s.id));
    }

    /// Gives references their text from a project's store; a text the store
    /// lacks, or one that is not the design it is named after, leaves the
    /// reference (its derived parts fail) and adds a warning.
    ///
    /// A text is inflated within limits (mitcad#928): at most
    /// [`MAX_DESIGN_TEXT`] bytes, at most [`max_inflated`] of its store
    /// file, and all the sources' texts together at most
    /// [`MAX_DESIGN_TEXTS`]; a store file that decodes to more is damaged.
    ///
    /// [`max_inflated`]: crate::features::base::max_inflated
    pub(crate) fn resolve(&mut self, store: &dyn BlobStore, warnings: &mut Vec<String>) {
        let mut left = MAX_DESIGN_TEXTS;
        for (i, source) in self.0.iter_mut().enumerate() {
            if !source.design.is_reference() {
                continue;
            }
            let sha256 = source.design.sha256;
            let path = crate::file::brep_path(&sha256);
            let problem = match store.get(&sha256) {
                Ok(Some(stored)) => {
                    let limit =
                        MAX_DESIGN_TEXT.min(crate::features::base::max_inflated(stored.len()));
                    match inflate_design(&stored, limit.min(left)) {
                        Ok(text) if Sha256::of(text.as_bytes()) == sha256 => {
                            left -= text.len() as u64;
                            source.design = SourceDesign::new(text);
                            continue;
                        }
                        Ok(_) => {
                            format!("the file {path} is damaged: its text has another SHA-256")
                        }
                        Err(Inflated::TooLarge) if left < limit => format!(
                            "its design {sha256} is not read: the library sources' designs \
                             exceed {MAX_DESIGN_TEXTS} bytes in all"
                        ),
                        Err(Inflated::TooLarge) => format!(
                            "the file {path} is damaged: it decodes to more than {limit} bytes"
                        ),
                        Err(Inflated::Damaged) => format!(
                            "the file {path} is damaged: it is not zlib-compressed UTF-8 text"
                        ),
                    }
                }
                Ok(None) => format!("its design {sha256} is missing from the project store"),
                Err(e) => format!("cannot read {path}: {e}"),
            };
            warnings.push(format!("library_sources[{i}] ({}): {problem}", source.id));
        }
    }

    /// Whether a source's design is a reference into a project's store.
    pub(crate) fn has_references(&self) -> bool {
        self.0.iter().any(|s| s.design.is_reference())
    }

    /// The sources with their texts put into `store` and kept there as
    /// references (a design in a project).
    pub(crate) fn to_references(&self, store: &dyn BlobStore) -> std::io::Result<Self> {
        let mut out = self.clone();
        for source in &mut out.0 {
            let Some(text) = source.design.text() else {
                continue;
            };
            let sha256 = source.design.sha256;
            if !store.contains(&sha256)? {
                let stored = miniz_oxide::deflate::compress_to_vec_zlib(text.as_bytes(), 6);
                store.put(&sha256, &stored)?;
            }
            source.design = SourceDesign::reference(sha256);
        }
        Ok(out)
    }
}

// The design file's `library_sources`.

#[derive(Serialize)]
pub(crate) struct SourceOut<'a> {
    id: SourceId,
    library: &'a LibraryRef,
    #[serde(skip_serializing_if = "str::is_empty")]
    name: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    standard: &'a str,
    design: DesignOut<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    build: Option<&'a Value>,
    #[serde(skip_serializing_if = "str::is_empty")]
    supplier: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    part_number: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    supplier_url: &'a str,
    /// The rows' standards and articles (mitcad#6281, mitcad#6298).
    #[serde(skip_serializing_if = "BTreeMap::<String, LibraryRow>::is_empty")]
    rows: &'a BTreeMap<String, LibraryRow>,
    /// A sketch's section (mitcad#5762).
    #[serde(skip_serializing_if = "Option::is_none")]
    section: Option<&'a super::SketchSection>,
    /// A piping component's block (mitcad#7161).
    #[serde(skip_serializing_if = "Option::is_none")]
    piping: Option<&'a Value>,
}

#[derive(Serialize)]
struct DesignOut<'a> {
    sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<&'a str>,
}

impl<'a> SourceOut<'a> {
    pub(crate) fn of(source: &'a LibrarySourceDef) -> Self {
        Self {
            id: source.id,
            library: &source.library,
            name: &source.name,
            standard: &source.standard,
            design: DesignOut {
                sha256: source.design.sha256.to_string(),
                text: source.design.text(),
            },
            build: source.build.as_ref(),
            supplier: &source.supplier,
            part_number: &source.part_number,
            supplier_url: &source.supplier_url,
            rows: &source.rows,
            section: source.section.as_ref(),
            piping: source.piping.as_ref(),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SourceIn {
    id: SourceId,
    library: LibraryRef,
    #[serde(default)]
    name: String,
    #[serde(default)]
    standard: String,
    design: DesignIn,
    #[serde(default)]
    build: Option<Value>,
    #[serde(default)]
    supplier: String,
    #[serde(default)]
    part_number: String,
    #[serde(default)]
    supplier_url: String,
    #[serde(default)]
    rows: BTreeMap<String, LibraryRow>,
    #[serde(default)]
    section: Option<super::SketchSection>,
    #[serde(default)]
    piping: Option<Value>,
}

/// A design's text, or its SHA-256 alone (a reference into a project's
/// store). A hand-written file may give the design itself as an object
/// in `text` and leave out `sha256`: the text is then that object
/// written out.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DesignIn {
    #[serde(default)]
    sha256: Option<String>,
    #[serde(default)]
    text: Option<Value>,
}

impl SourceIn {
    pub(crate) fn source(self) -> Result<LibrarySourceDef, String> {
        let given = self
            .design
            .sha256
            .as_deref()
            .map(str::parse::<Sha256>)
            .transpose()?;
        let design = match (self.design.text, given) {
            (Some(Value::String(text)), given) => {
                let design = SourceDesign::new(text);
                if let Some(given) = given
                    && given != design.sha256
                {
                    return Err(format!(
                        "the design's SHA-256 is {}, not {given}",
                        design.sha256
                    ));
                }
                design
            }
            (Some(object @ Value::Object(_)), _) => SourceDesign::new(
                serde_json::to_string_pretty(&object).expect("JSON values serialize"),
            ),
            (Some(_), _) => return Err("the design's text must be a string".to_owned()),
            (None, Some(sha256)) => SourceDesign::reference(sha256),
            (None, None) => return Err("the design needs its text or its sha256".to_owned()),
        };
        Ok(LibrarySourceDef {
            id: self.id,
            library: self.library,
            name: self.name,
            standard: self.standard,
            design,
            build: self.build,
            supplier: self.supplier,
            part_number: self.part_number,
            supplier_url: self.supplier_url,
            rows: self.rows,
            section: self.section,
            piping: self.piping,
        })
    }
}
