// SPDX-License-Identifier: MIT
//! The `.iam` import (mitcad#60, stage 4): an assembly's occurrences as
//! Mitcad's components and occurrences (`mitcad_ipt::assembly` reads them).
//!
//! - Every distinct part file is imported once with the `.ipt` import, into
//!   a document of its own: its stored bodies, one base feature of a
//!   component of the assembly (the shapes shared), or with `history` its
//!   design replayed and copied into a component
//!   ([`mitcad_model::Document::add_component_copy`]); each occurrence of
//!   the part is an occurrence of that component.
//! - A sub-assembly is a component whose occurrences are placed in it the
//!   same way (each sub-assembly file once).
//! - The placements are the file's (cm become mm); hidden occurrences are
//!   hidden, grounded ones grounded; suppressed occurrences are left out.
//! - A placement that mirrors or scales is a copy (mitcad#1903): a
//!   component of its own at the parent's origin with the part's bodies
//!   mapped by it, or a sub-assembly's occurrences copied so, with a
//!   warning.
//! - A part that comes in without bodies says why (mitcad#1913): its file
//!   holds none, or its result lists bodies the import did not find. An
//!   assembly converted from another format keeps the conversion's
//!   translation report (`mitcad_ipt::translation`); what it says of such
//!   a part (that no bodies were read from the source file) is in the
//!   report and in the warnings, one per thing said.
//! - Referenced files are taken from a file chosen for them (`files`,
//!   mitcad#2658), else found where the assembly saved them, else
//!   relative to the assembly as they were when it was saved, else by the
//!   saved path's tail under the assembly's folders, else by name in the
//!   assembly's folder tree, then in the `search_paths` folders in order;
//!   a part found so is checked to be the document the assembly refers to
//!   (its own list names the version id the occurrence stores). A file not
//!   found is an empty component, so the structure and the placements
//!   stay, marked with the saved path; the report names it.
//! - Missing files (mitcad#2658): `list_files` lists the referenced files
//!   and how each is found, importing nothing (the application asks for
//!   the missing ones first); `locate_missing_file` fills the empty
//!   component of a missing file later from a file chosen then, as one
//!   undo step.
//! - Each placement is checked against the transform the file displays
//!   the occurrence with (the graphics segment, where the file keeps it),
//!   and each placed part's bodies against the range box the file stores
//!   for the document: they must lie within it (the stored box is not
//!   tight: curved faces make it larger). The stored centre of the placed
//!   range box is compared too, for information: the file does not always
//!   keep it up to date.
//!
//! - With `history` (mitcad#507), a part whose replay fails comes in as its
//!   stored bodies (not with `no_fallback`), and so does a part without a
//!   design history; each part's outcome (`replayed` or `bodies`, why) is in
//!   the report. The referenced files are resolved before any part is
//!   imported, so that the parts are counted: with `MITCAD_IMPORT_TRACE`
//!   each part's import is traced as `part <n> of <m>: <file>` (the
//!   application's progress).
//!
//! The `import_iam` document command (also `import_ipt` with an `.iam`
//! file), `mitcad-cli import-iam`.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Value, json};

use mitcad_import::outcomes::FileOutcome;
use mitcad_import::report::LightBulbReport;
use mitcad_ipt::assembly::{Assembly, Occurrence, Reference};
use mitcad_model::assembly::from_rows;
use mitcad_model::{ComponentUid, Kernel, OccurrenceUid, Transform};
use mitcad_model_api::ApiError;

use crate::Document;
use crate::kernel::OcctKernel;

/// The options of `import_iam` (JSON).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    /// A readable report instead of JSON.
    #[serde(default)]
    text: bool,
    /// Also write the JSON report to this file.
    #[serde(default)]
    report_path: Option<String>,
    /// Each part with its design (parameters and features replayed against
    /// its history, as `import_ipt` does), not only its stored bodies.
    /// Replaying every part takes much longer and much more memory.
    #[serde(default)]
    history: bool,
    /// With `history`: the parts' features are not checked against their
    /// history.
    #[serde(default)]
    no_verify: bool,
    /// The parts' features that cannot be replayed are left out.
    #[serde(default)]
    no_fallback: bool,
    /// The parts' final bodies are compared by volume only.
    #[serde(default)]
    no_compare: bool,
    /// Seconds after which each part's remaining features take the file's
    /// bodies.
    #[serde(default)]
    time_limit: Option<f64>,
    /// With `history`: seconds without progress after which a geometry
    /// kernel call in a part's replay counts as hung (`import_ipt`'s
    /// `hang_limit`).
    #[serde(default)]
    hang_limit: Option<f64>,
    /// More folders searched by name, with their subfolders, for the
    /// referenced files that are not where the assembly saved them: after
    /// the assembly's own folder tree, in order (mitcad#2658; `search` is
    /// the older name).
    #[serde(default, alias = "search")]
    search_paths: Vec<String>,
    /// Files chosen for referenced files (mitcad#2658): the saved path as
    /// the assembly stores it (either separator, any case), or its file
    /// name alone, to the file to use. A chosen file may have another name.
    #[serde(default)]
    files: BTreeMap<String, String>,
    /// Only list the referenced files and how each is found (the Missing
    /// Files dialog asks before the import): nothing is imported.
    #[serde(default)]
    list_files: bool,
}

/// How deep sub-assemblies are followed.
const MAX_DEPTH: usize = 32;

/// The most files indexed in the search folders.
const MAX_INDEXED: usize = 500_000;

/// The most occurrences the listing names for one file.
const MAX_LISTED: usize = 50;

/// Bodies lie within a range box when they reach out of it by at most this
/// share of the box's diagonal, at least [`MIN_TOLERANCE`] mm.
const BOX_TOLERANCE: f64 = 0.01;
const MIN_TOLERANCE: f64 = 0.05;

/// A placement agrees with the displayed one within this (mm, a rotation's
/// difference taken at 1 m).
const DISPLAY_TOLERANCE: f64 = 1e-3;

/// Whether `path` is an assembly file (by the class id of its root
/// storage; files that cannot be read are not).
pub(crate) fn is_assembly(path: &str) -> bool {
    mitcad_ipt::cfb::CompoundFile::open(Path::new(path)).is_ok_and(|c| {
        mitcad_ipt::cfb::guid_text(&c.root().clsid) == mitcad_ipt::assembly::ASSEMBLY_CLSID
    })
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_owned()
}

/// The file name of a saved path (either separator).
fn saved_name(saved: &str) -> &str {
    saved.rsplit(['\\', '/']).next().unwrap_or(saved)
}

/// The translation reports the top assembly and its sub-assemblies keep
/// (mitcad#1913): of the conversion that made them from another format.
fn translation_reports(
    top: &mitcad_ipt::IptFile,
    files: &[File],
) -> Vec<mitcad_ipt::translation::Report> {
    let mut out: Vec<_> = mitcad_ipt::translation::read(top).into_iter().collect();
    out.extend(
        files
            .iter()
            .filter(|f| f.assembly)
            .filter_map(|f| f.path.as_deref())
            .filter_map(|p| mitcad_ipt::IptFile::open(p).ok())
            .filter_map(|f| mitcad_ipt::translation::read(&f)),
    );
    out
}

/// A path without `.` and `..` (taken away lexically, without following
/// links, so that a Windows path keeps its form).
fn normalized(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// A saved path's parts (either separator), without empty ones.
fn parts(path: &str) -> Vec<&str> {
    path.split(['\\', '/']).filter(|p| !p.is_empty()).collect()
}

/// How a referenced file was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Found {
    AsSaved,
    Relative,
    Tail,
    /// By name in the assembly's folder tree.
    Name,
    /// A file chosen for it (`files`, mitcad#2658).
    Chosen,
    /// By name in a folder of `search_paths` (mitcad#2658).
    Searched,
    Missing,
}

impl Found {
    fn text(self) -> &'static str {
        match self {
            Found::AsSaved => "as saved",
            Found::Relative => "relative to the assembly",
            Found::Tail => "by the saved path's tail",
            Found::Name => "by name",
            Found::Chosen => "as chosen",
            Found::Searched => "in a searched folder",
            Found::Missing => "missing",
        }
    }

    /// The report's `found_by` (mitcad#2658): where the saved path led
    /// (`saved`, `relative`, `tail`), the assembly's folder tree, a chosen
    /// file, a searched folder, or missing.
    fn key(self) -> &'static str {
        match self {
            Found::AsSaved => "saved",
            Found::Relative => "relative",
            Found::Tail => "tail",
            Found::Name => "folder_tree",
            Found::Chosen => "chosen",
            Found::Searched => "searched",
            Found::Missing => "missing",
        }
    }
}

/// Where [`Import::resolve`] found a referenced file.
struct Resolved {
    path: Option<PathBuf>,
    found: Found,
    /// The search folder it was found in (`Found::Searched`).
    folder: Option<PathBuf>,
}

/// Whether `key` (of `files`) names the saved path `saved`: the whole
/// path in any case with either separator, or its file name alone.
fn names_saved(key: &str, saved: &str) -> bool {
    let plain = |s: &str| s.replace('\\', "/").to_lowercase();
    let key = plain(key.trim());
    !key.is_empty()
        && (key == plain(saved) || (!key.contains('/') && key == plain(saved_name(saved))))
}

/// A referenced file of the import, once per resolved path (or per saved
/// path when missing).
struct File {
    saved: String,
    path: Option<PathBuf>,
    found: Found,
    /// The search folder it was found in (mitcad#2658).
    folder: Option<PathBuf>,
    /// The occurrences that use it, by their path names (the listing's,
    /// mitcad#2658; at most [`MAX_LISTED`]).
    used_by: Vec<String>,
    assembly: bool,
    /// The component made for it (None: not made, e.g. failed).
    component: Option<ComponentUid>,
    /// Imported, missing, failed (why), or a cycle.
    status: String,
    /// The occurrence's document id is in the found part's own list.
    identity: Option<bool>,
    occurrences: usize,
    /// The part's import report summary.
    part: Option<Value>,
    /// The bodies' bounding box in the component (mm).
    bounds: Option<Option<([f64; 3], [f64; 3])>>,
    /// A part's bodies (in the part), kept for the copies that mirror or
    /// scale it (mitcad#1903).
    shapes: Option<Vec<PartBody>>,
    /// The part imported for a copy before its component was made: taken
    /// by the component, so that the part is imported once.
    pending: Option<(Document, Value)>,
}

