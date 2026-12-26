// SPDX-License-Identifier: MIT
//! The `.par`, `.psm` and `.asm` import (mitcad#6766): exact bodies and
//! assembly structure, no feature history. The files are read by
//! `mitcad_par`, the bodies built by OCCT as the `.sldprt` import's stored
//! bodies are (`build_xt_bodies`).
//!
//! - A component's file (`.par`; `.psm`, sheet metal as it is folded): its
//!   bodies as last saved as one base feature, with their names, their and
//!   their faces' colours, hidden ones hidden, and the material when it is
//!   one of MitCad's.
//! - An assembly (`.asm`): each linked file a component (imported once), a
//!   sub-assembly's components inside it, each reference an occurrence at
//!   the file's placement (metres become mm). Suppressed references are
//!   left out, hidden ones hidden.
//! - The linked files are found as the `.sldasm` import finds its own
//!   (`find_saved`): a file chosen for it (`files`), else where it was
//!   saved, else from the assembly's folder as both were, else beside it,
//!   else by name, also in the `search_paths` folders. One not found is an
//!   empty component marked with its saved path (Locate Missing File fills
//!   it). `list_files` lists the files and how each is found, importing
//!   nothing.
//! - What does not come in is said, each thing once: the feature history,
//!   an assembly's relationships and its own features, a flat pattern; a
//!   body or a file that does not read, by its name. Nothing is replaced
//!   by a mesh or an approximation.
//! - Checks: every body built and every solid valid, each body's box
//!   holding its own geometry; in an assembly each component's bodies
//!   within the box the assembly stores for them.
//!
//! The `import_par` document command and `mitcad-cli import-par`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Value, json};

use mitcad_import::file_search::FolderSearch;
use mitcad_import::outcomes::{BodyOutcome, FileOutcome};
use mitcad_import::whole_import;
use mitcad_model::{BaseInput, ComponentUid};
use mitcad_model_api::ApiError;
use mitcad_par::{Assembly, DocKind, Linked, read_assembly, read_component};

use crate::Document;
use crate::brep_import::Source;
use crate::ipt_import::mitcad_material;
use crate::kernel::exchange::ffi::catch_occt_crashes;
use crate::sldprt_import::{
    BuiltBodies, Found, bounds_value, build_xt_bodies, file_name, find_saved, folder_search, holds,
    numbered_names, saved_name, stem, tidy,
};
use crate::xt_import::{body_notes, triple};

/// The options of `import_par` (JSON).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    /// A readable report instead of JSON.
    #[serde(default)]
    text: bool,
    /// Also write the JSON report to this file.
    #[serde(default)]
    report_path: Option<String>,
    /// More folders searched by name, with their subfolders, for the
    /// linked files, after the assembly's own folder tree.
    #[serde(default, alias = "search")]
    search_paths: Vec<String>,
    /// Files chosen for linked files: the saved path as the assembly
    /// stores it (either separator, any case), or its file name alone, to
    /// the file to use.
    #[serde(default)]
    files: BTreeMap<String, String>,
    /// Only list the linked files and how each is found: nothing is
    /// imported.
    #[serde(default)]
    list_files: bool,
    /// Take the linked files only from the assembly's own folder and the
    /// folders in it, wherever the assembly says they are (an agent's
    /// import, which may read that place and no other).
    #[serde(default)]
    own_folder: bool,
}

/// How deep sub-assemblies are followed.
const MAX_DEPTH: usize = 32;
/// The endings of the files an assembly links.
const ENDINGS: &[&str] = &["par", "psm", "asm"];

/// What does not come in, each said once an import.
const NO_HISTORY: &str =
    "the feature history was not brought in: the bodies came in as they were last saved";
const NO_FLAT_PATTERN: &str =
    "the flat pattern was not brought in: the sheet metal came in as it is folded";
const NO_RELATIONSHIPS: &str = "the relationships between the assembly's components were not brought in: the components came in where the file has them";
const NO_OWN_FEATURES: &str = "the assembly's own features, which change its components' shapes, were not brought in: the components came in as their own files have them";

/// A component's file, read and its bodies built.
struct Built {
    built: BuiltBodies,
    /// Whether the file shows each body that was built.
    shown: Vec<bool>,
    material: Option<String>,
    flat_pattern: bool,
    kind: DocKind,
    release: Option<u16>,
    modeller_version: Option<u32>,
    /// What was not read, or not built as it is, in words.
    notes: Vec<String>,
}

/// Reads a component's file and builds its bodies.
fn build_component(path: &Path) -> Result<Built, String> {
    let document = mitcad_par::Document::open(path)?;
    if document.kind == DocKind::Assembly {
        return Err("it holds an assembly, not a component's bodies".to_owned());
    }
    let read = read_component(&document)?;
    let name = file_name(path);
    let version = read
        .modeller_version
        .map(|v| v.to_string())
        .unwrap_or_default();
    let numbered = numbered_names(stem(path).trim(), read.bodies.len());
    let mut names = Vec::new();
    let mut shown = Vec::new();
    let mut bodies = Vec::new();
    for (body, own_name) in read.bodies.into_iter().zip(numbered) {
        names.push(body.name.unwrap_or(own_name));
        shown.push(body.shown);
        bodies.push(body.body);
    }
    let source = Source {
        document: "",
        blob: &name,
        asm_version: &version,
        history: false,
        history_step: 0,
    };
    let built = build_xt_bodies(&source, &bodies, &names);
    let shown = built
        .values
        .iter()
        .zip(shown)
        .filter(|(v, _)| v["built"] == true)
        .map(|(_, shown)| shown)
        .collect();
    let mut notes = read.notes;
    for v in &built.values {
        let body = v["name"].as_str().unwrap_or_default();
        notes.extend(body_notes(v).into_iter().map(|n| format!("{body}: {n}")));
    }
    if let Some(material) = &read.material
        && mitcad_material(material).is_none()
    {
        notes.push(format!(
            "its material {material} is not one of MitCad's: the bodies came in without a material"
        ));
    }
    if built.values.is_empty() && notes.is_empty() {
        notes.push("the file holds no bodies".to_owned());
    }
    Ok(Built {
        built,
        shown,
        material: read.material,
        flat_pattern: read.flat_pattern,
        kind: document.kind,
        release: document.release,
        modeller_version: read.modeller_version,
        notes,
    })
}