/// A body of a part file, for copies.
#[derive(Clone)]
struct PartBody {
    name: String,
    shape: PartShape,
    visible: bool,
}

type PartShape = <OcctKernel as Kernel>::Shape;

/// One import run.
struct Import<'a> {
    doc: &'a mut Document,
    options: &'a Options,
    /// The folders searched by name, in order: the assembly's folder tree
    /// first, then `search_paths`.
    roots: Vec<PathBuf>,
    /// Files in each search folder by lower-case name (built once, when a
    /// file is looked for by name).
    index: Option<Vec<HashMap<String, Vec<PathBuf>>>>,
    /// The chosen files (`files`) that do not exist, warned of once.
    unusable: std::collections::HashSet<String>,
    files: Vec<File>,
    /// Files by resolved path (canonical) or saved path when missing.
    by_key: HashMap<String, usize>,
    /// Assemblies being placed (cycles).
    stack: Vec<PathBuf>,
    warnings: Vec<String>,
    /// Occurrences: placed, suppressed, hidden, of missing files, without
    /// a file or placement, non-rigid.
    counts: BTreeMap<&'static str, usize>,
    /// Range box checks: compared, agreeing, largest differences (mm).
    boxes: Checks,
    centers: Checks,
    /// Placements against the displayed ones.
    display: Checks,
    /// Range boxes of parts saved after the assembly (information).
    stale: Checks,
    /// The occurrences (nested ones by path), for the report.
    list: Vec<Value>,
    /// The part files found (counted before any is imported) and how many
    /// have been imported so far, for the progress (mitcad#507).
    parts_found: usize,
    parts_started: usize,
    started: std::time::Instant,
    /// The replayed parts' sketches and construction features copied into
    /// the assembly's components, and of them those shown or hidden
    /// otherwise than in the part's own import (mitcad#2709).
    bulbs_copied: usize,
    bulbs_copies_differ: usize,
}

#[derive(Default)]
struct Checks {
    compared: usize,
    agree: usize,
    worst: f64,
    failures: Vec<String>,
}

impl Checks {
    fn add(&mut self, difference: f64, tolerance: f64, what: impl FnOnce() -> String) {
        self.compared += 1;
        self.worst = self.worst.max(difference);
        if difference <= tolerance {
            self.agree += 1;
        } else if self.failures.len() < 20 {
            self.failures.push(what());
        }
    }

    fn value(&self) -> Value {
        json!({"compared": self.compared, "agree": self.agree, "worst": self.worst,
               "failures": self.failures})
    }
}

impl<'a> Import<'a> {
    /// An import run into `doc` of the assembly at `top`: its folder tree
    /// searched by name first, then `search_paths` (mitcad#2658).
    fn new(
        doc: &'a mut Document,
        options: &'a Options,
        top: &Path,
        warnings: Vec<String>,
        started: std::time::Instant,
    ) -> Self {
        let here = top.parent().map(Path::to_path_buf).unwrap_or_default();
        let mut roots = vec![here];
        roots.extend(
            options
                .search_paths
                .iter()
                .filter(|p| !p.trim().is_empty())
                .map(PathBuf::from),
        );
        Import {
            doc,
            options,
            roots,
            index: None,
            unusable: std::collections::HashSet::new(),
            files: Vec::new(),
            by_key: HashMap::new(),
            stack: Vec::new(),
            warnings,
            counts: BTreeMap::new(),
            boxes: Checks::default(),
            centers: Checks::default(),
            display: Checks::default(),
            stale: Checks::default(),
            list: Vec::new(),
            parts_found: 0,
            parts_started: 0,
            started,
            bulbs_copied: 0,
            bulbs_copies_differ: 0,
        }
    }

    fn count(&mut self, what: &'static str) {
        *self.counts.entry(what).or_default() += 1;
    }

    /// Places the occurrences of the assembly at `path` in `parent`
    /// (`prefix`: the occurrence path's names, for the report).
    fn place(
        &mut self,
        path: &Path,
        parent: ComponentUid,
        prefix: &str,
        depth: usize,
        outer: Option<Transform>,
    ) {
        if let Err(error) = self.try_place(path, parent, prefix, depth, outer) {
            self.warnings.push(format!("{}: {error}", path.display()));
        }
    }

    /// Reads and places an assembly, for callers that keep read failures
    /// as warnings. Locate Missing File checks its chosen assembly before
    /// placement, so a failed read leaves the placeholder intact.
    fn try_place(
        &mut self,
        path: &Path,
        parent: ComponentUid,
        prefix: &str,
        depth: usize,
        outer: Option<Transform>,
    ) -> Result<(), String> {
        if depth > MAX_DEPTH {
            return Err("sub-assemblies nested too deeply".to_owned());
        }
        let file = mitcad_ipt::IptFile::open(path).map_err(|e| e.to_string())?;
        if !file.is_assembly() {
            self.warnings.push(format!(
                "{}: the root storage is not an assembly's",
                path.display()
            ));
        }
        let assembly = mitcad_ipt::assembly::read(&file).map_err(|e| e.to_string())?;
        self.place_decoded(path, &assembly, parent, prefix, depth, outer);
        Ok(())
    }

    fn place_decoded(
        &mut self,
        path: &Path,
        assembly: &Assembly,
        parent: ComponentUid,
        prefix: &str,
        depth: usize,
        outer: Option<Transform>,
    ) {
        let name = file_name(path);
        self.warnings
            .extend(assembly.warnings.iter().map(|w| format!("{name}: {w}")));
        self.stack.push(path.to_path_buf());
        for occurrence in &assembly.occurrences {
            self.occurrence(path, assembly, occurrence, parent, prefix, depth, outer);
        }
        self.stack.pop();
    }

    /// Resolves the files the assembly at `path` refers to as `place`
    /// will (the same occurrences, each sub-assembly once), before any part
    /// is imported, so that the parts can be counted for the progress
    /// (mitcad#507), and lists for each file the occurrences that use it
    /// (`prefix`: the occurrence path's names; mitcad#2658). Says nothing:
    /// `place` warns of what it cannot read.
    fn survey(&mut self, path: &Path, depth: usize, visited: &mut Vec<PathBuf>, prefix: &str) {
        if depth > MAX_DEPTH || visited.iter().any(|p| p == path) {
            return;
        }
        visited.push(path.to_path_buf());
        let Ok(file) = mitcad_ipt::IptFile::open(path) else {
            return;
        };
        let Ok(assembly) = mitcad_ipt::assembly::read(&file) else {
            return;
        };
        for o in &assembly.occurrences {
            if o.suppressed() || o.transform.is_none() {
                continue;
            }
            let Some(reference) = o.reference.and_then(|id| assembly.reference(id)) else {
                continue;
            };
            let name = format!("{prefix}{}", o.name(Some(reference)));
            let index = self.file(path, &assembly, reference, o);
            if self.files[index].used_by.len() < MAX_LISTED {
                self.files[index].used_by.push(name.clone());
            }
            if self.files[index].assembly
                && let Some(sub) = self.files[index].path.clone()
            {
                self.survey(&sub, depth + 1, visited, &format!("{name}/"));
            }
        }
    }

    /// Traces a part's import (`MITCAD_IMPORT_TRACE`): `part <n> of <m>:
    /// <file>` when it starts, `part <n> of <m>: <file>: <outcome> in <s> s`
    /// when it is done (`outcome` None).
    fn trace_part(&self, path: &Path, outcome: Option<(&str, f64)>) {
        if std::env::var_os("MITCAD_IMPORT_TRACE").is_none() {
            return;
        }
        let at = self.started.elapsed().as_secs_f64();
        let (n, m, name) = (self.parts_started, self.parts_found, file_name(path));
        match outcome {
            None => eprintln!("import: [{at:.2}] part {n} of {m}: {name}"),
            Some((outcome, seconds)) => {
                eprintln!("import: [{at:.2}] part {n} of {m}: {name}: {outcome} in {seconds:.2} s")
            }
        }
    }

    /// Places one occurrence in `parent`. `outer`: the placement of the
    /// assembly being placed when it mirrors or scales (its occurrences are
    /// copies then, mitcad#1903).
    #[allow(clippy::too_many_arguments)]
    fn occurrence(
        &mut self,
        assembly_path: &Path,
        assembly: &Assembly,
        o: &Occurrence,
        parent: ComponentUid,
        prefix: &str,
        depth: usize,
        outer: Option<Transform>,
    ) {
        let reference = o.reference.and_then(|id| assembly.reference(id));
        let name = format!("{prefix}{}", o.name(reference));
        if o.suppressed() {
            self.count("suppressed");
            self.list.push(json!({"name": name, "suppressed": true}));
            return;
        }
        let Some(reference) = reference else {
            self.count("without_file");
            self.warnings
                .push(format!("{name}: the occurrence names no referenced file"));
            return;
        };
        let Some(matrix) = o.transform else {
            self.count("without_placement");
            self.warnings.push(format!("{name}: no placement"));
            return;
        };
        let rows: Vec<Vec<f64>> = (0..3)
            .map(|r| {
                vec![
                    matrix[r][0],
                    matrix[r][1],
                    matrix[r][2],
                    matrix[r][3] * 10.0,
                ]
            })
            .collect();
        // A placement that mirrors or scales comes in as a copy of the
        // bodies where the file has them, as other imports copy the blocks
        // they insert so (mitcad#1903).
        let local = match from_rows(&rows) {
            Ok(t) => t,
            Err(e) => match affine(&rows) {
                Some(t) => t,
                None => {
                    self.count("not_rigid");
                    self.warnings
                        .push(format!("{name}: {e}; placed at the origin"));
                    Transform::IDENTITY
                }
            },
        };
        let transform = outer.map_or(local, |m| m.after(&local));
        let copied = !mitcad_model::assembly::is_rigid(&transform);
        if copied && !mitcad_model::assembly::is_rigid(&local) {
            self.warnings.push(format!(
                "{name}: the placement mirrors or scales it; a copy is placed where the file has it"
            ));
        }
        let index = self.file(assembly_path, assembly, reference, o);
        let made = if copied {
            self.copy(index, parent, &transform, &name, depth)
        } else {
            match self.files[index].component {
                Some(component) => self
                    .doc
                    .0
                    .add_occurrence(component, parent, transform)
                    .map(|o| (component, o))
                    .map_err(|e| e.to_string()),
                None => self.make(index, parent, transform, &name, depth),
            }
        };
        let (_, occurrence) = match made {
            Ok(made) => made,
            Err(e) => {
                self.count("not_placed");
                self.warnings.push(format!("{name}: {e}"));
                return;
            }
        };
        self.files[index].occurrences += 1;
        self.count("placed");
        if copied {
            self.count("copied");
        }
        if self.files[index].found == Found::Missing {
            self.count("of_missing_files");
        }
        if o.grounded() {
            let _ = self.doc.0.set_occurrence_grounded(occurrence, true);
        }
        if o.hidden() {
            self.count("hidden");
            let _ = self.doc.0.set_occurrence_visible(occurrence, false);
        }
        // The checks compare the placement in the file's assembly: the
        // occurrence's, or the file's own where it is copied or placed in
        // a copy.
        let placed = if copied || outer.is_some() {
            Some(local)
        } else {
            self.doc.0.placement(occurrence)
        };
        let checks = self.check(index, placed, o, &name);
        self.list.push(json!({
            "name": name,
            "file": index,
            "occurrence": occurrence.to_string(),
            "grounded": o.grounded(),
            "hidden": o.hidden(),
            "copied": copied,
            "checks": checks,
        }));
    }