/// How many bodies of report rows were built, and how many of the solid
/// ones are valid: (rows, built, solids, valid solids).
fn body_counts(rows: &[Value]) -> (usize, usize, usize, usize) {
    let count = |f: &dyn Fn(&Value) -> bool| rows.iter().filter(|b| f(b)).count();
    (
        rows.len(),
        count(&|b| b["built"] == true),
        count(&|b| b["kind"] == "solid"),
        count(&|b| b["kind"] == "solid" && b["solid"] == true && b["valid"] == true),
    )
}

/// The report's word for the kind of a component's file.
fn format_of(kind: DocKind) -> &'static str {
    match kind {
        DocKind::Component => "par",
        DocKind::SheetMetal => "psm",
        DocKind::Assembly => "asm",
    }
}

/// A linked file.
struct FileEntry {
    /// The path as the assembly stores it.
    saved: String,
    assembly: bool,
    found: Found,
    path: Option<PathBuf>,
    outcome: Option<FileOutcome>,
    occurrences: usize,
    /// The names of the references that use it (listing only).
    used_by: Vec<String>,
    component: Option<ComponentUid>,
    report: Value,
    error: Option<String>,
}

impl FileEntry {
    fn value(&self) -> Value {
        json!({
            "saved": self.saved,
            "name": saved_name(&self.saved),
            "kind": if self.assembly { "assembly" } else { "part" },
            "found": self.found.text(),
            "found_by": self.found.key(),
            "path": self.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
            "occurrences": self.occurrences,
            "outcome": self.outcome.map(|o| format!("{o:?}").to_lowercase()),
            // As the Import Report shows it.
            "status": match self.outcome {
                Some(FileOutcome::Assembly) => "placed",
                Some(FileOutcome::Missing) => "missing",
                Some(FileOutcome::Failed) => "failed",
                Some(_) => "imported",
                None if self.found == Found::Missing => "missing",
                None if self.error.is_some() => "failed",
                None => "found",
            },
            "error": self.error,
            "report": self.report,
            "components": self.component.iter().map(ToString::to_string).collect::<Vec<_>>(),
        })
    }
}

/// An assembly's import under way.
struct Import<'a> {
    doc: &'a mut Document,
    options: &'a Options,
    search: FolderSearch,
    files: Vec<FileEntry>,
    /// The assemblies being placed, outermost first: one that is placed
    /// inside itself is left out.
    open: Vec<PathBuf>,
    counts: BTreeMap<&'static str, usize>,
    /// Each occurrence placed: its names and its placement (mm).
    placements: Vec<Value>,
    warnings: Vec<String>,
    /// What does not come in, said once.
    left_out: BTreeSet<&'static str>,
    boxes_compared: usize,
    boxes_agree: usize,
}

/// The folder a file is in.
fn folder_of(path: &Path) -> PathBuf {
    path.parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .to_path_buf()
}

/// Opens an assembly's file.
fn open_assembly(path: &Path) -> Result<Assembly, String> {
    let document = mitcad_par::Document::open(path)?;
    if document.kind != DocKind::Assembly {
        return Err("it holds a component's bodies, not an assembly".to_owned());
    }
    read_assembly(&document)
}