    /// Makes the component of file `index` with its first occurrence.
    fn make(
        &mut self,
        index: usize,
        parent: ComponentUid,
        transform: Transform,
        name: &str,
        depth: usize,
    ) -> Result<(ComponentUid, mitcad_model::OccurrenceUid), String> {
        let stem = self.stem(index);
        let (path, assembly) = (self.files[index].path.clone(), self.files[index].assembly);
        let made = match (&path, assembly) {
            (Some(path), true) => {
                if self.stack.iter().any(|p| p == path) {
                    self.files[index].status = "a cycle: the assembly contains itself".to_owned();
                    return Err(format!("{name}: the assembly contains itself"));
                }
                let made = self
                    .doc
                    .0
                    .add_component(Some(&stem), parent, transform)
                    .map_err(|e| e.to_string())?;
                self.files[index].component = Some(made.0);
                self.files[index].status = "imported".to_owned();
                self.place(path, made.0, &format!("{name}/"), depth + 1, None);
                made
            }
            (Some(path), false) => match self.import_once(index, path) {
                Ok((part, summary)) => {
                    // A replayed design is copied; stored bodies (a part
                    // without a history, a replay that failed) are shared.
                    let made = if summary["outcome"] == "replayed" {
                        match self.doc.0.add_component_copy_mapped(
                            &part.0,
                            Some(&stem),
                            parent,
                            transform,
                        ) {
                            Ok((component, occurrence, copies)) => {
                                // Its sketches and construction features
                                // shown or hidden as in the part's own
                                // import (mitcad#2709).
                                for (original, copy) in &copies.features {
                                    let Some(shown) = part.0.feature_shown(*original) else {
                                        continue;
                                    };
                                    self.bulbs_copied += 1;
                                    if self.doc.0.feature_shown(*copy) != Some(shown) {
                                        self.bulbs_copies_differ += 1;
                                    }
                                }
                                Ok((component, occurrence))
                            }
                            Err(e) => Err(e.to_string()),
                        }
                    } else {
                        self.bodies_into(&part, &stem, &summary, parent, transform)
                    };
                    let made = match made {
                        Ok(made) => made,
                        Err(error) => {
                            self.files[index].pending = Some((part, summary));
                            return Err(error);
                        }
                    };
                    self.files[index]
                        .shapes
                        .get_or_insert_with(|| part_bodies(&part));
                    self.files[index].part = Some(summary);
                    self.files[index].status = "imported".to_owned();
                    self.files[index].component = Some(made.0);
                    made
                }
                Err(e) => {
                    self.files[index].status = format!("failed: {e}");
                    let made = self
                        .doc
                        .0
                        .add_component(Some(&stem), parent, transform)
                        .map_err(|e| e.to_string())?;
                    self.files[index].component = Some(made.0);
                    made
                }
            },
            (None, _) => {
                self.files[index].status = "missing".to_owned();
                let made = self
                    .doc
                    .0
                    .add_component(Some(&stem), parent, transform)
                    .map_err(|e| e.to_string())?;
                // Marked, so that Locate Missing File can fill it later
                // (mitcad#2658).
                self.doc
                    .0
                    .set_component_missing_file(made.0, Some(&self.files[index].saved))
                    .map_err(|e| e.to_string())?;
                self.files[index].component = Some(made.0);
                made
            }
        };
        Ok(made)
    }

    /// The file's stem, for its components' names.
    fn stem(&self, index: usize) -> String {
        let f = &self.files[index];
        let saved = f.saved.rsplit(['\\', '/']).next().unwrap_or(&f.saved);
        saved.rsplit_once('.').map_or(saved, |(s, _)| s).to_owned()
    }

    /// Imports part file `index` once: the part imported first for a copy
    /// is taken from there; a part that failed is not tried again.
    fn import_once(&mut self, index: usize, path: &Path) -> Result<(Document, Value), String> {
        if let Some(imported) = self.files[index].pending.take() {
            return Ok(imported);
        }
        if let Some(e) = self.files[index].status.strip_prefix("failed: ") {
            return Err(e.to_owned());
        }
        self.part(path)
    }

    /// The bodies of part file `index` (in the part), imported once.
    fn part_shapes(&mut self, index: usize, path: &Path) -> Result<Vec<PartBody>, String> {
        if let Some(shapes) = &self.files[index].shapes {
            return Ok(shapes.clone());
        }
        let (part, summary) = self.import_once(index, path)?;
        let shapes = part_bodies(&part);
        self.files[index].shapes = Some(shapes.clone());
        self.files[index].pending = Some((part, summary));
        Ok(shapes)
    }

    /// Once a copy is placed, report the bodies that were placed. The
    /// original summary stays in `pending` for a later rigid occurrence.
    fn record_bodies_copy(&mut self, index: usize, bodies: usize) {
        let file = &mut self.files[index];
        if file.part.is_some() {
            return;
        }
        let Some((_, summary)) = &file.pending else {
            return;
        };
        let mut summary = summary.clone();
        if summary["outcome"] == "replayed" {
            summary["outcome"] = json!("bodies");
            summary["copied_after_replay"] = json!(true);
            summary["reason"] = json!("the placements mirror or scale the part");
            summary["items"] = json!(0);
            summary["verified"] = json!(0);
            summary["parameters"] = Value::Null;
            summary["counts"] = Value::Null;
            summary["features"] = Value::Null;
        }
        summary["bodies"] = json!(bodies);
        if let Some(fields) = summary.as_object_mut() {
            fields.remove("light_bulbs");
        }
        file.part = Some(summary);
        file.status = "imported".to_owned();
    }

    /// An occurrence placed by a transform that mirrors or scales
    /// (mitcad#1903): a component of its own at the parent's origin, with a
    /// part's bodies mapped by the transform, or a sub-assembly's
    /// occurrences placed in it the same way. A file that is missing or
    /// failed is an empty component, as [`Import::make`] makes it.
    fn copy(
        &mut self,
        index: usize,
        parent: ComponentUid,
        transform: &Transform,
        name: &str,
        depth: usize,
    ) -> Result<(ComponentUid, OccurrenceUid), String> {
        let stem = self.stem(index);
        let (path, assembly) = (self.files[index].path.clone(), self.files[index].assembly);
        let empty = |import: &mut Self| {
            import
                .doc
                .0
                .add_component(Some(&stem), parent, Transform::IDENTITY)
                .map_err(|e| e.to_string())
        };
        match (&path, assembly) {
            (Some(path), true) => {
                if self.stack.iter().any(|p| p == path) {
                    self.files[index].status = "a cycle: the assembly contains itself".to_owned();
                    return Err(format!("{name}: the assembly contains itself"));
                }
                let made = empty(self)?;
                if self.files[index].status.is_empty() {
                    self.files[index].status = "imported".to_owned();
                }
                self.place(
                    path,
                    made.0,
                    &format!("{name}/"),
                    depth + 1,
                    Some(*transform),
                );
                Ok(made)
            }
            (Some(path), false) => {
                let shapes = match self.part_shapes(index, path) {
                    Ok(shapes) => shapes,
                    Err(e) => {
                        self.files[index].status = format!("failed: {e}");
                        return empty(self);
                    }
                };
                let body_count = shapes.len();
                let mut bodies = Vec::new();
                let mut visible = Vec::new();
                for body in shapes {
                    let shape = OcctKernel
                        .transform_shape(&body.shape, transform, None)
                        .map_err(|e| format!("{name}: {e}"))?;
                    bodies.push(mitcad_model::ImportBody {
                        name: Some(body.name),
                        color: None,
                        shape,
                        face_colors: Vec::new(),
                    });
                    visible.push(body.visible);
                }
                let made = empty(self)?;
                if bodies.is_empty() {
                    self.record_bodies_copy(index, body_count);
                    return Ok(made);
                }
                let added = self
                    .doc
                    .0
                    .add_base_features(
                        &format!("Import {stem}"),
                        vec![mitcad_model::BaseInput {
                            source: Some(stem.clone()),
                            component: Some(made.0),
                            ..mitcad_model::BaseInput::new(bodies)
                        }],
                    )
                    .map_err(|e| e.to_string())?;
                self.record_bodies_copy(index, body_count);
                let material = self.files[index]
                    .part
                    .as_ref()
                    .and_then(|p| p["material"].as_str())
                    .and_then(crate::ipt_import::mitcad_material);
                for (body, visible) in added.iter().flat_map(|f| &f.bodies).zip(visible) {
                    if let Some(id) = material {
                        let _ = self.doc.0.set_body_material(body.uid, Some(id));
                    }
                    if !visible {
                        let _ = self.doc.0.set_body_visible(body.uid, false);
                    }
                }
                Ok(made)
            }
            (None, _) => {
                self.files[index].status = "missing".to_owned();
                empty(self)
            }
        }
    }

    /// A part's stored bodies (imported into `part`) as one base feature of
    /// a new component: the bodies' shapes are shared, not copied through
    /// the part's definition, so that a part of thousands of bodies costs
    /// its bodies once.
    fn bodies_into(
        &mut self,
        part: &Document,
        stem: &str,
        summary: &Value,
        parent: ComponentUid,
        transform: Transform,
    ) -> Result<(ComponentUid, OccurrenceUid), String> {
        let made = self
            .doc
            .0
            .add_component(Some(stem), parent, transform)
            .map_err(|e| e.to_string())?;
        self.fill_bodies(part, stem, summary, made.0)?;
        Ok(made)
    }