impl<'a> Import<'a> {
    fn new(doc: &'a mut Document, options: &'a Options, top: &Path) -> Import<'a> {
        Import {
            doc,
            options,
            search: folder_search(top, &options.search_paths, ENDINGS),
            files: Vec::new(),
            open: vec![tidy(top.to_path_buf())],
            counts: BTreeMap::new(),
            placements: Vec::new(),
            warnings: Vec::new(),
            left_out: BTreeSet::new(),
            boxes_compared: 0,
            boxes_agree: 0,
        }
    }

    fn count(&mut self, what: &'static str) {
        *self.counts.entry(what).or_default() += 1;
    }

    fn counted(&self, what: &str) -> usize {
        self.counts.get(what).copied().unwrap_or(0)
    }

    /// The entry of a linked file, made on its first reference.
    fn entry(&mut self, linked: &Linked, folder: &Path) -> usize {
        let norm = |s: &str| s.replace('\\', "/").to_lowercase();
        if let Some(i) = self
            .files
            .iter()
            .position(|f| norm(&f.saved) == norm(&linked.path))
        {
            return i;
        }
        let (mut found, path) = find_saved(
            &linked.path,
            &linked.assembly_path().unwrap_or_default(),
            folder,
            &self.options.files,
            &mut self.search,
            &mut self.warnings,
        );
        let mut path = path.map(tidy);
        if self.options.own_folder && !path.as_deref().is_some_and(|p| self.in_own_folder(p)) {
            // By its name, beside the assembly or in the folders below.
            let (by_name, named) = find_saved(
                saved_name(&linked.path),
                "",
                folder,
                &BTreeMap::new(),
                &mut self.search,
                &mut self.warnings,
            );
            path = named.map(tidy).filter(|p| self.in_own_folder(p));
            found = if path.is_some() {
                by_name
            } else {
                Found::Missing
            };
        }
        // The same file found under two saved paths is one entry.
        if let Some(p) = &path
            && let Some(i) = self.files.iter().position(|f| f.path.as_ref() == Some(p))
        {
            return i;
        }
        self.files.push(FileEntry {
            saved: linked.path.clone(),
            assembly: mitcad_par::is_assembly_path(Path::new(saved_name(&linked.path))),
            found,
            path,
            outcome: None,
            occurrences: 0,
            used_by: Vec::new(),
            component: None,
            report: Value::Null,
            error: None,
        });
        self.files.len() - 1
    }

    /// Whether a file lies in the top assembly's folder or a folder in it,
    /// links followed.
    fn in_own_folder(&self, file: &Path) -> bool {
        let own = self.open.first().map(|top| folder_of(top));
        match (
            own.and_then(|own| own.canonicalize().ok()),
            file.canonicalize(),
        ) {
            (Some(own), Ok(file)) => file.starts_with(own),
            _ => false,
        }
    }

    /// The name of a file's component.
    fn component_name(&self, index: usize) -> String {
        let name = stem(Path::new(saved_name(&self.files[index].saved)));
        name.trim().to_owned()
    }

    /// Lists the files an assembly uses, importing nothing (`list_files`).
    fn survey(&mut self, assembly: &Assembly, folder: &Path, depth: usize) {
        for r in assembly.references.iter().filter(|r| !r.suppressed) {
            let Some(linked) = r.file.and_then(|f| assembly.files.get(f)) else {
                continue;
            };
            let index = self.entry(linked, folder);
            let first = self.files[index].occurrences == 0;
            self.files[index].occurrences += 1;
            // The occurrences that use it, by name (the Missing Files
            // dialog's rows; the first 50).
            if self.files[index].used_by.len() < 50 {
                let name = match &r.name {
                    Some(name) => name.clone(),
                    None => self.component_name(index),
                };
                self.files[index].used_by.push(name);
            }
            // (An assembly inside itself has an entry by then, or is the
            // one being listed.)
            if !first || !self.files[index].assembly || depth >= MAX_DEPTH {
                continue;
            }
            let Some(path) = self.files[index].path.clone() else {
                continue;
            };
            if self.open.contains(&path) {
                continue;
            }
            match open_assembly(&path) {
                Ok(sub) => self.survey(&sub, &folder_of(&path), depth + 1),
                Err(e) => self.files[index].error = Some(e),
            }
        }
    }

    /// Takes what an assembly's reader says of it. `name`: a sub-assembly's.
    fn take_notes(&mut self, assembly: &Assembly, name: Option<&str>) {
        let named = |note: &str| match name {
            Some(name) => format!("{name}: {note}"),
            None => note.to_owned(),
        };
        self.warnings
            .extend(assembly.notes.iter().map(|n| named(n)));
        if assembly.unread > 0 {
            *self.counts.entry("unread").or_default() += assembly.unread;
            self.warnings.push(named(&format!(
                "{} of the assembly's components could not be read: left out",
                assembly.unread
            )));
        }
        if assembly.relationships > 0 {
            self.left_out.insert(NO_RELATIONSHIPS);
        }
        if assembly.own_features {
            self.left_out.insert(NO_OWN_FEATURES);
        }
    }

    /// Places an assembly's references in `parent`.
    fn place_all(
        &mut self,
        assembly: &Assembly,
        parent: ComponentUid,
        folder: &Path,
        depth: usize,
    ) {
        for r in &assembly.references {
            if whole_import::stopped() {
                return;
            }
            if r.suppressed {
                self.count("suppressed");
                continue;
            }
            let Some(linked) = r.file.and_then(|f| assembly.files.get(f)) else {
                self.count("without_file");
                self.warnings.push(match &r.name {
                    Some(name) => format!("{name}: the assembly names no file for it: left out"),
                    None => "a component the assembly names no file for was left out".to_owned(),
                });
                continue;
            };
            let index = self.entry(linked, folder);
            let name = self.component_name(index);
            if self.files[index]
                .path
                .as_ref()
                .is_some_and(|p| self.open.contains(p))
            {
                self.count("cycle");
                let why = "the assembly contains itself: left out inside itself";
                self.warnings.push(format!("{name}: {why}"));
                if self.files[index].component.is_none() {
                    self.files[index].error = Some(why.to_owned());
                }
                continue;
            }
            let rows: Vec<Vec<f64>> = r
                .rows
                .iter()
                .map(|row| vec![row[0], row[1], row[2], row[3] * 1000.0])
                .collect();
            // A placement that is no movement is not replaced by another.
            let Ok((transform, _)) = mitcad_model::assembly::from_rows_straightened(&rows) else {
                self.count("not_rigid");
                self.warnings.push(format!(
                    "an occurrence of {name} is not placed by a move and a turn alone: left out"
                ));
                continue;
            };
            let placed = match self.files[index].component {
                Some(c) => self
                    .doc
                    .0
                    .add_occurrence(c, parent, transform)
                    .map(|o| (c, o)),
                None => match self.doc.0.add_component(Some(&name), parent, transform) {
                    Ok((c, o)) => {
                        self.files[index].component = Some(c);
                        self.fill(index, c, depth);
                        Ok((c, o))
                    }
                    Err(e) => Err(e),
                },
            };
            let (component, occurrence) = match placed {
                Ok(x) => x,
                Err(e) => {
                    self.count("not_placed");
                    self.warnings
                        .push(format!("an occurrence of {name} could not be placed: {e}"));
                    continue;
                }
            };
            self.compare_boxes(index, r.bounds);
            self.files[index].occurrences += 1;
            self.count("placed");
            if r.hidden {
                self.count("hidden");
                let _ = self.doc.0.set_occurrence_visible(occurrence, false);
            }
            self.placements.push(json!({
                "name": name,
                "instance_name": r.name,
                "component": component.to_string(),
                "parent": parent.to_string(),
                "hidden": r.hidden,
                // The placement in its parent (mm), rows of
                // `[m0, m1, m2, t]`.
                "rows": rows,
            }));
        }
    }

    /// A component's built bodies against the box a reference stores for
    /// them (once a file).
    fn compare_boxes(&mut self, index: usize, stored: Option<([f64; 3], [f64; 3])>) {
        let report = &mut self.files[index].report;
        let (Some((lo, hi)), true) = (stored, report["stored_bounds"].is_null()) else {
            return;
        };
        let corner = |v: &Value| -> Option<[f64; 3]> {
            Some([v[0].as_f64()?, v[1].as_f64()?, v[2].as_f64()?])
        };
        let built = &report["built_bounds"];
        let (Some(built_lo), Some(built_hi)) = (corner(&built["min"]), corner(&built["max"]))
        else {
            return;
        };
        let stored = (lo.map(|v| v * 1000.0), hi.map(|v| v * 1000.0));
        let agrees = holds(stored, (built_lo, built_hi));
        report["stored_bounds"] = bounds_value(Some(stored));
        report["within_stored_bounds"] = json!(agrees);
        self.boxes_compared += 1;
        self.boxes_agree += usize::from(agrees);
    }

    /// Fills a file's new component: a component's bodies, a sub-assembly's
    /// components; a file not found leaves it empty, marked with the file's
    /// saved path.
    fn fill(&mut self, index: usize, component: ComponentUid, depth: usize) {
        let Some(path) = self.files[index].path.clone() else {
            let saved = self.files[index].saved.clone();
            let _ = self
                .doc
                .0
                .set_component_missing_file(component, Some(&saved));
            self.files[index].outcome = Some(FileOutcome::Missing);
            return;
        };
        let filled = if self.files[index].assembly {
            self.fill_assembly(&path, component, depth)
                .map(|()| FileOutcome::Assembly)
        } else {
            self.fill_bodies(index, &path, component)
                .map(|()| FileOutcome::Bodies)
        };
        self.files[index].outcome = Some(match filled {
            Ok(outcome) => outcome,
            Err(e) => {
                self.warnings.push(format!("{}: {e}", file_name(&path)));
                self.files[index].error = Some(e);
                FileOutcome::Failed
            }
        });
    }

    fn fill_assembly(
        &mut self,
        path: &Path,
        component: ComponentUid,
        depth: usize,
    ) -> Result<(), String> {
        if depth >= MAX_DEPTH {
            return Err("sub-assemblies nest too deep: its components are left out".to_owned());
        }
        let sub = open_assembly(path)?;
        self.take_notes(&sub, Some(&file_name(path)));
        self.open.push(path.to_path_buf());
        self.place_all(&sub, component, &folder_of(path), depth + 1);
        self.open.pop();
        Ok(())
    }

    fn fill_bodies(
        &mut self,
        index: usize,
        path: &Path,
        component: ComponentUid,
    ) -> Result<(), String> {
        if !mitcad_par::is_component_path(path) {
            return Err("a file of this kind in an assembly is not read".to_owned());
        }
        let built = build_component(path)?;
        let name = file_name(path);
        self.warnings
            .extend(built.notes.iter().map(|n| format!("{name}: {n}")));
        self.left_out.insert(NO_HISTORY);
        if built.flat_pattern {
            self.left_out.insert(NO_FLAT_PATTERN);
        }
        self.files[index].report = component_report(&built);
        let warnings = add_bodies(self.doc, path, Some(component), built)
            .map_err(|e| format!("its bodies could not be added: {e}"))?;
        self.warnings.extend(warnings);
        Ok(())
    }
}

/// A component's file in the report: its bodies and what else it holds.
fn component_report(built: &Built) -> Value {
    json!({
        "format": format_of(built.kind),
        "release": built.release,
        "modeller_version": built.modeller_version,
        "material": built.material,
        "flat_pattern": built.flat_pattern,
        "bodies": built.built.values,
        // (The box an assembly stores for a component leaves its surface
        // bodies out where it has solids.)
        "built_bounds": bounds_value(built.built.solid_bounds.or(built.built.bounds)),
        "stored_bounds": Value::Null,
    })
}

/// Adds a component's built bodies as one base feature, in `component`
/// (the design's own when None): hidden ones hidden, with its material.
/// What the model says of them.
fn add_bodies(
    document: &mut Document,
    path: &Path,
    component: Option<ComponentUid>,
    built: Built,
) -> Result<Vec<String>, ApiError> {
    if built.built.bodies.is_empty() {
        return Ok(Vec::new());
    }
    let name = file_name(path);
    let added = document.0.add_colored_base_features(
        &format!("Import {name}"),
        vec![BaseInput {
            name: Some(stem(path).trim().to_owned()),
            source: Some(name),
            component,
            ..BaseInput::new(built.built.bodies)
        }],
    )?;
    let material = built.material.as_deref().and_then(mitcad_material);
    let bodies = added.iter().flat_map(|f| &f.bodies);
    for (body, shown) in bodies.zip(built.shown) {
        if let Some(id) = material {
            document.0.set_body_material(body.uid, Some(id))?;
        }
        if !shown {
            document.0.set_body_visible(body.uid, false)?;
        }
    }
    Ok(added.into_iter().flat_map(|a| a.warnings).collect())
}