    /// A part's stored bodies (imported into `part`) and its properties
    /// into `component`, an empty component of the document: one base
    /// feature, the shapes shared ([`Import::bodies_into`], and Locate
    /// Missing File, mitcad#2658).
    fn fill_bodies(
        &mut self,
        part: &Document,
        stem: &str,
        summary: &Value,
        component: ComponentUid,
    ) -> Result<(), String> {
        let bodies: Vec<mitcad_model::ImportBody<_>> = part
            .0
            .bodies()
            .into_iter()
            .map(|b| mitcad_model::ImportBody {
                name: Some(b.name.clone()),
                color: None,
                shape: b.shape.clone(),
                face_colors: Vec::new(),
            })
            .collect();
        let visible: Vec<bool> = part
            .0
            .bodies()
            .iter()
            .map(|b| part.0.body_attributes(b.uid).visible)
            .collect();
        // The part's properties (its root's) on its component (mitcad#496).
        let root = mitcad_model::properties::PropertyOwner::Component(ComponentUid::ROOT);
        let properties: Vec<_> = part
            .0
            .property_store()
            .sets(root)
            .iter()
            .flat_map(|set| {
                set.properties.iter().map(move |p| {
                    (
                        mitcad_model::properties::PropertyOwner::Component(component),
                        set.name.clone(),
                        p.clone(),
                    )
                })
            })
            .collect();
        self.doc
            .0
            .import_properties(&format!("Import {stem}"), properties);
        if bodies.is_empty() {
            return Ok(());
        }
        let added = self
            .doc
            .0
            .add_base_features(
                &format!("Import {stem}"),
                vec![mitcad_model::BaseInput {
                    source: Some(stem.to_owned()),
                    component: Some(component),
                    ..mitcad_model::BaseInput::new(bodies)
                }],
            )
            .map_err(|e| e.to_string())?;
        if let Some(id) = summary["material"]
            .as_str()
            .and_then(crate::ipt_import::mitcad_material)
        {
            for body in added.iter().flat_map(|f| &f.bodies) {
                let _ = self.doc.0.set_body_material(body.uid, Some(id));
            }
        }
        // The bodies the part keeps hidden stay hidden.
        for (body, visible) in added.iter().flat_map(|f| &f.bodies).zip(visible) {
            if !visible {
                let _ = self.doc.0.set_body_visible(body.uid, false);
            }
        }
        Ok(())
    }