impl Document {
    /// The import of a component's file.
    fn import_par_bodies(&mut self, path: &Path) -> Result<Value, ApiError> {
        let name = file_name(path);
        let started = std::time::Instant::now();
        catch_occt_crashes();
        let built = build_component(path).map_err(|e| ApiError(format!("{name}: {e}")))?;
        whole_import::check().map_err(ApiError)?;
        let mut report = component_report(&built);
        let bodies = built.built.values.clone();
        let outcomes = built.built.outcomes.clone();
        let bounds = built.built.bounds;
        let hidden = built.shown.iter().filter(|s| !**s).count();
        let mut warnings = built.notes.clone();
        if !bodies.is_empty() {
            warnings.push(NO_HISTORY.to_owned());
        }
        if built.flat_pattern {
            warnings.push(NO_FLAT_PATTERN.to_owned());
        }
        let depth = self.0.undo_depth();
        warnings.extend(add_bodies(self, path, None, built)?);
        self.0.merge_undo(depth, &format!("Import {name}"));
        let (stored, made, solids, valid) = body_counts(&bodies);
        let with_box: Vec<bool> = bodies
            .iter()
            .filter_map(|b| b["box_holds_geometry"].as_bool())
            .collect();
        let holds_own = with_box.iter().filter(|h| **h).count();
        let checks = vec![
            json!({"name": "bodies stored", "expected": "> 0", "found": stored, "pass": stored > 0}),
            json!({"name": "every body built", "expected": stored, "found": made, "pass": made == stored}),
            json!({"name": "every solid valid", "expected": solids, "found": valid, "pass": valid == solids}),
            json!({"name": "each body's box holds its own geometry", "expected": with_box.len(), "found": holds_own, "pass": holds_own == with_box.len()}),
        ];
        let items: Vec<Value> = bodies
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let outcome = if b["built"] != true {
                    "not built"
                } else if b["kind"] == "solid" && b["valid"] != true {
                    "not valid"
                } else {
                    "valid"
                };
                json!({
                    "index": i + 1,
                    "name": b["name"],
                    "type": b["kind"],
                    "outcome": outcome,
                    "note": body_notes(b).join("; "),
                })
            })
            .collect();
        report["file"] = json!(name);
        report["hidden_bodies"] = json!(hidden);
        report["bounds"] = bounds_value(bounds);
        report["pass"] = json!(checks.iter().all(|c| c["pass"] == true));
        report["checks"] = json!(checks);
        report["items"] = json!(items);
        report["notices"] =
            mitcad_model::notice::to_json(&BodyOutcome::notices(outcomes, &warnings));
        report["warnings"] = json!(warnings);
        report["seconds"] = json!(started.elapsed().as_secs_f64());
        Ok(report)
    }

    /// An assembly's import, or its file listing.
    fn import_par_assembly(&mut self, path: &Path, options: &Options) -> Result<Value, ApiError> {
        let name = file_name(path);
        let started = std::time::Instant::now();
        let failed = |e: String| ApiError(format!("{name}: {e}"));
        let document = mitcad_par::Document::open(path).map_err(failed)?;
        if document.kind != DocKind::Assembly {
            return Err(failed(
                "it holds a component's bodies, not an assembly".to_owned(),
            ));
        }
        let assembly = read_assembly(&document).map_err(failed)?;
        let release = document.release;
        drop(document);
        let folder = folder_of(path);
        let mut import = Import::new(self, options, path);
        if options.list_files {
            import.survey(&assembly, &folder, 0);
            // As the other listings give them: `occurrences` the names of
            // the references that use each file.
            let files: Vec<Value> = import
                .files
                .iter()
                .map(|f| {
                    let mut value = f.value();
                    value["occurrences"] = json!(f.used_by);
                    value
                })
                .collect();
            let missing = import
                .files
                .iter()
                .filter(|f| f.found == Found::Missing)
                .count();
            return Ok(json!({
                "file": name,
                "format": "asm",
                "files": files,
                "missing": missing,
                "warnings": import.warnings,
            }));
        }
        catch_occt_crashes();
        let depth = import.doc.0.undo_depth();
        import.take_notes(&assembly, None);
        if assembly.references.is_empty() {
            import
                .warnings
                .push("the assembly holds no components: nothing to import".to_owned());
        }
        import.place_all(&assembly, ComponentUid::ROOT, &folder, 0);
        whole_import::check().map_err(ApiError)?;
        import.doc.0.merge_undo(depth, &format!("Import {name}"));
        let left_out = ["unread", "without_file", "not_rigid", "not_placed", "cycle"]
            .iter()
            .map(|what| import.counted(what))
            .sum::<usize>();
        let Import {
            files,
            counts,
            placements,
            mut warnings,
            left_out: said,
            boxes_compared,
            boxes_agree,
            ..
        } = import;
        let mut by_outcome: BTreeMap<FileOutcome, usize> = BTreeMap::new();
        for o in files.iter().filter_map(|f| f.outcome) {
            *by_outcome.entry(o).or_default() += 1;
        }
        let of = |outcome: FileOutcome| by_outcome.get(&outcome).copied().unwrap_or(0);
        let (missing, not_read) = (of(FileOutcome::Missing), of(FileOutcome::Failed));
        if boxes_agree < boxes_compared {
            warnings.push(format!(
                "{} of {} components' bodies do not lie within the boxes the assembly stores for them",
                boxes_compared - boxes_agree,
                boxes_compared
            ));
        }
        warnings.extend(said.into_iter().map(ToOwned::to_owned));
        let bodies: Vec<Value> = files
            .iter()
            .flat_map(|f| f.report["bodies"].as_array().into_iter().flatten().cloned())
            .collect();
        let (stored, made, solids, valid) = body_counts(&bodies);
        let pass = missing + not_read + left_out == 0
            && !placements.is_empty()
            && boxes_agree == boxes_compared
            && made == stored
            && valid == solids;
        let imported = of(FileOutcome::Bodies);
        Ok(json!({
            "file": name,
            "format": "asm",
            "release": release,
            "occurrences": counts,
            "placements": placements,
            "files": files.iter().map(FileEntry::value).collect::<Vec<_>>(),
            "parts": {
                "files": files.iter().filter(|f| !f.assembly).count(),
                "imported": imported,
                "missing": missing,
                "failed": not_read,
            },
            "assemblies": files.iter().filter(|f| f.assembly).count(),
            "bodies": {"stored": stored, "built": made, "solids": solids, "valid": valid},
            "boxes": {"compared": boxes_compared, "agree": boxes_agree},
            "pass": pass,
            "notices": mitcad_model::notice::to_json(&FileOutcome::notices(by_outcome, &warnings)),
            "warnings": warnings,
            "seconds": started.elapsed().as_secs_f64(),
        }))
    }

    fn import_par_report(&mut self, path: &str, options: &Options) -> Result<Value, ApiError> {
        let p = Path::new(path);
        let report = if mitcad_par::is_assembly_path(p) {
            self.import_par_assembly(p, options)?
        } else if options.list_files {
            return Err(ApiError(format!(
                "{}: only an assembly links other files",
                file_name(p)
            )));
        } else {
            self.import_par_bodies(p)?
        };
        if let Some(out) = &options.report_path {
            let text = serde_json::to_string_pretty(&report).expect("the report serializes");
            std::fs::write(out, format!("{text}\n"))
                .map_err(|e| ApiError(format!("{out}: {e}")))?;
        }
        Ok(report)
    }

    /// Locate Missing File for a component an assembly's import left empty
    /// (`locate_missing_file` hands these files here): filled from the
    /// chosen file, its mark cleared, as one undo step. The answer as
    /// `locate_missing_file` gives it.
    pub(crate) fn locate_missing_par(
        &mut self,
        component: ComponentUid,
        saved: &str,
        file: &Path,
    ) -> Result<Value, ApiError> {
        let wants_assembly = mitcad_par::is_assembly_path(Path::new(saved_name(saved)));
        let fits = if wants_assembly {
            mitcad_par::is_assembly_path(file)
        } else {
            mitcad_par::is_component_path(file)
        };
        if !fits {
            return Err(ApiError(
                if wants_assembly {
                    "the missing file is an assembly, but the chosen file is not one"
                } else {
                    "the missing file is a component, but the chosen file is not one"
                }
                .to_owned(),
            ));
        }
        let name = self.0.assembly().name(component).to_owned();
        let renamed = !saved_name(saved).eq_ignore_ascii_case(&file_name(file));
        catch_occt_crashes();
        let depth = self.0.undo_depth();
        let (bodies, placed, missing) = match self.fill_missing_par(component, file, wants_assembly)
        {
            Ok(x) => x,
            Err(e) => {
                // Dropped, not left for Redo (mitcad#6663).
                whole_import::take_back(&mut self.0, depth);
                return Err(e);
            }
        };
        self.0
            .merge_undo(depth, &format!("Locate Missing File {name}"));
        Ok(json!({
            "component": component.to_string(),
            "file": file_name(file),
            "renamed": renamed,
            "part": {"bodies": bodies},
            "occurrences": {"placed": placed},
            "missing": missing,
        }))
    }

    /// Fills the empty component: (bodies, occurrences placed, files still
    /// missing).
    fn fill_missing_par(
        &mut self,
        component: ComponentUid,
        file: &Path,
        assembly: bool,
    ) -> Result<(usize, usize, usize), ApiError> {
        let fail = |e: String| ApiError(format!("the chosen file cannot be read: {e}"));
        let result = if assembly {
            let read = open_assembly(file).map_err(fail)?;
            let options = Options::default();
            let mut import = Import::new(self, &options, file);
            import.place_all(&read, component, &folder_of(file), 0);
            whole_import::check().map_err(ApiError)?;
            let missing = import
                .files
                .iter()
                .filter(|f| f.outcome == Some(FileOutcome::Missing))
                .count();
            (0, import.counted("placed"), missing)
        } else {
            let built = build_component(file).map_err(fail)?;
            whole_import::check().map_err(ApiError)?;
            let count = built.built.bodies.len();
            add_bodies(self, file, Some(component), built)?;
            (count, 0, 0)
        };
        self.0.set_component_missing_file(component, None)?;
        Ok(result)
    }

    /// The import on a thread with the assembly import's stack
    /// (sub-assemblies are placed by recursion), guarded as the other
    /// imports are.
    fn import_par_guarded(&mut self, path: &str, options: &Options) -> Result<Value, ApiError> {
        crate::assembly_stack::on_assembly_stack(self, |document| {
            document.without_job(|document| {
                document.guarded_import(|document| document.import_par_report(path, options))
            })
        })
    }

    /// The bridge's `import_par`: the report as JSON, or text.
    pub fn import_par(&mut self, path: &str, json: &str) -> Result<String, ApiError> {
        let json = if json.trim().is_empty() { "{}" } else { json };
        let options: Options = serde_json::from_str(json)
            .map_err(|e| ApiError(format!("invalid import options: {e}")))?;
        let report = self.import_par_guarded(path, &options)?;
        Ok(if options.text {
            summary(&report)
        } else {
            serde_json::to_string_pretty(&report).expect("the report serializes")
        })
    }

    /// `{"cmd": "import_par", "path": ..., ...}`.
    pub fn import_par_command(&mut self, mut command: Value) -> Result<Value, ApiError> {
        let path = command
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| ApiError("import_par needs a \"path\"".to_owned()))?
            .to_owned();
        if let Some(map) = command.as_object_mut() {
            map.remove("cmd");
            map.remove("path");
        }
        let options: Options = serde_json::from_value(command)
            .map_err(|e| ApiError(format!("invalid import options: {e}")))?;
        let report = self.import_par_guarded(&path, &options)?;
        Ok(json!({
            "file": report["file"],
            "format": report["format"],
            "notices": report["notices"],
            "report": report,
        }))
    }
}