    /// Imports a part into a document of its own: the document and the
    /// report's summary. With `history` the part's design is replayed; a
    /// part whose replay fails comes in as its stored bodies (unless
    /// `no_fallback`), and the summary says why (mitcad#507).
    fn part(&mut self, path: &Path) -> Result<(Document, Value), String> {
        self.parts_started += 1;
        self.trace_part(path, None);
        let clock = std::time::Instant::now();
        let o = self.options;
        let (part, report, reason) = if !o.history {
            let (part, report) = self.import_part(path, true)?;
            (part, report, Some("the stored bodies chosen".to_owned()))
        } else {
            match self.import_part(path, false) {
                Ok((part, report)) => {
                    let reason = if report["history"] != true {
                        Some("the part has no design history".to_owned())
                    } else if report["replayed"] == false {
                        // A hang outside the items: the stored bodies came
                        // in without the timeline.
                        Some(format!("the replay hung: {}", hangs(&report).join("; ")))
                    } else {
                        None
                    };
                    (part, report, reason)
                }
                Err(e) if !o.no_fallback => {
                    let (part, report) = self
                        .import_part(path, true)
                        .map_err(|b| format!("{e}; its stored bodies: {b}"))?;
                    (part, report, Some(format!("the replay failed: {e}")))
                }
                Err(e) => return Err(e),
            }
        };
        let imported = report["imported"].as_array().map_or(&[][..], Vec::as_slice);
        let items = report["design"]["items"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        let outcome = if reason.is_none() {
            "replayed"
        } else {
            "bodies"
        };
        let seconds = clock.elapsed().as_secs_f64();
        let mut summary = json!({
            "bodies": imported.len(),
            "solids": imported.iter().filter(|b| b["solid"] == true).count(),
            "valid": imported.iter().filter(|b| b["valid"] == true).count(),
            "not_built": report["skipped"].as_array().map_or(0, Vec::len),
            "history": report["history"] == true,
            "outcome": outcome,
            "reason": reason,
            "items": items.len(),
            "verified": items.iter().filter(|i| i["verified"] == true).count(),
            "parameters": report["design"]["parameters"]["imported"],
            "counts": report["counts"],
            "features": report["features"],
            "hangs": hangs(&report),
            "warnings": report["warnings"].as_array().map_or(0, Vec::len),
            "units": report["units"],
            "material": report["material"],
            // Why it has no bodies, if so: "none" in the file, or listed
            // bodies "not found" (mitcad#1913).
            "geometry": report["geometry"],
            "seconds": seconds,
            // Matching, replaced by its stored bodies where it differed,
            // differing or not replayed (mitcad#3318): a replayed part the
            // stored bodies replace is not counted as replayed.
            "replay_result": report["design"]["replay_result"],
            "replay_message": report["design"]["replay_message"],
        });
        if outcome == "replayed"
            && let Some(light_bulbs) = report["design"].get("light_bulbs")
        {
            summary["light_bulbs"] = light_bulbs.clone();
        }
        self.trace_part(path, Some((outcome, seconds)));
        Ok((part, summary))
    }

    /// The `.ipt` import of a part into a new document: the document and
    /// the import's report. A test can make a part's replay fail
    /// (`MITCAD_TEST_IAM_REPLAY_FAIL`, its file name).
    fn import_part(&self, path: &Path, bodies_only: bool) -> Result<(Document, Value), String> {
        let o = self.options;
        if !bodies_only
            && std::env::var("MITCAD_TEST_IAM_REPLAY_FAIL")
                .is_ok_and(|name| name.eq_ignore_ascii_case(&file_name(path)))
        {
            return Err("MITCAD_TEST_IAM_REPLAY_FAIL names it".to_owned());
        }
        let options = json!({
            "bodies_only": bodies_only, "no_verify": o.no_verify,
            "no_fallback": o.no_fallback, "no_compare": o.no_compare,
            "time_limit": o.time_limit, "hang_limit": o.hang_limit,
        });
        let mut part = Document(mitcad_model::Document::new(OcctKernel));
        let text = part
            .import_ipt(&path.to_string_lossy(), &options.to_string())
            .map_err(|e| e.0)?;
        let report: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok((part, report))
    }

    /// The file an occurrence refers to (found once per path).
    fn file(
        &mut self,
        assembly_path: &Path,
        assembly: &Assembly,
        reference: &Reference,
        o: &Occurrence,
    ) -> usize {
        let Resolved {
            path,
            found,
            folder,
        } = self.resolve(assembly_path, assembly, reference, o);
        let path = path.map(|p| normalized(&p));
        let key = match &path {
            Some(p) => p
                .canonicalize()
                .unwrap_or_else(|_| p.clone())
                .to_string_lossy()
                .into_owned(),
            None => format!("missing:{}", reference.path.to_lowercase()),
        };
        if let Some(&i) = self.by_key.get(&key) {
            return i;
        }
        let identity = match (&path, o.document) {
            (Some(p), Some(id)) if !reference.is_assembly() => mitcad_ipt::IptFile::open(p)
                .ok()
                .map(|f| f.lists_document(&id)),
            _ => None,
        };
        // A chosen file of another name is said (mitcad#2658).
        if found == Found::Chosen
            && let Some(p) = &path
            && !file_name(p).eq_ignore_ascii_case(saved_name(&reference.path))
        {
            self.warnings.push(format!(
                "{}: the file chosen for it has another name: {}",
                saved_name(&reference.path),
                file_name(p)
            ));
        }
        self.files.push(File {
            saved: reference.path.clone(),
            path,
            found,
            folder,
            used_by: Vec::new(),
            assembly: reference.is_assembly(),
            component: None,
            status: String::new(),
            identity,
            occurrences: 0,
            part: None,
            bounds: None,
            shapes: None,
            pending: None,
        });
        self.by_key.insert(key, self.files.len() - 1);
        self.files.len() - 1
    }

    /// The file chosen for a referenced file (`files`, mitcad#2658), when
    /// it exists; one that does not is warned of once and not used.
    fn chosen(&mut self, reference: &Reference) -> Option<PathBuf> {
        let (key, chosen) = self
            .options
            .files
            .iter()
            .find(|(key, _)| names_saved(key, &reference.path))?;
        let path = PathBuf::from(chosen);
        if path.is_file() {
            return Some(path);
        }
        if self.unusable.insert(key.clone()) {
            self.warnings.push(format!(
                "{}: the file chosen for it is not there: {chosen}",
                saved_name(&reference.path)
            ));
        }
        None
    }

    /// Finds a referenced file (see the module docs): a file chosen for it
    /// first (mitcad#2658), then where the saved path leads, then by name in
    /// the assembly's folder tree and the search folders.
    fn resolve(
        &mut self,
        assembly_path: &Path,
        assembly: &Assembly,
        reference: &Reference,
        o: &Occurrence,
    ) -> Resolved {
        let at = |path: PathBuf, found: Found| Resolved {
            path: Some(path),
            found,
            folder: None,
        };
        if let Some(chosen) = self.chosen(reference) {
            return at(chosen, Found::Chosen);
        }
        let saved = parts(&reference.path);
        let here = assembly_path.parent().unwrap_or(Path::new("."));
        let exists = |p: &Path| p.is_file();
        if exists(Path::new(&reference.path)) {
            return at(PathBuf::from(&reference.path), Found::AsSaved);
        }
        // Relative to the assembly as saved.
        if let Some(own) = &assembly.saved_path {
            let own = parts(own);
            let dir = &own[..own.len().saturating_sub(1)];
            let common = dir
                .iter()
                .zip(&saved)
                .take_while(|(a, b)| a.eq_ignore_ascii_case(b))
                .count();
            if common > 0 {
                let mut p = here.to_path_buf();
                for _ in common..dir.len() {
                    p.push("..");
                }
                for s in &saved[common..] {
                    p.push(s);
                }
                if exists(&p) {
                    return at(p, Found::Relative);
                }
            }
        }
        // The saved path's tail under the assembly's folders.
        for start in 1..saved.len() {
            let tail = &saved[start..];
            for base in here.ancestors().take(8) {
                let p = tail.iter().fold(base.to_path_buf(), |p, s| p.join(s));
                if exists(&p) {
                    return at(p, Found::Tail);
                }
            }
        }
        // By name in the assembly's folder tree, then in the search folders
        // in order (mitcad#2658): the file that is the referenced document,
        // in whichever folder, else the first folder's, the one whose path
        // ends most like the saved one.
        let name = reference.file_name().to_lowercase();
        let candidates: Vec<(usize, Vec<PathBuf>)> = self
            .index()
            .iter()
            .enumerate()
            .filter_map(|(root, index)| index.get(&name).map(|c| (root, c.clone())))
            .collect();
        let count: usize = candidates.iter().map(|(_, c)| c.len()).sum();
        let identical = if count > 1 {
            o.document.and_then(|id| {
                candidates.iter().find_map(|(root, list)| {
                    list.iter()
                        .find(|p| mitcad_ipt::IptFile::open(p).is_ok_and(|f| f.lists_document(&id)))
                        .map(|p| (*root, p.clone()))
                })
            })
        } else {
            None
        };
        let best = identical.or_else(|| {
            candidates.first().and_then(|(root, list)| {
                list.iter()
                    .max_by_key(|p| {
                        let theirs: Vec<String> = p
                            .iter()
                            .rev()
                            .map(|c| c.to_string_lossy().to_lowercase())
                            .collect();
                        saved
                            .iter()
                            .rev()
                            .zip(&theirs)
                            .take_while(|(a, b)| a.to_lowercase() == **b)
                            .count()
                    })
                    .map(|p| (*root, p.clone()))
            })
        });
        match best {
            Some((0, p)) => at(p, Found::Name),
            Some((root, p)) => Resolved {
                path: Some(p),
                found: Found::Searched,
                folder: self.roots.get(root).cloned(),
            },
            None => Resolved {
                path: None,
                found: Found::Missing,
                folder: None,
            },
        }
    }

    /// The files of each search folder ([`Import::roots`]) by lower-case
    /// name (built once). A folder that an earlier one's tree holds is that
    /// one's.
    fn index(&mut self) -> &[HashMap<String, Vec<PathBuf>>] {
        if self.index.is_none() {
            let mut indexes = Vec::new();
            let mut seen = 0usize;
            let mut visited = std::collections::HashSet::new();
            for root in &self.roots {
                let mut index: HashMap<String, Vec<PathBuf>> = HashMap::new();
                let mut todo: Vec<PathBuf> = vec![root.clone()];
                while let Some(dir) = todo.pop() {
                    let Ok(canonical) = dir.canonicalize() else {
                        continue;
                    };
                    if !visited.insert(canonical) {
                        continue;
                    }
                    let Ok(entries) = std::fs::read_dir(&dir) else {
                        continue;
                    };
                    for entry in entries.flatten() {
                        seen += 1;
                        if seen > MAX_INDEXED {
                            break;
                        }
                        let path = entry.path();
                        let name = file_name(&path);
                        if name.starts_with('.') {
                            continue;
                        }
                        match entry.file_type() {
                            Ok(t) if t.is_dir() => todo.push(path),
                            Ok(_) => {
                                let lower = name.to_lowercase();
                                if lower.ends_with(".ipt") || lower.ends_with(".iam") {
                                    index.entry(lower).or_default().push(path);
                                }
                            }
                            Err(_) => {}
                        }
                    }
                }
                for list in index.values_mut() {
                    list.sort();
                }
                indexes.push(index);
            }
            self.index = Some(indexes);
        }
        self.index.as_deref().expect("built")
    }

    /// The checks of a placed occurrence against the file: its placement in
    /// the document against the transform the file displays it with, and
    /// for a part the bodies' box against the stored range box (and, as
    /// information only, the placed box centre against the stored one,
    /// which the file does not always keep up to date). `placed`: the
    /// placement in the file's assembly (a copy's mirrors or scales).
    fn check(
        &mut self,
        index: usize,
        placed: Option<Transform>,
        o: &Occurrence,
        name: &str,
    ) -> Value {
        let mut out = json!({});
        if let (Some(displayed), Some(placed)) = (o.displayed, placed) {
            let difference = (0..3)
                .map(|r| {
                    let rotation = (0..3)
                        .map(|c| (placed.linear[r][c] - displayed[r][c]).abs())
                        .fold(0.0, f64::max);
                    // A rotation difference counts as its effect at 1 m.
                    (placed.translation[r] - displayed[r][3] * 10.0)
                        .abs()
                        .max(1000.0 * rotation)
                })
                .fold(0.0, f64::max);
            self.display.add(difference, DISPLAY_TOLERANCE, || {
                format!("{name}: placed {difference:.3} mm from where the file displays it")
            });
            out["display_difference"] = json!(difference);
        }
        if self.files[index].assembly || self.files[index].found == Found::Missing {
            return out;
        }
        if self.files[index].bounds.is_none() {
            // The part's component, else (only copies of it) its bodies.
            let bounds = match self.files[index].component {
                Some(component) => self.bounds(component),
                None => self.shape_bounds(index),
            };
            self.files[index].bounds = Some(bounds);
        }
        let Some(Some((min, max))) = self.files[index].bounds else {
            out["bounds"] = Value::Null;
            return out;
        };
        if let Some(range) = o.range {
            let stored_min = range[0].map(|v| v * 10.0);
            let stored_max = range[1].map(|v| v * 10.0);
            let diagonal = (0..3)
                .map(|k| (stored_max[k] - stored_min[k]).powi(2))
                .sum::<f64>()
                .sqrt();
            let tolerance = (BOX_TOLERANCE * diagonal).max(MIN_TOLERANCE);
            // The stored range box is not tight (curved faces add to it):
            // the bodies must lie within it; how much larger it is, is
            // information.
            let difference = (0..3)
                .flat_map(|k| [stored_min[k] - min[k], max[k] - stored_max[k]])
                .fold(0.0, f64::max);
            let slack = (0..3)
                .flat_map(|k| [min[k] - stored_min[k], stored_max[k] - max[k]])
                .fold(0.0, f64::max);
            // A part saved after the assembly (its version id is not the
            // one the occurrence stores) may have changed since: its stored
            // range box is information only.
            let checks = if self.files[index].identity == Some(false) {
                &mut self.stale
            } else {
                &mut self.boxes
            };
            checks.add(difference, tolerance, || {
                format!("{name}: the bodies reach {difference:.3} mm out of the stored range box")
            });
            out["box_slack"] = json!(slack);
            out["range"] = json!([stored_min, stored_max]);
            out["range_bodies"] = json!(o.range_bodies);
            out["bodies"] = json!(match self.files[index].component {
                Some(component) => self.doc.0.component_bodies(component).len(),
                None => self.files[index].shapes.as_ref().map_or(0, Vec::len),
            });
            out["bounds"] = json!([min, max]);
            out["box_difference"] = json!(difference);
            out["box_tolerance"] = json!(tolerance);
            if let (Some(center), Some(placed)) = (o.center, placed) {
                let stored = center.map(|v| v * 10.0);
                let ours = placed.apply_point(std::array::from_fn(|k| (min[k] + max[k]) / 2.0));
                let difference = (0..3)
                    .map(|k| (ours[k] - stored[k]).powi(2))
                    .sum::<f64>()
                    .sqrt();
                self.centers.add(difference, tolerance, || {
                    format!(
                        "{name}: the placed box center is {difference:.3} mm from the stored one"
                    )
                });
                out["center_difference"] = json!(difference);
            }
        }
        out
    }

    /// The bounding box of a component's shown bodies (mm, in the
    /// component): the stored range box leaves hidden bodies out.
    fn bounds(&self, component: ComponentUid) -> Option<([f64; 3], [f64; 3])> {
        let doc = &self.doc.0;
        let kernel = doc.kernel();
        let mut out: Option<([f64; 3], [f64; 3])> = None;
        for body in doc.component_bodies(component) {
            if !doc.body_attributes(body).visible {
                continue;
            }
            let Some(shape) = doc.body_shape(body) else {
                continue;
            };
            let Ok(Some(b)) = kernel.bounding_box(shape) else {
                continue;
            };
            out = Some(match out {
                None => (b.min, b.max),
                Some((min, max)) => (
                    std::array::from_fn(|k| min[k].min(b.min[k])),
                    std::array::from_fn(|k| max[k].max(b.max[k])),
                ),
            });
        }
        out
    }

    /// The bounding box of a part file's shown bodies in the part (mm),
    /// from the bodies kept for its copies.
    fn shape_bounds(&self, index: usize) -> Option<([f64; 3], [f64; 3])> {
        let mut out: Option<([f64; 3], [f64; 3])> = None;
        for body in self.files[index].shapes.iter().flatten() {
            if !body.visible {
                continue;
            }
            let Ok(Some(b)) = OcctKernel.bounding_box(&body.shape) else {
                continue;
            };
            out = Some(match out {
                None => (b.min, b.max),
                Some((min, max)) => (
                    std::array::from_fn(|k| min[k].min(b.min[k])),
                    std::array::from_fn(|k| max[k].max(b.max[k])),
                ),
            });
        }
        out
    }
}

/// The affine map of three rows (a placement read from the file, mm) that
/// may mirror or scale; None for one that is not finite or flattens space.
fn affine(rows: &[Vec<f64>]) -> Option<Transform> {
    let t = Transform {
        linear: std::array::from_fn(|r| std::array::from_fn(|c| rows[r][c])),
        translation: std::array::from_fn(|r| rows[r][3]),
    };
    (t.is_finite() && t.determinant().abs() > 1e-9).then_some(t)
}

/// A part document's bodies, for copies.
fn part_bodies(part: &Document) -> Vec<PartBody> {
    part.0
        .bodies()
        .into_iter()
        .map(|b| PartBody {
            name: b.name.clone(),
            shape: b.shape.clone(),
            visible: part.0.body_attributes(b.uid).visible,
        })
        .collect()
}

impl Document {
    fn import_iam_report(&mut self, path: &str, options: &Options) -> Result<Value, ApiError> {
        let started = std::time::Instant::now();
        let top = PathBuf::from(path);
        let name = file_name(&top);
        let fail = |e: &dyn std::fmt::Display| ApiError(format!("{name}: {e}"));
        let file = mitcad_ipt::IptFile::open(&top).map_err(|e| fail(&e))?;
        if !file.is_assembly() {
            return Err(fail(&"not an assembly file"));
        }
        let info = file.document();
        crate::kernel::exchange::ffi::catch_occt_crashes();
        let empty = self.0.features().next().is_none();
        let depth = self.0.undo_depth();
        let label = format!("Import {name}");
        let mut warnings = Vec::new();
        let units = self.apply_part_units(&info, empty, &mut warnings)?;
        // The assembly's properties on the design's root (mitcad#496); a
        // part's come with its component.
        self.0.import_properties(
            &label,
            crate::ipt_import::part_properties(&info, ComponentUid::ROOT),
        );
        let mut import = Import::new(self, options, &top, warnings, started);
        // The files resolved first, so that the parts are counted.
        import.survey(&top, 0, &mut Vec::new(), "");
        import.parts_found = import
            .files
            .iter()
            .filter(|f| !f.assembly && f.path.is_some())
            .count();
        import.place(&top, ComponentUid::ROOT, "", 0, None);
        let Import {
            files,
            mut warnings,
            counts,
            boxes,
            centers,
            display,
            stale,
            list,
            bulbs_copied,
            bulbs_copies_differ,
            ..
        } = import;
        self.0.merge_undo(depth, &label);

        let mut resolution: BTreeMap<&str, usize> = BTreeMap::new();
        for f in &files {
            *resolution.entry(f.found.text()).or_default() += 1;
        }
        let parts =
            |pred: &dyn Fn(&File) -> bool| files.iter().filter(|f| !f.assembly && pred(f)).count();
        let came_in = |f: &File, outcome: &str| {
            f.part
                .as_ref()
                .is_some_and(|p| p["outcome"].as_str() == Some(outcome))
        };
        let replaced = |f: &File| {
            f.part
                .as_ref()
                .is_some_and(|p| p["replay_result"] == "replaced")
        };
        // The parts that came in without geometry (mitcad#1913), with what
        // the assemblies' translation reports say of them.
        let reports = translation_reports(&file, &files);
        let geometry = |f: &File| {
            f.part
                .as_ref()
                .and_then(|p| p["geometry"].as_str().map(str::to_owned))
        };
        let said: Vec<Option<(Option<String>, String)>> = files
            .iter()
            .map(|f| {
                if f.assembly || geometry(f).as_deref() != Some("none") {
                    return None;
                }
                let name = f
                    .path
                    .as_deref()
                    .map_or_else(|| saved_name(&f.saved).to_owned(), file_name);
                reports.iter().find_map(|r| {
                    let c = r.component(&name)?;
                    let text: Vec<&str> = c.messages.iter().map(|m| m.text.as_str()).collect();
                    (!text.is_empty()).then(|| (r.source_extension(), text.join(" ")))
                })
            })
            .collect();
        let without_geometry = parts(&|f| geometry(f).as_deref() == Some("none"));
        let not_found = parts(&|f| geometry(f).as_deref() == Some("not found"));
        let reported = said.iter().flatten().count();
        // One warning per thing a report says, and one for the rest.
        let mut by_saying: BTreeMap<(Option<String>, String), usize> = BTreeMap::new();
        for s in said.iter().flatten() {
            *by_saying.entry(s.clone()).or_default() += 1;
        }
        for ((source, text), n) in by_saying {
            warnings.push(match source {
                Some(source) => format!(
                    "parts without geometry: {n}: the translation report the assembly keeps, of its conversion from a {source} file, says of each: {text}"
                ),
                None => format!(
                    "parts without geometry: {n}: the translation report the assembly keeps says of each: {text}"
                ),
            });
        }
        if without_geometry > reported {
            warnings.push(format!(
                "parts without geometry: {}: their files hold no bodies (no B-rep record holds any, their results list none and they have no mesh features)",
                without_geometry - reported
            ));
        }
        if not_found > 0 {
            warnings.push(format!(
                "parts that list bodies the import did not find in them: {not_found}"
            ));
        }
        let file_values: Vec<Value> = files
            .iter()
            .zip(&said)
            .map(|(f, said)| {
                json!({
                    "saved": f.saved,
                    "path": f.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
                    "found": f.found.text(),
                    // How it was found, and the search folder it was found
                    // in (mitcad#2658).
                    "found_by": f.found.key(),
                    "search_path": f.folder.as_ref().map(|p| p.to_string_lossy().into_owned()),
                    "kind": if f.assembly { "assembly" } else { "part" },
                    "status": f.status,
                    "identity": f.identity,
                    "occurrences": f.occurrences,
                    "part": f.part,
                    // What an assembly's translation report says of a part
                    // without geometry (mitcad#1913).
                    "translation": said.as_ref().map(|(_, text)| text),
                    "component": f.component.map(|c| c.to_string()),
                })
            })
            .collect();
        // The levels of the files' outcomes, of the checks that did not
        // pass and of the warnings (mitcad#1051).
        let mut counts_by_outcome: BTreeMap<FileOutcome, usize> = BTreeMap::new();
        for outcome in files.iter().filter_map(file_outcome) {
            *counts_by_outcome.entry(outcome).or_default() += 1;
        }
        let mut problems = Vec::new();
        if display.agree < display.compared {
            problems.push(format!(
                "{} of {} placements do not agree with the displayed ones",
                display.compared - display.agree,
                display.compared
            ));
        }
        if boxes.agree < boxes.compared {
            problems.push(format!(
                "{} of {} parts' bodies do not lie within their stored range boxes",
                boxes.compared - boxes.agree,
                boxes.compared
            ));
        }
        problems.extend(warnings.iter().cloned());
        let notices = FileOutcome::notices(counts_by_outcome, &problems);
        let light_bulbs = light_bulbs(&files, bulbs_copied, bulbs_copies_differ);
        let report = json!({
            "file": name,
            "format": "iam",
            "release": info.release,
            "units": units,
            "unit_code": info.length_unit_code,
            "occurrences": counts,
            "parts": {
                "files": parts(&|_| true),
                "imported": parts(&|f| f.status == "imported"),
                "missing": parts(&|f| f.found == Found::Missing),
                "failed": parts(&|f| f.status.starts_with("failed")),
                "identity_confirmed": parts(&|f| f.identity == Some(true)),
                "identity_differs": parts(&|f| f.identity == Some(false)),
                // How the imported parts came in (mitcad#507).
                "replayed": parts(&|f| came_in(f, "replayed") && !replaced(f)),
                // Replayed, but the stored bodies replace what differed
                // (mitcad#3318).
                "replaced": parts(&|f| came_in(f, "replayed") && replaced(f)),
                "as_bodies": parts(&|f| came_in(f, "bodies")),
                "copied_after_replay": parts(&|f| {
                    f.part.as_ref().is_some_and(|p| p["copied_after_replay"] == true)
                }),
                // Without geometry in the file, of them as a translation
                // report says, and with listed bodies not found
                // (mitcad#1913).
                "without_geometry": without_geometry,
                "without_geometry_reported": reported,
                "bodies_not_found": not_found,
            },
            "history": options.history,
            "light_bulbs": light_bulbs,
            "assemblies": files.iter().filter(|f| f.assembly).count(),
            "resolution": resolution,
            "files": file_values,
            "boxes": boxes.value(),
            "centers": centers.value(),
            "display": display.value(),
            "stale_boxes": stale.value(),
            "pass": boxes.agree == boxes.compared && display.agree == display.compared,
            "occurrence_list": list,
            "warnings": warnings,
            "notices": mitcad_model::notice::to_json(&notices),
            "seconds": started.elapsed().as_secs_f64(),
        });
        if let Some(path) = &options.report_path {
            let text = serde_json::to_string_pretty(&report).expect("the report serializes");
            std::fs::write(path, format!("{text}\n"))
                .map_err(|e| ApiError(format!("{path}: {e}")))?;
        }
        Ok(report)
    }

    /// The bridge's `import_ipt` with an assembly, `import_iam`: the report
    /// as JSON, or text.
    pub(crate) fn import_iam(&mut self, path: &str, json: &str) -> Result<String, ApiError> {
        let json = if json.trim().is_empty() { "{}" } else { json };
        let options: Options = serde_json::from_str(json)
            .map_err(|e| ApiError(format!("invalid import options: {e}")))?;
        if options.list_files {
            let listing = self.iam_files_listing(path, &options)?;
            return Ok(if options.text {
                listing_text(&listing)
            } else {
                serde_json::to_string_pretty(&listing).expect("the listing serializes")
            });
        }
        let report = self.without_job(|document| document.import_iam_report(path, &options))?;
        Ok(if options.text {
            summary(&report)
        } else {
            serde_json::to_string_pretty(&report).expect("the report serializes")
        })
    }

    /// The referenced files of the assembly at `path` and how each is
    /// found, nothing imported (`list_files`, mitcad#2658): the Missing
    /// Files dialog's rows. Sub-assemblies that are found are followed; the
    /// files of one that is missing are not known yet.
    fn iam_files_listing(&mut self, path: &str, options: &Options) -> Result<Value, ApiError> {
        let top = PathBuf::from(path);
        let name = file_name(&top);
        let file = mitcad_ipt::IptFile::open(&top).map_err(|e| ApiError(format!("{name}: {e}")))?;
        if !file.is_assembly() {
            return Err(ApiError(format!("{name}: not an assembly file")));
        }
        let mut import = Import::new(self, options, &top, Vec::new(), std::time::Instant::now());
        import.survey(&top, 0, &mut Vec::new(), "");
        let Import {
            files, warnings, ..
        } = import;
        let values: Vec<Value> = files
            .iter()
            .map(|f| {
                json!({
                    "saved": f.saved,
                    "name": saved_name(&f.saved),
                    "kind": if f.assembly { "assembly" } else { "part" },
                    "found": f.found.text(),
                    "found_by": f.found.key(),
                    "path": f.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
                    "search_path": f.folder.as_ref().map(|p| p.to_string_lossy().into_owned()),
                    "identity": f.identity,
                    "occurrences": f.used_by,
                })
            })
            .collect();
        Ok(json!({
            "file": name,
            "format": "iam",
            "files": values,
            "missing": files.iter().filter(|f| f.found == Found::Missing).count(),
            "warnings": warnings,
        }))
    }