/// A body's line of the report as text.
fn body_line(b: &Value) -> String {
    let n = |v: &Value| v.as_u64().unwrap_or(0);
    let colour = b["colour"]
        .as_array()
        .filter(|c| c.len() == 3)
        .map(|c| {
            let x = |i: usize| c[i].as_f64().unwrap_or(0.0);
            format!(", color {}", triple([x(0), x(1), x(2)]))
        })
        .unwrap_or_default();
    let faces = match n(&b["coloured_faces"]) {
        0 => String::new(),
        k => format!(", {k} faces colored"),
    };
    let corner = |v: &Value| {
        let x = |i: usize| v[i].as_f64().unwrap_or(0.0);
        triple([x(0), x(1), x(2)])
    };
    let bounds = if b["bounds"].is_object() {
        format!(
            ", box {} to {}",
            corner(&b["bounds"]["min"]),
            corner(&b["bounds"]["max"])
        )
    } else {
        String::new()
    };
    format!(
        "{}: {} {}, {} faces, volume {:.3} mm³{bounds}{colour}{faces}{}\n",
        b["name"].as_str().unwrap_or_default(),
        if b["valid"] == true {
            "valid"
        } else {
            "not valid"
        },
        b["kind"].as_str().unwrap_or_default(),
        n(&b["faces"]),
        b["volume"].as_f64().unwrap_or(0.0),
        b["error"]
            .as_str()
            .map(|e| format!(" ({e})"))
            .unwrap_or_default(),
    )
}