    /// `{"cmd": "locate_missing_file", "component": "C3", "path": ...}`
    /// (mitcad#2658): the empty component an `.iam` import made for a file
    /// it did not find filled from the file chosen now, as the import
    /// would have filled it (`history` and the part options as for
    /// `import_iam`); `saved` (the missing file's saved path or name) may
    /// name the component instead.
    pub(crate) fn locate_missing_file_command(
        &mut self,
        mut command: Value,
    ) -> Result<Value, ApiError> {
        let Some(map) = command.as_object_mut() else {
            return Err(ApiError("locate_missing_file needs an object".to_owned()));
        };
        map.remove("cmd");
        let path = map
            .remove("path")
            .and_then(|v| v.as_str().map(str::to_owned))
            .ok_or_else(|| ApiError("locate_missing_file needs a \"path\"".to_owned()))?;
        let component = map.remove("component");
        let saved = map.remove("saved");
        let options: Options = serde_json::from_value(command)
            .map_err(|e| ApiError(format!("invalid import options: {e}")))?;
        let component = match (component, saved) {
            (Some(c), _) => serde_json::from_value::<ComponentUid>(c)
                .map_err(|e| ApiError(format!("invalid component: {e}")))?,
            (None, Some(Value::String(saved))) => self
                .0
                .assembly()
                .components
                .iter()
                .find(|c| {
                    c.missing_file
                        .as_deref()
                        .is_some_and(|m| names_saved(&saved, m))
                })
                .map(|c| c.uid)
                .ok_or_else(|| {
                    ApiError("no component of the design stands for that missing file".to_owned())
                })?,
            _ => {
                return Err(ApiError(
                    "locate_missing_file needs a \"component\"".to_owned(),
                ));
            }
        };
        self.without_job(|document| document.locate_missing_file(component, &path, &options))
    }

    /// See [`Document::locate_missing_file_command`]: one undo step; what
    /// it did is taken back when it fails part way.
    fn locate_missing_file(
        &mut self,
        component: ComponentUid,
        path: &str,
        options: &Options,
    ) -> Result<Value, ApiError> {
        let a = self.0.assembly();
        let Some(def) = a.component(component) else {
            return Err(ApiError(format!("component {component} does not exist")));
        };
        let Some(saved) = def.missing_file.clone() else {
            return Err(ApiError(
                "the component does not stand for a missing file".to_owned(),
            ));
        };
        let name = def.name.clone();
        if self.0.features().any(|f| f.component == component)
            || a.children(component).next().is_some()
        {
            return Err(ApiError(
                "the component is not empty any more, so the file cannot fill it".to_owned(),
            ));
        }
        let file = PathBuf::from(path);
        if !file.is_file() {
            return Err(ApiError("the chosen file is not there".to_owned()));
        }
        // A missing file of a .sldasm import (mitcad#2929): filled by that
        // import.
        let saved_path = Path::new(saved_name(&saved));
        if mitcad_sldprt::is_part_path(saved_path) || mitcad_sldprt::is_assembly_path(saved_path) {
            return self.locate_missing_sldprt(component, &saved, &file);
        }
        let chosen = mitcad_ipt::IptFile::open(&file)
            .map_err(|e| ApiError(format!("the chosen file cannot be read: {e}")))?;
        let wants_assembly = saved_name(&saved).to_lowercase().ends_with(".iam");
        if chosen.is_assembly() != wants_assembly {
            return Err(ApiError(
                if wants_assembly {
                    "the missing file is an assembly, but the chosen file is a part"
                } else {
                    "the missing file is a part, but the chosen file is an assembly"
                }
                .to_owned(),
            ));
        }
        let assembly = if wants_assembly {
            Some(mitcad_ipt::assembly::read(&chosen).map_err(|error| {
                eprintln!("import: IAM: {}: {error}", file.display());
                ApiError("the chosen assembly's occurrences cannot be read".to_owned())
            })?)
        } else {
            None
        };
        drop(chosen);
        crate::kernel::exchange::ffi::catch_occt_crashes();
        let depth = self.0.undo_depth();
        let filled = self.fill_missing(component, &saved, &file, assembly.as_ref(), options);
        if filled.is_err() {
            while self.0.undo_depth() > depth && self.0.undo().is_some() {}
            return filled;
        }
        self.0
            .merge_undo(depth, &format!("Locate Missing File {name}"));
        filled
    }

    /// Fills the empty component of a missing file from `file` (a part's
    /// bodies or replayed design, an assembly's occurrences) and clears its
    /// mark; what was done, as JSON.
    fn fill_missing(
        &mut self,
        component: ComponentUid,
        saved: &str,
        file: &Path,
        assembly: Option<&Assembly>,
        options: &Options,
    ) -> Result<Value, ApiError> {
        let name = self.0.assembly().name(component).to_owned();
        let stem = file
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut import = Import::new(self, options, file, Vec::new(), std::time::Instant::now());
        import.files.push(File {
            saved: saved.to_owned(),
            path: Some(file.to_path_buf()),
            found: Found::Chosen,
            folder: None,
            used_by: Vec::new(),
            assembly: assembly.is_some(),
            component: Some(component),
            status: "imported".to_owned(),
            identity: None,
            occurrences: 0,
            part: None,
            bounds: None,
            shapes: None,
            pending: None,
        });
        let part = if let Some(assembly) = assembly {
            import.place_decoded(file, assembly, component, &format!("{name}/"), 1, None);
            None
        } else {
            import.parts_found = 1;
            let (part, summary) = import.part(file).map_err(ApiError)?;
            if summary["outcome"] == "replayed" {
                import
                    .doc
                    .0
                    .fill_component_copy(&part.0, component, None)
                    .map_err(|e| ApiError(e.to_string()))?;
            } else {
                import
                    .fill_bodies(&part, &stem, &summary, component)
                    .map_err(ApiError)?;
            }
            Some(summary)
        };
        import
            .doc
            .0
            .set_component_missing_file(component, None)
            .map_err(|e| ApiError(e.to_string()))?;
        let Import {
            files,
            warnings,
            counts,
            ..
        } = import;
        let renamed = !file_name(file).eq_ignore_ascii_case(saved_name(saved));
        let others: Vec<Value> = files
            .iter()
            .skip(1)
            .map(|f| {
                json!({
                    "saved": f.saved,
                    "path": f.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
                    "found_by": f.found.key(),
                    "kind": if f.assembly { "assembly" } else { "part" },
                    "status": f.status,
                })
            })
            .collect();
        Ok(json!({
            "component": component.to_string(),
            "name": name,
            "saved": saved,
            "file": file.to_string_lossy(),
            "kind": if assembly.is_some() { "assembly" } else { "part" },
            // A chosen file of another name is said (as the import says it).
            "renamed": renamed,
            "part": part,
            "occurrences": counts,
            "files": others,
            "missing": files.iter().filter(|f| f.found == Found::Missing).count(),
            "warnings": warnings,
        }))
    }

    /// `{"cmd": "import_iam", "path": ..., ...}` (also `import_ipt` with an
    /// assembly).
    pub(crate) fn import_iam_command(&mut self, mut command: Value) -> Result<Value, ApiError> {
        let path = command
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| ApiError("import_iam needs a \"path\"".to_owned()))?
            .to_owned();
        if let Some(map) = command.as_object_mut() {
            map.remove("cmd");
            map.remove("path");
        }
        let options: Options = serde_json::from_value(command)
            .map_err(|e| ApiError(format!("invalid import options: {e}")))?;
        if options.list_files {
            return self.iam_files_listing(&path, &options);
        }
        let report = self.without_job(|document| document.import_iam_report(&path, &options))?;
        Ok(json!({
            "file": report["file"],
            "occurrences": report["occurrences"]["placed"],
            // Its outcomes' and warnings' levels (mitcad#1051).
            "notices": report["notices"],
            "report": report,
        }))
    }
}

/// The replayed parts' light-bulb counts summed (each part file's replay
/// report's `light_bulbs` once, regardless of how many times its component
/// is placed), with `copied` and `copies_differ` the parts' sketches and
/// construction features copied into the assembly's components and of them
/// those shown or hidden otherwise than in the part (mitcad#2709). A part
/// without a replay has no counts and adds nothing.
fn light_bulbs(files: &[File], copied: usize, copies_differ: usize) -> LightBulbReport {
    let mut sum = LightBulbReport::default();
    for part in files.iter().filter_map(|f| f.part.as_ref()) {
        let Some(bulbs) = part.get("light_bulbs").filter(|b| b.is_object()) else {
            continue;
        };
        if let Ok(bulbs) = serde_json::from_value::<LightBulbReport>(bulbs.clone()) {
            sum.add_design(&bulbs);
        }
    }
    sum.copied += copied;
    sum.copies_differ += copies_differ;
    sum
}

/// How a referenced file came in (mitcad#1051), from its status and its
/// part's summary; None for a file that was not placed.
fn file_outcome(file: &File) -> Option<FileOutcome> {
    if file.found == Found::Missing {
        return Some(FileOutcome::Missing);
    }
    if file.status.starts_with("a cycle") {
        return Some(FileOutcome::Cycle);
    }
    if file.status.starts_with("failed") {
        return Some(FileOutcome::Failed);
    }
    if file.status != "imported" {
        return None;
    }
    if file.assembly {
        return Some(FileOutcome::Assembly);
    }
    let part = file.part.as_ref()?;
    if part["outcome"] == "replayed" && part["replay_result"] == "replaced" {
        return Some(FileOutcome::Replaced);
    }
    if part["outcome"] == "replayed" {
        return Some(FileOutcome::Replayed);
    }
    if part["copied_after_replay"] == true {
        return Some(FileOutcome::CopiedBodies);
    }
    // Its stored bodies: as asked or for want of a history, or instead of a
    // replay that failed or hung.
    let reason = part["reason"].as_str().unwrap_or_default();
    Some(if reason.starts_with("the replay") {
        FileOutcome::Fallback
    } else {
        FileOutcome::Bodies
    })
}

/// The watchdog's notes in a part's import report: the geometry kernel
/// calls that did not return (mitcad#507).
fn hangs(report: &Value) -> Vec<String> {
    report["warnings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|w| w.contains("the geometry kernel did not return"))
        .map(str::to_owned)
        .collect()
}

/// The listing of `list_files` as text (mitcad#2658): a line per file, how
/// it is found and the occurrences that use it.
fn listing_text(listing: &Value) -> String {
    let mut text = format!(
        "Files of assembly {}: {} missing\n",
        listing["file"].as_str().unwrap_or_default(),
        listing["missing"].as_u64().unwrap_or(0)
    );
    for f in listing["files"].as_array().into_iter().flatten() {
        let used: Vec<&str> = f["occurrences"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        text += &format!(
            "  {} {}: {}{} (used by {})\n",
            f["kind"].as_str().unwrap_or_default(),
            f["saved"].as_str().unwrap_or_default(),
            f["found"].as_str().unwrap_or_default(),
            f["path"]
                .as_str()
                .map(|p| format!(", {p}"))
                .unwrap_or_default(),
            used.join(", ")
        );
    }
    for w in listing["warnings"].as_array().into_iter().flatten() {
        text += &format!("  warning: {}\n", w.as_str().unwrap_or_default());
    }
    text
}

/// The import report as text.
fn summary(report: &Value) -> String {
    let n = |v: &Value| v.as_u64().unwrap_or(0);
    let o = &report["occurrences"];
    let p = &report["parts"];
    let mut text = format!(
        "Imported assembly {}: {} occurrences placed ({} suppressed, {} hidden, {} of missing files, {} not placed); \
         {} part files ({} imported, {} missing, {} failed; {} identities confirmed, {} differ), {} sub-assemblies; units: {}\n",
        report["file"].as_str().unwrap_or_default(),
        n(&o["placed"]),
        n(&o["suppressed"]),
        n(&o["hidden"]),
        n(&o["of_missing_files"]),
        n(&o["not_placed"]) + n(&o["without_file"]) + n(&o["without_placement"]),
        n(&p["files"]),
        n(&p["imported"]),
        n(&p["missing"]),
        n(&p["failed"]),
        n(&p["identity_confirmed"]),
        n(&p["identity_differs"]),
        n(&report["assemblies"]),
        report["units"].as_str().unwrap_or("mm"),
    );
    let resolution: Vec<String> = report["resolution"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| format!("{v} {k}"))
        .collect();
    text += &format!("  files found: {}\n", resolution.join(", "));
    // Parts without geometry (mitcad#1913).
    let (none, not_found) = (n(&p["without_geometry"]), n(&p["bodies_not_found"]));
    if none + not_found > 0 {
        text += &format!(
            "  parts without geometry: {none} ({} as a translation report says); parts that list bodies not found: {not_found}\n",
            n(&p["without_geometry_reported"])
        );
    }
    if report["history"] == true {
        let copied = n(&p["copied_after_replay"]);
        text += &format!(
            "  parts with their design history: {} replayed, {} as their stored bodies",
            n(&p["replayed"]),
            n(&p["as_bodies"]).saturating_sub(copied)
        );
        // Replayed, but not to their stored bodies on their own
        // (mitcad#3318).
        let replaced = n(&p["replaced"]);
        if replaced > 0 {
            text += &format!(
                ", {replaced} replayed with their stored bodies in place of what differed"
            );
        }
        if copied > 0 {
            text += &format!(", {copied} as transformed body copies");
        }
        text.push('\n');
    }
    let light_bulbs: LightBulbReport =
        serde_json::from_value(report["light_bulbs"].clone()).unwrap_or_default();
    light_bulbs.write_summary(&mut text);
    // The copies in the components against their parts (mitcad#2709).
    if light_bulbs.copied > 0 {
        text += &format!(
            "  light bulbs in the components: {} sketches and construction features copied, {} shown or hidden otherwise than in their parts\n",
            light_bulbs.copied, light_bulbs.copies_differ
        );
    }
    for (key, what) in [
        ("display", "placements agree with the displayed ones"),
        ("boxes", "parts' bodies lie within their stored range boxes"),
    ] {
        let c = &report[key];
        text += &format!(
            "  check: {} of {} {} (largest difference {:.3} mm)\n",
            n(&c["agree"]),
            n(&c["compared"]),
            what,
            c["worst"].as_f64().unwrap_or_default()
        );
        for f in c["failures"].as_array().into_iter().flatten() {
            text += &format!("  check failed: {}\n", f.as_str().unwrap_or_default());
        }
    }
    // Information only: the range boxes of parts saved after the assembly,
    // and the stored centres, which the file does not always keep up to
    // date.
    for (key, what) in [
        (
            "stale_boxes",
            "parts saved after the assembly lie within their stored range boxes",
        ),
        ("centers", "stored box centers agree"),
    ] {
        let c = &report[key];
        text += &format!(
            "  {} of {} {} (largest difference {:.3} mm)\n",
            n(&c["agree"]),
            n(&c["compared"]),
            what,
            c["worst"].as_f64().unwrap_or_default()
        );
    }
    for f in report["files"].as_array().into_iter().flatten() {
        let part = &f["part"];
        let detail = if part.is_object() {
            let counts: Vec<String> = part["counts"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(k, v)| format!("{v} {k}"))
                .collect();
            // With the history: replayed, or the bodies placed and why
            // (mitcad#507).
            let outcome = match (report["history"] == true, part["outcome"].as_str()) {
                // (mitcad#3318) Not replayed to its stored bodies on its own.
                (true, Some("replayed")) if part["replay_result"] == "replaced" => format!(
                    "; replayed, its stored bodies in place of what differed: {} items, {} \
                     verified, {} parameters",
                    n(&part["items"]),
                    n(&part["verified"]),
                    n(&part["parameters"])
                ),
                (true, Some("replayed")) => format!(
                    "; replayed: {} items, {} verified, {} parameters",
                    n(&part["items"]),
                    n(&part["verified"]),
                    n(&part["parameters"])
                ),
                (true, Some("bodies")) if part["copied_after_replay"] == true => format!(
                    "; transformed body copies: {}",
                    part["reason"].as_str().unwrap_or_default()
                ),
                (true, Some(_)) => format!(
                    "; bodies only: {}",
                    part["reason"].as_str().unwrap_or_default()
                ),
                _ => String::new(),
            };
            // Why it has no bodies (mitcad#1913).
            let geometry = match (part["geometry"].as_str(), f["translation"].as_str()) {
                (Some("none"), Some(said)) => {
                    format!("; no geometry: the translation report says: {said}")
                }
                (Some("none"), None) => "; no geometry in the file".to_owned(),
                (Some("not found"), _) => "; the bodies it lists were not found".to_owned(),
                _ => String::new(),
            };
            format!(
                ": {} bodies ({} valid, {} not built){}{}{}",
                n(&part["bodies"]),
                n(&part["valid"]),
                n(&part["not_built"]),
                if counts.is_empty() {
                    String::new()
                } else {
                    format!("; features {}", counts.join(", "))
                },
                outcome,
                geometry
            )
        } else {
            String::new()
        };
        text += &format!(
            "  {} {} ({}, {} occurrences{}): {}{}\n",
            f["kind"].as_str().unwrap_or_default(),
            f["path"]
                .as_str()
                .unwrap_or(f["saved"].as_str().unwrap_or_default()),
            f["found"].as_str().unwrap_or_default(),
            n(&f["occurrences"]),
            match f["identity"].as_bool() {
                Some(true) => ", identity confirmed",
                Some(false) => ", identity differs",
                None => "",
            },
            f["status"].as_str().unwrap_or_default(),
            detail
        );
    }
    for w in report["warnings"].as_array().into_iter().flatten() {
        text += &format!("  warning: {}\n", w.as_str().unwrap_or_default());
    }
    text
}

#[cfg(test)]
mod tests {
    //! The replayed parts' light bulbs in the report (mitcad#2709).
    use super::*;

    fn part_file(part: Value) -> File {
        File {
            saved: "part.ipt".to_owned(),
            path: Some(PathBuf::from("part.ipt")),
            found: Found::Relative,
            folder: None,
            used_by: Vec::new(),
            assembly: false,
            component: None,
            status: "imported".to_owned(),
            identity: Some(true),
            occurrences: 1,
            part: Some(part),
            bounds: None,
            shapes: None,
            pending: None,
        }
    }

    /// Each replayed part file's counts summed once; a part that came in
    /// as its stored bodies (no `light_bulbs`, or null as a bundle once
    /// wrote, which made every `.iam` import panic) adds nothing. The
    /// copies in the components are added, and the summary says the counts
    /// as "shown / in the file shown".
    #[test]
    fn the_parts_light_bulbs_are_summed_and_said() {
        let replayed = |sketches: usize, unknown: usize, shown: usize| {
            let bulbs = LightBulbReport {
                sketch_bulbs: sketches,
                sketch_bulbs_unknown: unknown,
                construction_bulbs: 1,
                bulbs_set: 1,
                sketches_shown: shown,
                sketches_shown_in_file: shown,
                construction_shown: 0,
                construction_shown_in_file: 0,
                ..LightBulbReport::default()
            };
            json!({"outcome": "replayed", "light_bulbs": bulbs})
        };
        let files = [
            part_file(replayed(3, 0, 1)),
            part_file(replayed(2, 1, 1)),
            part_file(json!({"outcome": "bodies"})),
            part_file(json!({"outcome": "bodies", "light_bulbs": null})),
        ];
        let sum = light_bulbs(&files, 6, 0);
        assert_eq!(sum.sketch_bulbs, 5);
        assert_eq!(sum.sketch_bulbs_unknown, 1);
        assert_eq!(sum.construction_bulbs, 2);
        assert_eq!(sum.sketches_shown, 2);
        assert_eq!(sum.sketches_shown_in_file, 2);
        assert_eq!(sum.differ_from_file, 0);
        assert_eq!(sum.copied, 6);
        assert_eq!(sum.copies_differ, 0);

        let report = json!({
            "file": "top.iam", "history": true,
            "parts": {"replayed": 2, "as_bodies": 2},
            "light_bulbs": sum,
        });
        let text = summary(&report);
        for line in [
            "light bulbs: 5 sketches (1 unknown), 2 construction features (0 unknown)",
            "light bulbs shown / in the file shown: 2 / 2 sketches, 0 / 0 construction features; \
             0 shown or hidden otherwise than in the file",
            "light bulbs in the components: 6 sketches and construction features copied, 0 shown \
             or hidden otherwise than in their parts",
        ] {
            assert!(text.contains(line), "{line}\n{text}");
        }
        // A report without light bulbs (an older one) is said without them.
        let text = summary(&json!({"file": "top.iam"}));
        assert!(!text.contains("light bulbs"), "{text}");
    }
}