/// The import report as text.
fn summary(report: &Value) -> String {
    let n = |v: &Value| v.as_u64().unwrap_or(0);
    let text_of = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let release = |v: &Value| {
        v.as_u64()
            .map_or_else(|| "unknown".to_owned(), |v| v.to_string())
    };
    let mut text = String::new();
    if report["format"] == "asm" {
        let p = &report["parts"];
        let o = &report["occurrences"];
        text.push_str(&format!(
            "Imported {} (version {}): {} component files ({} imported, {} missing, {} failed), {} sub-assemblies, {} occurrences placed ({} hidden), {} suppressed\n",
            text_of(&report["file"]),
            release(&report["release"]),
            n(&p["files"]),
            n(&p["imported"]),
            n(&p["missing"]),
            n(&p["failed"]),
            n(&report["assemblies"]),
            n(&o["placed"]),
            n(&o["hidden"]),
            n(&o["suppressed"]),
        ));
        for f in report["files"].as_array().into_iter().flatten() {
            text.push_str(&format!(
                "  {}: {} ({})\n",
                text_of(&f["name"]),
                f["outcome"].as_str().unwrap_or("not placed"),
                text_of(&f["found"]),
            ));
            for b in f["report"]["bodies"].as_array().into_iter().flatten() {
                text.push_str(&format!("    {}", body_line(b)));
            }
        }
        for o in report["placements"].as_array().into_iter().flatten() {
            let row = |i: usize, j: usize| o["rows"][i][j].as_f64().unwrap_or(0.0);
            text.push_str(&format!(
                "  occurrence of {} at {} mm, x axis {}, z axis {}{}\n",
                text_of(&o["name"]),
                triple([row(0, 3), row(1, 3), row(2, 3)]),
                triple([row(0, 0), row(1, 0), row(2, 0)]),
                triple([row(0, 2), row(1, 2), row(2, 2)]),
                if o["hidden"] == true { ", hidden" } else { "" },
            ));
        }
        text.push_str(&format!(
            "  boxes: {} of {} components within their stored boxes\n",
            n(&report["boxes"]["agree"]),
            n(&report["boxes"]["compared"])
        ));
    } else {
        let bodies = report["bodies"].as_array().cloned().unwrap_or_default();
        text.push_str(&format!(
            "Imported {} (version {}): {} bodies ({} hidden){}\n",
            text_of(&report["file"]),
            release(&report["release"]),
            bodies.len(),
            n(&report["hidden_bodies"]),
            report["material"]
                .as_str()
                .map(|m| format!(", material {m}"))
                .unwrap_or_default(),
        ));
        for b in &bodies {
            text.push_str(&format!("  {}", body_line(b)));
        }
        for c in report["checks"].as_array().into_iter().flatten() {
            text.push_str(&format!(
                "  check {}: {} ({})\n",
                text_of(&c["name"]),
                if c["pass"] == true { "pass" } else { "FAIL" },
                c["found"]
            ));
        }
    }
    for w in report["warnings"].as_array().into_iter().flatten() {
        text.push_str(&format!("  warning: {}\n", text_of(w)));
    }
    text.push_str(if report["pass"] == true {
        "pass\n"
    } else {
        "FAIL\n"
    });
    text
}

/// The text form of an `import_par` report given as JSON.
pub fn par_report_text(json: &str) -> String {
    serde_json::from_str::<Value>(json)
        .map_or_else(|e| format!("not a report: {e}\n"), |v| summary(&v))
}

/// Whether an `import_par` report given as JSON passes its checks.
pub fn par_report_passes(json: &str) -> bool {
    serde_json::from_str::<Value>(json).is_ok_and(|v| v["pass"] == true)
}

/// Writes the import's test files into `dir` (tests), all of our own:
///
/// - `Block.par`: a 10 mm cube named `BlockBody`, green, its +x face blue
///   (and its +z face red, a colour of the kernel's own), of steel.
/// - `Folded.psm`: a 20 mm cube named `FoldedBody`, and its flat pattern.
/// - `Changed.par`: a partition of a 20 mm cube with changes that lead back
///   from it, and a hidden construction surface 30 mm wide.
/// - `Later.par`: the same with changes made after the partition.
/// - `Damaged.par` (its bodies cut short), `Cut.par` (the file cut short),
///   `Newer.par` (a release and a form the reader does not know).
/// - `Top.asm`: `Block.par` twice (once named `Second`, hidden, a quarter
///   turn about z at (100, 200, 300)) and once suppressed, `Folded.psm`
///   50 mm up, `Units/Unit.asm` 40 mm along y, and `Gone.par`, which is not
///   there; it says it has relationships.
/// - `Units/Unit.asm`: `Plate.par` (an 8 mm cube beside it) 30 mm along x,
///   and `Unit.asm` itself.
/// - `Whole.asm`: `Block.par` at the origin and 100 mm along x: nothing of
///   it is missing.
/// - `Family.asm`: a family of assemblies; `Source.asm`: a text file.
pub fn par_write_test_files(dir: &str) -> Result<(), String> {
    use mitcad_par::write::{self, Kind, ListedBody, Placed};
    use mitcad_xt::testdata::{cube_with_attributes, square_with_attributes};
    use mitcad_xt::write::Writer as XtWriter;
    const GREEN: u32 = 0x8000_0010;
    const BLUE: u32 = 0x8000_0011;
    const PLAIN: u32 = 0x8000_0027;
    const HELPER: u32 = 0x8000_0020;
    let dir = Path::new(dir);
    std::fs::create_dir_all(dir.join("Units")).map_err(|e| format!("{}: {e}", dir.display()))?;
    let put = |name: &str, bytes: Vec<u8>| {
        std::fs::write(dir.join(name), bytes).map_err(|e| format!("{name}: {e}"))
    };
    let stream = |name: &str| format!("{}/{name}", write::KERNEL);
    let listed = |number: u32, name: &'static str| ListedBody {
        number,
        name,
        shown: true,
        construction: false,
    };
    let with_styles = |w: &mut _| {
        write::styles(
            w,
            &[
                (GREEN, "Green", [0.0, 0.75, 0.25], 0.0),
                (BLUE, "Blue", [0.0, 0.0, 1.0], 0.0),
                (PLAIN, "Plain", [0.5, 0.5, 0.5], 0.0),
                (HELPER, "Helper", [0.25, 0.5, 0.75], 0.0),
            ],
            PLAIN,
            HELPER,
        );
    };
    let cube = |size: f64, partition: bool, number: u32, role: u32| {
        let body = write::body_attributes(number, role, None);
        cube_with_attributes(size, partition, &body, &[])
    };

    let mut w = write::tested(Kind::Component);
    let block = cube_with_attributes(
        0.01,
        false,
        &write::body_attributes(3, 86, Some(GREEN)),
        &[write::style_attribute(BLUE)],
    );
    w.stream(&stream("STREAM0.X_B"), &block);
    w.stream(
        "PartsLiteData",
        &write::body_list(&[listed(3, "BlockBody")]),
    );
    with_styles(&mut w);
    write::material(&mut w, "Steel");
    put("Block.par", w.finish())?;

    let mut w = write::tested(Kind::SheetMetal);
    w.stream(&stream("STREAM0.X_B"), &cube(0.02, false, 1, 86));
    w.stream(&stream("STREAM0FLAT1.P_B"), &cube(0.03, true, 2, 87));
    w.stream(
        "PartsLiteData",
        &write::body_list(&[listed(1, "FoldedBody")]),
    );
    put("Folded.psm", w.finish())?;

    for (name, leads_back) in [("Changed.par", true), ("Later.par", false)] {
        let mut w = write::tested(Kind::Component);
        w.stream(&stream("STREAM0.P_B"), &cube(0.02, true, 1, 86));
        w.stream(&stream("STREAM0.D_B"), &XtWriter::deltas(leads_back));
        w.stream(
            &stream("CNSTRCT0.P_B"),
            &square_with_attributes(0.03, &write::body_attributes(2, 96, None)),
        );
        let helper = ListedBody {
            shown: false,
            construction: true,
            ..listed(2, "HelperSurface")
        };
        w.stream(
            "PartsLiteData",
            &write::body_list(&[listed(1, "ChangedBody"), helper]),
        );
        with_styles(&mut w);
        put(name, w.finish())?;
    }

    let mut w = write::tested(Kind::Component);
    w.stream(&stream("STREAM0.X_B"), &block[..block.len() / 2]);
    put("Damaged.par", w.finish())?;
    let mut w = write::tested(Kind::Component);
    w.stream(&stream("STREAM0.X_B"), &block);
    let whole = w.finish();
    put("Cut.par", whole[..whole.len() / 2].to_vec())?;
    let mut w = write::document(Kind::Component, mitcad_par::TESTED_RELEASE + 6);
    w.stream(&stream("STREAM0.X_B"), b"bodies in a form of its own");
    put("Newer.par", w.finish())?;

    let at = |file: usize, x: f64, y: f64, z: f64, size: f64| Placed {
        file,
        name: None,
        rows: [[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, y], [0.0, 0.0, 1.0, z]],
        hidden: false,
        suppressed: false,
        bounds: [0.0, 0.0, 0.0, size, size, size],
    };
    let turned = Placed {
        name: Some("Second"),
        rows: [
            [0.0, -1.0, 0.0, 0.1],
            [1.0, 0.0, 0.0, 0.2],
            [0.0, 0.0, 1.0, 0.3],
        ],
        hidden: true,
        ..at(0, 0.0, 0.0, 0.0, 0.01)
    };
    let left_out = Placed {
        suppressed: true,
        ..at(0, 0.0, 0.0, 0.0, 0.01)
    };
    let top = [
        at(0, 0.0, 0.0, 0.0, 0.01),
        turned,
        left_out,
        at(1, 0.0, 0.0, 0.05, 0.02),
        at(2, 0.0, 0.04, 0.0, 0.05),
        at(3, 0.0, 0.0, 0.0, 0.01),
    ];
    let files = ["Block.par", "Folded.psm", "Units\\Unit.asm", "Gone.par"];
    put("Top.asm", write::assembly(&files, &top, 4, true).finish())?;
    let mut w = write::tested(Kind::Component);
    w.stream(&stream("STREAM0.X_B"), &cube(0.008, false, 1, 86));
    put("Units/Plate.par", w.finish())?;
    let unit = [at(0, 0.03, 0.0, 0.0, 0.008), at(1, 0.0, 0.0, 0.0, 0.05)];
    put(
        "Units/Unit.asm",
        write::assembly(&["Plate.par", "Unit.asm"], &unit, 0, true).finish(),
    )?;
    let whole = [at(0, 0.0, 0.0, 0.0, 0.01), at(0, 0.1, 0.0, 0.0, 0.01)];
    put(
        "Whole.asm",
        write::assembly(&["Block.par"], &whole, 0, false).finish(),
    )?;
    put("Family.asm", write::tested(Kind::AssemblyFamily).finish())?;
    put("Source.asm", b"; an assembler source\n".repeat(40))?;
    Ok(())
}
