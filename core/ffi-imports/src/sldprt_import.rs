// SPDX-License-Identifier: MIT
//! The `.sldprt` and `.sldasm` import (mitcad#2929): geometry and
//! assembly structure, no feature history yet (mitcad#2930).
//!
//! - A part comes in as one base feature: the bodies its configuration
//!   keeps (the active one, or `configuration`), read from their XT data
//!   (`mitcad_sldprt`, `mitcad_xt`) and built by OCCT as the other
//!   readers' bodies are (`build_brep_body_walked`), with the colours the file
//!   gives them and their faces.
//! - An assembly's components come from its instance tree: each part file
//!   in each configuration is a component of its own (imported once, its
//!   bodies a base feature), each sub-assembly a component whose
//!   occurrences are placed in it; each reference is an occurrence with
//!   the file's placement (metres become mm). Suppressed references are
//!   left out, hidden ones hidden.
//! - Referenced files are taken from a file chosen for them (`files`),
//!   else where the assembly saved them, else relative to it as they were
//!   when it was saved (also in a folder beside its own), else beside it,
//!   else by the saved path's last folders under its folder, else by name
//!   in the top assembly's folder tree, then in the `search_paths` folders
//!   (`mitcad_import::file_search`, the `.iam` import's search too,
//!   mitcad#6464): of several files with the name the one whose path ends
//!   most like the saved one, with a warning; a file
//!   not found is an empty component marked with its saved path (the
//!   report names it; Locate Missing File or importing again with `files`
//!   fills it). `list_files` lists the files and how each is found,
//!   importing nothing.
//! - An assembly's mates become joints after the components are placed
//!   (`mitcad_import_sldprt::mates`, mitcad#2930): one per pair of mated components, of
//!   the kind their mates leave free, holding at the stored placements.
//! - The checks: every body built and valid; each built body's box holds
//!   its own geometry (its vertices and points along its edges); in an
//!   assembly, each part's bodies lie within the box the assembly stores
//!   for that part.
//!
//! The `import_sldprt` document command and `mitcad-cli import-sldprt`.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Value, json};

use mitcad_import::file_search::{FolderSearch, most_alike, normalized, relative_place};
use mitcad_import::outcomes::{BodyOutcome, FileOutcome};
use mitcad_import::whole_import;
use mitcad_model::exchange::FaceColor;
use mitcad_model::{BaseInput, ComponentUid, ImportBody, Kernel, Transform};
use mitcad_model_api::ApiError;
use mitcad_sldprt::{AssemblyFile, DocKind, InstanceTree, PartFile};

use crate::Document;
use crate::brep_import::{Source, neutral_to_ffi};
use crate::kernel::abandon::abandonable;
use crate::kernel::exchange::ffi::{
    BodyWalks, body_walks, build_brep_body_walked, catch_occt_crashes,
};
use crate::kernel::shape::ffi::new_shape_list;
use crate::kernel::{OcctKernel, Shape};

use cxx::SharedPtr;

/// The options of `import_sldprt` (JSON).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    /// A readable report instead of JSON.
    #[serde(default)]
    text: bool,
    /// Also write the JSON report to this file.
    #[serde(default)]
    report_path: Option<String>,
    /// A part's configuration by name or number; the active one when not
    /// given (an assembly's parts come in the configurations it uses).
    #[serde(default)]
    configuration: Option<String>,
    /// More folders searched by name, with their subfolders, for the
    /// referenced files that are not where the assembly saved them, after
    /// the assembly's own folder tree.
    #[serde(default, alias = "search")]
    search_paths: Vec<String>,
    /// Files chosen for referenced files: the saved path as the assembly
    /// stores it (either separator, any case), or its file name alone, to
    /// the file to use.
    #[serde(default)]
    files: BTreeMap<String, String>,
    /// Only list the referenced files and how each is found: nothing is
    /// imported.
    #[serde(default)]
    list_files: bool,
    /// A part's stored bodies only, without replaying its feature history
    /// (mitcad#2930).
    #[serde(default)]
    no_history: bool,
    /// Preserve parametric history (mitcad#7372): a part's features that
    /// do not build stay with their definitions, those not translated as
    /// placeholders, and no stored body takes their place. Without effect
    /// with `no_history`, and on an assembly's parts, whose histories are
    /// not read.
    #[serde(default)]
    preserve_history: bool,
}

/// How deep sub-assemblies are followed.
const MAX_DEPTH: usize = 32;
/// A box holds another when it reaches past it by at most this share of
/// its diagonal, at least [`MIN_TOLERANCE`] mm.
const BOX_TOLERANCE: f64 = 0.01;
const MIN_TOLERANCE: f64 = 0.05;

pub(crate) fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

pub(crate) fn stem(path: &Path) -> String {
    path.file_stem()
        .map_or_else(|| file_name(path), |n| n.to_string_lossy().into_owned())
}

pub(crate) type Bounds = ([f64; 3], [f64; 3]);

pub(crate) fn union(a: Option<Bounds>, b: Bounds) -> Bounds {
    match a {
        None => b,
        Some((lo, hi)) => (
            std::array::from_fn(|k| lo[k].min(b.0[k])),
            std::array::from_fn(|k| hi[k].max(b.1[k])),
        ),
    }
}

/// Whether `outer` holds `inner` within the tolerance of `outer`'s size.
pub(crate) fn holds(outer: Bounds, inner: Bounds) -> bool {
    let diagonal = (0..3)
        .map(|k| (outer.1[k] - outer.0[k]).powi(2))
        .sum::<f64>()
        .sqrt();
    let tol = (BOX_TOLERANCE * diagonal).max(MIN_TOLERANCE);
    (0..3).all(|k| inner.0[k] >= outer.0[k] - tol && inner.1[k] <= outer.1[k] + tol)
}

pub(crate) fn bounds_value(b: Option<Bounds>) -> Value {
    b.map_or(Value::Null, |(lo, hi)| json!({"min": lo, "max": hi}))
}

/// How many times each kind occurs.
fn kind_counts<'k>(kinds: impl Iterator<Item = &'k str>) -> BTreeMap<&'k str, usize> {
    let mut counts = BTreeMap::new();
    for k in kinds {
        *counts.entry(k).or_default() += 1;
    }
    counts
}

/// A line of the import's trace (`MITCAD_IMPORT_TRACE`, standard error),
/// with the seconds since the import's first trace, on the same clock as
/// the feature history's replay (mitcad#5048: where a part's time goes, the
/// stored bodies' build, the replay or the report, read from one trace).
pub(crate) fn trace(what: &str) {
    if mitcad_import::tracing() {
        eprintln!("import: [{:.2}] {what}", mitcad_import::trace_clock());
    }
}

/// A part's configuration built.
struct BuiltPart {
    configuration: Option<String>,
    bodies: Vec<ImportBody<SharedPtr<Shape>>>,
    /// The built bodies' box (mm).
    bounds: Option<Bounds>,
    /// The built solid bodies' box (mm), none without solids: the box an
    /// assembly stores for a part holds its solids, not its surface bodies
    /// (mitcad#2929: three parts whose sheets reach up to 336 mm past the
    /// stored box, their solids within it).
    solid_bounds: Option<Bounds>,
    report: Value,
    outcomes: BTreeMap<BodyOutcome, usize>,
    warnings: Vec<String>,
    /// The built bodies' stored faces with ids, for the mates' face
    /// records (mitcad#2930).
    probes: Vec<mitcad_import_sldprt::mates::StoredProbe>,
    /// The bodies as read, for the feature history's stored faces (read
    /// once: a large partition takes long to convert, mitcad#2930).
    read: mitcad_sldprt::PartBodies,
    /// The bodies' walks, for the body its history starts from (mostly the
    /// same faces; mitcad#6072).
    walks: SharedPtr<BodyWalks>,
}

/// The most common colour of a body's faces, when every face has one.
fn common_colour(colours: &[Option<[f64; 3]>]) -> Option<[f64; 3]> {
    let mut counts: Vec<([f64; 3], usize)> = Vec::new();
    for c in colours {
        let c = (*c)?;
        match counts.iter_mut().find(|(k, _)| *k == c) {
            Some((_, n)) => *n += 1,
            None => counts.push((c, 1)),
        }
    }
    counts.into_iter().max_by_key(|(_, n)| *n).map(|(c, _)| c)
}

/// Reads and builds a part's bodies in a configuration (by name or
/// number; the active one when None or not found).
fn build_part(path: &Path, configuration: Option<&str>) -> Result<BuiltPart, String> {
    build_part_in(path, configuration, None)
}

/// [`build_part`], the configuration also known by its number (an
/// assembly stores both; older parts name theirs by number only).
fn build_part_in(
    path: &Path,
    configuration: Option<&str>,
    number: Option<u32>,
) -> Result<BuiltPart, String> {
    let part = PartFile::open(path).map_err(|e| e.to_string())?;
    let mut warnings = Vec::new();
    let chosen = match configuration {
        Some(c) => part
            .configuration(c)
            .or_else(|| number.and_then(|id| part.configurations.iter().find(|x| x.id == id)))
            .or_else(|| {
                warnings.push(format!(
                    "the part has no configuration \"{c}\": its active one is taken"
                ));
                part.active()
            }),
        None => part.active(),
    };
    let Some(chosen) = chosen.cloned() else {
        return Err("the part keeps no configuration".into());
    };
    trace(&format!(
        "{}: reading configuration {}",
        file_name(path),
        chosen.name
    ));
    let read = part.bodies(chosen.id, &mitcad_xt::Options::default());
    trace(&format!(
        "{}: {} bodies read",
        file_name(path),
        read.bodies.len()
    ));
    // Why a stored body did not read; that the part keeps no bodies only
    // when it really stores none (mitcad#4887).
    warnings.extend(read.warnings(part.configurations.len() > 1));
    let source_name = format!("configuration {}", chosen.name);
    let schema = read
        .transmits
        .first()
        .map(|t| t.schema.clone())
        .unwrap_or_default();
    let source = Source {
        document: "",
        blob: &source_name,
        asm_version: &schema,
        history: false,
        history_step: 0,
    };
    let names = numbered_names(&stem(path), read.bodies.len());
    let BuiltBodies {
        bodies,
        values,
        outcomes,
        warnings: build_warnings,
        bounds,
        solid_bounds,
        probes,
        walks,
    } = build_xt_bodies(&source, &read.bodies, &names);
    warnings.extend(build_warnings);
    let report = json!({
        "container": part.container.kind.name(),
        "version": part.container.version(),
        "configurations": part.configurations.iter().map(|c| json!({"name": c.name, "id": c.id, "active": c.active})).collect::<Vec<_>>(),
        "configuration": chosen.name,
        "source": read.source.name(),
        "transmits": read.transmits.iter().map(|t| json!({
            "stream": t.stream, "modeller_version": t.modeller_version, "schema": t.schema,
            "nodes": t.nodes, "bodies": t.bodies,
        })).collect::<Vec<_>>(),
        "bodies": values,
    });
    Ok(BuiltPart {
        configuration: Some(chosen.name),
        bodies,
        bounds,
        solid_bounds,
        report,
        outcomes,
        warnings,
        probes,
        read,
        walks,
    })
}

/// A file's stem as its bodies' names: the stem alone for one body, else
/// numbered (`<stem> 1`, `<stem> 2`, …).
pub(crate) fn numbered_names(stem: &str, count: usize) -> Vec<String> {
    (0..count)
        .map(|i| {
            if count == 1 {
                stem.to_owned()
            } else {
                format!("{stem} {}", i + 1)
            }
        })
        .collect()
}

/// Bodies read from XT data, built (the `.sldprt` and the XT imports).
pub(crate) struct BuiltBodies {
    /// The bodies built, with their names and colours.
    pub bodies: Vec<ImportBody<SharedPtr<Shape>>>,
    /// Each read body's report row (built or not).
    pub values: Vec<Value>,
    pub outcomes: BTreeMap<BodyOutcome, usize>,
    /// A body whose build was given up, in words.
    pub warnings: Vec<String>,
    /// The built bodies' box (mm).
    pub bounds: Option<Bounds>,
    /// The built solid bodies' box (mm).
    pub solid_bounds: Option<Bounds>,
    /// The built bodies' stored faces with ids (the mates' face records).
    pub probes: Vec<mitcad_import_sldprt::mates::StoredProbe>,
    /// What the builds gave the edges of the free-form faces, for the
    /// builds of the part's other bodies (mitcad#6072).
    pub walks: SharedPtr<BodyWalks>,
}

/// Builds XT bodies with OCCT, each named by `names` (by position): each
/// body's build on a thread of its own under the kernel's time limit, the
/// built body checked (solid and valid, its box holding its own geometry),
/// its colour and its faces' colours taken; a report row for every body.
pub(crate) fn build_xt_bodies(
    source: &Source,
    read: &[mitcad_xt::XtBody],
    names: &[String],
) -> BuiltBodies {
    let mut bodies = Vec::new();
    let mut probes = Vec::new();
    let mut values = Vec::new();
    let mut warnings = Vec::new();
    let mut outcomes: BTreeMap<BodyOutcome, usize> = BTreeMap::new();
    let mut bounds = None;
    let mut solid_bounds = None;
    let total = read.len();
    let walks = body_walks();
    for (i, xb) in read.iter().enumerate() {
        // (Stopped by the memory guard: the import is taken back.)
        if whole_import::stopped() {
            break;
        }
        let data = neutral_to_ffi(
            source,
            xb.node,
            true,
            &xb.body,
            &xb.issues,
            xb.skipped_faces,
        );
        trace(&format!(
            "body {} of {total}: building {} faces",
            i + 1,
            xb.body.faces.len()
        ));
        let name = names
            .get(i)
            .cloned()
            .unwrap_or_else(|| format!("Body {}", i + 1));
        // The build on a thread of its own, given up after the kernel's
        // time limit (a body whose build does not return must not hold the
        // import).
        let known = walks.clone();
        let built = abandonable(move || {
            let mut list = new_shape_list();
            let r = build_brep_body_walked(&data, &known, list.pin_mut());
            let shape = (r.built && r.faces > 0).then(|| list.at(list.size() - 1));
            Ok((r, shape))
        });
        trace(&format!("body {} of {total}: built", i + 1));
        let (r, shape) = match built {
            Ok(x) => x,
            Err(e) => {
                values.push(json!({
                    "name": name,
                    "kind": xb.kind.name(),
                    "built": false,
                    "stored_faces": xb.body.faces.len(),
                    "issues": xb.issues,
                    "error": e.to_string(),
                }));
                *outcomes.entry(BodyOutcome::NotBuilt).or_default() += 1;
                warnings.push(format!("{name}: {e}"));
                continue;
            }
        };
        let mut value = json!({
            "name": name,
            "kind": xb.kind.name(),
            "built": r.built && r.faces > 0,
            "solid": r.solid,
            "valid": r.valid,
            "volume": r.volume,
            "faces": r.faces,
            "stored_faces": xb.body.faces.len(),
            "skipped_faces": xb.skipped_faces,
            "unknown_edges": xb.unknown_edges,
            "issues": xb.issues,
            // What the builder rejected and OCCT's checker found (the
            // first 20).
            "builder_messages": r.messages.iter().take(20).map(ToString::to_string).collect::<Vec<_>>(),
            // All of them, so that a list cut at 20 is not read as all.
            "builder_message_count": r.messages.len(),
            // Where its build went (each step's seconds, the edges healing
            // projected), so that a slow body names its slow step in every
            // run, a check's too (mitcad#4954).
            "build_steps": r.build_steps.to_string(),
            // The stored geometry's kinds, by count.
            "surfaces": kind_counts(xb.body.faces.iter().map(|f| xb.body.surfaces[f.surface].kind())),
            "curves": kind_counts(xb.body.edges.iter().map(|e| xb.body.curves[e.curve].kind())),
            "geometry_bounds": bounds_value(xb.geometry_box),
            // The stored body's own consistency (before OCCT): edges of
            // one face only, loops not closed, vertices off their curves
            // or surfaces (mm).
            "stored_check": {
                "free_edges": xb.check.free_edges,
                "unpaired_coedges": xb.check.unpaired_coedges,
                "open_loops": xb.check.open_loops,
                "vertex_mismatches": xb.check.vertex_mismatches,
                "max_vertex_gap": xb.check.max_vertex_gap,
                "off_surface_vertices": xb.check.off_surface_vertices,
                "max_surface_gap": xb.check.max_surface_gap,
                "messages": xb.check.messages.iter().take(10).collect::<Vec<_>>(),
            },
        });
        if !r.built || r.faces == 0 {
            value["error"] = json!(if r.built {
                "none of its faces could be built".to_owned()
            } else {
                r.error.to_string()
            });
            *outcomes.entry(BodyOutcome::NotBuilt).or_default() += 1;
            values.push(value);
            continue;
        }
        let Some(shape) = shape else {
            continue;
        };
        let built_box = OcctKernel
            .bounding_box(&shape)
            .ok()
            .flatten()
            .map(|b| (b.min, b.max));
        if let Some(b) = built_box {
            bounds = Some(union(bounds, b));
            if xb.kind == mitcad_xt::BodyKind::Solid {
                solid_bounds = Some(union(solid_bounds, b));
            }
        }
        let holds_own = match (built_box, xb.geometry_box) {
            (Some(b), Some(g)) => Some(holds(b, g)),
            _ => None,
        };
        value["bounds"] = bounds_value(built_box);
        value["box_holds_geometry"] = json!(holds_own);
        let outcome = if xb.kind == mitcad_xt::BodyKind::Solid && !(r.solid && r.valid) {
            BodyOutcome::NotValid
        } else {
            BodyOutcome::Imported
        };
        *outcomes.entry(outcome).or_default() += 1;
        // The body's colour, and its faces of other colours where the
        // built faces are the stored ones.
        let colour = xb.colour.or_else(|| common_colour(&xb.face_colours));
        let face_colors = if usize::try_from(r.faces).ok() == Some(xb.body.faces.len())
            && xb.skipped_faces == 0
        {
            xb.face_colours
                .iter()
                .enumerate()
                .filter_map(|(face, c)| {
                    (*c).filter(|c| Some(*c) != colour)
                        .map(|color| FaceColor { face, color })
                })
                .collect()
        } else {
            Vec::new()
        };
        // The colours it came in with (mitcad#5979): the body's, and how
        // many faces have one of their own.
        value["colour"] = json!(colour);
        value["coloured_faces"] = json!(face_colors.len());
        values.push(value);
        probes.extend(mitcad_import_sldprt::mates::probes(&xb.body, &xb.face_ids));
        bodies.push(ImportBody {
            name: Some(name),
            color: colour,
            shape,
            face_colors,
        });
    }
    BuiltBodies {
        bodies,
        values,
        outcomes,
        warnings,
        bounds,
        solid_bounds,
        probes,
        walks,
    }
}

/// How a referenced file was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Found {
    Chosen,
    Saved,
    Beside,
    Relative,
    Folder,
    Search,
    Missing,
}

impl Found {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Found::Chosen => "chosen",
            Found::Saved => "saved",
            Found::Beside => "beside",
            Found::Relative => "relative",
            Found::Folder => "folder",
            Found::Search => "search",
            Found::Missing => "missing",
        }
    }

    pub(crate) fn text(self) -> &'static str {
        match self {
            Found::Chosen => "the file chosen for it",
            Found::Saved => "where the assembly saved it",
            Found::Beside => "beside the assembly",
            Found::Relative => "where it was relative to the assembly",
            Found::Folder => "by name in the assembly's folders",
            Found::Search => "by name in a folder searched",
            Found::Missing => "not found",
        }
    }
}

/// A referenced file.
struct FileEntry {
    /// The saved path as the assembly stores it.
    saved: String,
    kind: DocKind,
    found: Found,
    path: Option<PathBuf>,
    outcome: Option<FileOutcome>,
    occurrences: usize,
    /// The names of the references that use it (listing only).
    used_by: Vec<String>,
    /// Its components by configuration.
    components: BTreeMap<String, ComponentUid>,
    /// Its parts' reports by configuration.
    reports: BTreeMap<String, Value>,
    error: Option<String>,
}

/// The last part of a saved path (either separator).
pub(crate) fn saved_name(saved: &str) -> &str {
    saved.rsplit(['\\', '/']).next().unwrap_or(saved)
}

/// The parts of a saved path, without its drive.
fn saved_parts(saved: &str) -> Vec<&str> {
    saved
        .split(['\\', '/'])
        .filter(|p| !p.is_empty() && !p.ends_with(':'))
        .collect()
}

/// The search by name of the assembly at `top`: its folder tree, then
/// `folders`, for files with the given endings.
pub(crate) fn folder_search(
    top: &Path,
    folders: &[String],
    endings: &'static [&'static str],
) -> FolderSearch {
    let own = top.parent().map(Path::to_path_buf).unwrap_or_default();
    let roots = std::iter::once(own)
        .chain(
            folders
                .iter()
                .filter(|f| !f.trim().is_empty())
                .map(PathBuf::from),
        )
        .collect();
    FolderSearch::new(roots, endings)
}

/// The endings of the files a `.sldasm` assembly references.
const ENDINGS: &[&str] = &["sldprt", "sldasm"];

/// A file in a folder by name, without case.
fn in_folder(dir: &Path, name: &str) -> Option<PathBuf> {
    let exact = dir.join(name);
    if exact.is_file() {
        return Some(exact);
    }
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
        })
}

/// A path without the steps up in it, where that is the same file (a step
/// up out of a folder link leads elsewhere).
pub(crate) fn tidy(path: PathBuf) -> PathBuf {
    let plain = normalized(&path);
    match (plain.canonicalize(), path.canonicalize()) {
        (Ok(a), Ok(b)) if a == b => plain,
        _ => path,
    }
}

/// Finds a file an assembly references by the path it was saved with (the
/// `.sldasm` and the `.asm` import): one chosen for it in `files`, else
/// where it was saved, else relative to the assembly as both were saved
/// (`assembly_saved`; the assembly is opened from `assembly_dir`), else
/// beside it, else by the saved path's last folders, else by name
/// (`search`), of several the most alike, with a warning.
pub(crate) fn find_saved(
    saved: &str,
    assembly_saved: &str,
    assembly_dir: &Path,
    files: &BTreeMap<String, String>,
    search: &mut FolderSearch,
    warnings: &mut Vec<String>,
) -> (Found, Option<PathBuf>) {
    let name = saved_name(saved);
    let norm = |s: &str| s.replace('\\', "/").to_lowercase();
    for (key, chosen) in files {
        if norm(key) == norm(saved) || key.eq_ignore_ascii_case(name) {
            let p = PathBuf::from(chosen);
            if p.is_file() {
                return (Found::Chosen, Some(p));
            }
        }
    }
    let as_saved = PathBuf::from(saved);
    if as_saved.is_absolute() && as_saved.is_file() {
        return (Found::Saved, Some(as_saved));
    }
    // Relative to the assembly as both were saved, also in a folder
    // beside the assembly's own (mitcad#6464).
    if let Some(place) = relative_place(saved, assembly_saved, assembly_dir)
        && let Some(folder) = place.parent()
        && let Some(p) = in_folder(folder, name)
    {
        let found = if folder == assembly_dir {
            Found::Beside
        } else {
            Found::Relative
        };
        return (found, Some(p));
    }
    if let Some(p) = in_folder(assembly_dir, name) {
        return (Found::Beside, Some(p));
    }
    // The saved path's last folders under the assembly's folder, the
    // most of them first.
    let parts = saved_parts(saved);
    for k in (2..=4.min(parts.len())).rev() {
        let mut p = assembly_dir.to_path_buf();
        for part in &parts[parts.len() - k..parts.len() - 1] {
            p.push(part);
        }
        if let Some(found) = in_folder(&p, name) {
            return (Found::Relative, Some(found));
        }
    }
    // By name in the top assembly's folder tree, then in the folders
    // searched: which of several files is meant is a guess, so it is
    // said (mitcad#6464).
    let named = search.named(name);
    let Some((root, paths)) = named.first() else {
        return (Found::Missing, None);
    };
    if paths.len() > 1 {
        warnings.push(format!(
            "{name}: several files in the folders searched have this name; the one whose folders are most like the saved path was taken"
        ));
    }
    let found = if *root == 0 {
        Found::Folder
    } else {
        Found::Search
    };
    (found, most_alike(saved, paths).cloned())
}

struct Import<'a> {
    doc: &'a mut Document,
    /// The references placed, for the mates (mitcad#2930).
    placed: Vec<mitcad_import_sldprt::mates::Placed>,
    /// Sub-assembly components to map the mates of: the component, its
    /// file, its configuration's id and its model's name.
    sub_assemblies: Vec<(ComponentUid, usize, u32, String)>,
    /// Each part component's stored faces with ids (the mates' frames on
    /// faces).
    part_faces: HashMap<ComponentUid, Vec<mitcad_import_sldprt::mates::StoredProbe>>,
    /// The references the file suppresses (a mate's side may be on one).
    left: Vec<mitcad_import_sldprt::mates::Left>,
    options: &'a Options,
    top: PathBuf,
    files: Vec<FileEntry>,
    /// The top assembly's saved path.
    top_saved: String,
    /// The folders searched by name: the top assembly's folder tree, then
    /// `search_paths`.
    search: FolderSearch,
    counts: BTreeMap<&'static str, usize>,
    warnings: Vec<String>,
    boxes_compared: usize,
    boxes_agree: usize,
}

impl Import<'_> {
    fn count(&mut self, what: &'static str) {
        *self.counts.entry(what).or_default() += 1;
    }

    /// Finds a referenced file, the assembly it is referenced from saved
    /// as `assembly_saved` and opened from `assembly_dir`.
    fn resolve(
        &mut self,
        saved: &str,
        assembly_saved: &str,
        assembly_dir: &Path,
    ) -> (Found, Option<PathBuf>) {
        find_saved(
            saved,
            assembly_saved,
            assembly_dir,
            &self.options.files,
            &mut self.search,
            &mut self.warnings,
        )
    }

    /// The entry of a referenced file, made on its first reference.
    fn entry(
        &mut self,
        saved: &str,
        kind: DocKind,
        assembly_saved: &str,
        assembly_dir: &Path,
    ) -> usize {
        let norm = |s: &str| s.replace('\\', "/").to_lowercase();
        if let Some(i) = self
            .files
            .iter()
            .position(|f| norm(&f.saved) == norm(saved))
        {
            return i;
        }
        let (found, path) = self.resolve(saved, assembly_saved, assembly_dir);
        let path = path.map(tidy);
        // The same file found under two saved paths is one entry.
        if let Some(p) = &path
            && let Some(i) = self.files.iter().position(|f| f.path.as_ref() == Some(p))
        {
            return i;
        }
        self.files.push(FileEntry {
            saved: saved.to_owned(),
            kind,
            found,
            path,
            outcome: None,
            occurrences: 0,
            used_by: Vec::new(),
            components: BTreeMap::new(),
            reports: BTreeMap::new(),
            error: None,
        });
        self.files.len() - 1
    }

    /// Surveys the files an assembly model uses, without importing
    /// (`list_files`).
    fn survey(
        &mut self,
        tree: &InstanceTree,
        model: usize,
        assembly_saved: &str,
        assembly_dir: &Path,
        depth: usize,
    ) {
        if depth > MAX_DEPTH {
            return;
        }
        let refs = tree.models[model].references.clone();
        for r in refs.iter().filter(|r| !r.suppressed) {
            let Some(sub) = r.model else { continue };
            let Some(file) = tree.models[sub].file.and_then(|f| tree.files.get(f)) else {
                continue;
            };
            let index = self.entry(&file.path, file.kind, assembly_saved, assembly_dir);
            self.files[index].occurrences += 1;
            // The occurrences that use it, by name (the Missing Files
            // dialog's rows; the first 50).
            if self.files[index].used_by.len() < 50 {
                self.files[index].used_by.push(r.name.clone());
            }
            if file.kind == DocKind::Assembly {
                self.follow(tree, sub, index, depth, None);
            }
        }
    }

    /// The references of a sub-assembly model: those the tree holds, else
    /// its own file's. With `parent` they are placed in it, else surveyed.
    fn follow(
        &mut self,
        tree: &InstanceTree,
        sub: usize,
        index: usize,
        depth: usize,
        parent: Option<ComponentUid>,
    ) {
        if !tree.models[sub].references.is_empty() {
            // A sub-assembly whose own file is not found: its files are
            // looked for from the top assembly.
            let (saved, dir) = match &self.files[index].path {
                Some(path) => (
                    self.files[index].saved.clone(),
                    path.parent().unwrap_or(Path::new(".")).to_path_buf(),
                ),
                None => (
                    self.top_saved.clone(),
                    self.top.parent().unwrap_or(Path::new(".")).to_path_buf(),
                ),
            };
            match parent {
                Some(c) => self.place_all(tree, sub, c, &saved, &dir, depth + 1),
                None => self.survey(tree, sub, &saved, &dir, depth + 1),
            }
            return;
        }
        let Some(path) = self.files[index].path.clone() else {
            return;
        };
        match AssemblyFile::open(&path) {
            Ok(a) => {
                let Some(root) = a.tree.root else { return };
                let saved = a
                    .tree
                    .files
                    .first()
                    .map(|f| f.path.clone())
                    .unwrap_or_default();
                let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
                match parent {
                    Some(c) => self.place_all(&a.tree, root, c, &saved, &dir, depth + 1),
                    None => self.survey(&a.tree, root, &saved, &dir, depth + 1),
                }
            }
            Err(e) => {
                self.files[index].error = Some(e.clone());
                self.warnings
                    .push(format!("a sub-assembly could not be read: {e}"));
            }
        }
    }

    /// Places an assembly model's references in `parent`.
    fn place_all(
        &mut self,
        tree: &InstanceTree,
        model: usize,
        parent: ComponentUid,
        assembly_saved: &str,
        assembly_dir: &Path,
        depth: usize,
    ) {
        if depth > MAX_DEPTH {
            self.warnings
                .push("sub-assemblies nest too deep: the deepest are left out".into());
            return;
        }
        let refs = tree.models[model].references.clone();
        for r in &refs {
            if whole_import::stopped() {
                return;
            }
            if r.suppressed {
                self.count("suppressed");
                let (m, t) = r.placement();
                let rows: Vec<Vec<f64>> = (0..3)
                    .map(|i| vec![m[i][0], m[i][1], m[i][2], t[i] * 1000.0])
                    .collect();
                if let Ok((transform, _)) = mitcad_model::assembly::from_rows_straightened(&rows) {
                    self.left.push(mitcad_import_sldprt::mates::Left {
                        parent,
                        name: r.instance_name(),
                        transform,
                    });
                }
                continue;
            }
            if r.is_virtual {
                self.count("virtual");
                self.warnings.push(
                    "a component kept inside the assembly (not in a file of its own) is left out"
                        .into(),
                );
                continue;
            }
            let Some(sub) = r.model else {
                self.count("unknown");
                continue;
            };
            let Some(file) = tree.models[sub]
                .file
                .and_then(|f| tree.files.get(f))
                .cloned()
            else {
                self.count("unknown");
                continue;
            };
            let configuration = tree.models[sub].configuration.clone();
            let index = self.entry(&file.path, file.kind, assembly_saved, assembly_dir);
            let (m, t) = r.placement();
            let rows: Vec<Vec<f64>> = (0..3)
                .map(|i| vec![m[i][0], m[i][1], m[i][2], t[i] * 1000.0])
                .collect();
            let transform = match mitcad_model::assembly::from_rows_straightened(&rows) {
                Ok((t, _)) => t,
                Err(e) => {
                    self.count("not_rigid");
                    self.warnings.push(format!(
                        "a placement is not rigid ({e}): placed at the origin"
                    ));
                    Transform::IDENTITY
                }
            };
            let placed = match self.files[index].components.get(&configuration).copied() {
                Some(c) => self
                    .doc
                    .0
                    .add_occurrence(c, parent, transform)
                    .map(|o| (c, o)),
                None => {
                    let name = if tree.models[sub].name.trim().is_empty() {
                        stem(Path::new(saved_name(&file.path)))
                    } else {
                        tree.models[sub].name.clone()
                    };
                    match self.doc.0.add_component(Some(&name), parent, transform) {
                        Ok((c, o)) => {
                            self.files[index]
                                .components
                                .insert(configuration.clone(), c);
                            self.fill(index, c, tree, sub, &configuration, depth);
                            Ok((c, o))
                        }
                        Err(e) => Err(e),
                    }
                }
            };
            let occurrence = match placed {
                Ok((c, o)) => {
                    self.placed.push(mitcad_import_sldprt::mates::Placed {
                        parent,
                        name: r.instance_name(),
                        model: tree.models[sub].name.clone(),
                        occurrence: o,
                        component: c,
                    });
                    if file.kind == DocKind::Assembly
                        && !self.sub_assemblies.iter().any(|s| s.0 == c)
                    {
                        self.sub_assemblies.push((
                            c,
                            index,
                            tree.models[sub].configuration_id.unwrap_or(0),
                            tree.models[sub].name.clone(),
                        ));
                    }
                    o
                }
                Err(e) => {
                    self.count("not_placed");
                    self.warnings
                        .push(format!("a component could not be placed: {e}"));
                    continue;
                }
            };
            self.files[index].occurrences += 1;
            self.count("placed");
            if r.hidden {
                self.count("hidden");
                let _ = self.doc.0.set_occurrence_visible(occurrence, false);
            }
        }
    }

    /// Fills a new component: a part's bodies, a sub-assembly's
    /// components (from the tree's references even when its own file is
    /// not found); a file not found leaves it empty, marked with the
    /// file's saved path.
    fn fill(
        &mut self,
        index: usize,
        component: ComponentUid,
        tree: &InstanceTree,
        sub: usize,
        configuration: &str,
        depth: usize,
    ) {
        let kind = self.files[index].kind;
        let in_tree = !tree.models[sub].references.is_empty();
        if self.files[index].found == Found::Missing && !(kind == DocKind::Assembly && in_tree) {
            let saved = self.files[index].saved.clone();
            let _ = self
                .doc
                .0
                .set_component_missing_file(component, Some(&saved));
            self.files[index].outcome = Some(FileOutcome::Missing);
            return;
        }
        match kind {
            DocKind::Assembly => {
                self.files[index].outcome = Some(FileOutcome::Assembly);
                self.follow(tree, sub, index, depth, Some(component));
            }
            DocKind::Part | DocKind::Other => {
                let path = self.files[index]
                    .path
                    .clone()
                    .expect("a found file has a path");
                let wanted = (!configuration.is_empty()).then_some(configuration);
                match build_part_in(&path, wanted, tree.models[sub].configuration_id) {
                    Ok(built) => {
                        let mut report = built.report.clone();
                        report["built_bounds"] = bounds_value(built.bounds);
                        // The built bodies against the box the assembly
                        // stores for the part (its own coordinates, metres):
                        // its solids' where it has solids (the stored box
                        // leaves its surface bodies out).
                        if let (Some(stored), Some(b)) =
                            (tree.models[sub].bounds, built.solid_bounds.or(built.bounds))
                        {
                            let stored = (
                                [stored[0] * 1000.0, stored[1] * 1000.0, stored[2] * 1000.0],
                                [stored[3] * 1000.0, stored[4] * 1000.0, stored[5] * 1000.0],
                            );
                            let agrees = holds(stored, b);
                            self.boxes_compared += 1;
                            if agrees {
                                self.boxes_agree += 1;
                            }
                            report["stored_bounds"] = bounds_value(Some(stored));
                            report["within_stored_bounds"] = json!(agrees);
                        }
                        report["outcomes"] = json!(
                            built
                                .outcomes
                                .iter()
                                .map(|(o, n)| (format!("{o:?}"), *n))
                                .collect::<BTreeMap<_, _>>()
                        );
                        let name = file_name(&path);
                        for w in &built.warnings {
                            self.warnings.push(format!("{name}: {w}"));
                        }
                        self.part_faces.insert(component, built.probes.clone());
                        if !built.bodies.is_empty() {
                            let label = format!("Import {}", stem(&path));
                            let added = self.doc.0.add_colored_base_features(
                                &label,
                                vec![BaseInput {
                                    name: Some(stem(&path)),
                                    source: Some(format!(
                                        "{name}, {}",
                                        built
                                            .configuration
                                            .as_deref()
                                            .unwrap_or("its configuration")
                                    )),
                                    component: Some(component),
                                    ..BaseInput::new(built.bodies)
                                }],
                            );
                            if let Err(e) = added {
                                self.files[index].error = Some(e.to_string());
                                self.files[index].outcome = Some(FileOutcome::Failed);
                            }
                        }
                        if self.files[index].outcome.is_none() {
                            self.files[index].outcome = Some(FileOutcome::Bodies);
                        }
                        self.files[index]
                            .reports
                            .insert(configuration.to_owned(), report);
                    }
                    Err(e) => {
                        self.files[index].error = Some(e.clone());
                        self.files[index].outcome = Some(FileOutcome::Failed);
                    }
                }
            }
        }
    }
}

impl Document {
    /// A part's import.
    fn import_part_report(&mut self, path: &Path, options: &Options) -> Result<Value, ApiError> {
        let name = file_name(path);
        let started = std::time::Instant::now();
        // The steps' times on the import's clock (mitcad#5048).
        let clock = mitcad_model::monitor::now();
        catch_occt_crashes();
        let built = build_part(path, options.configuration.as_deref())
            .map_err(|e| ApiError(format!("{name}: {e}")))?;
        whole_import::check().map_err(ApiError)?;
        let stored_seconds = mitcad_model::monitor::since(clock).as_secs_f64();
        let label = format!("Import {name}");
        let body_count = built.bodies.len();
        let mut warnings = built.warnings.clone();
        // The feature history, replayed and kept when it gives the stored
        // bodies (mitcad#2930); in a part that keeps no body, only a history
        // of sketches (a layout part), which has no body to give.
        let configuration = built.configuration.as_deref();
        trace(&format!("{name}: {body_count} stored bodies built"));
        let (replayed, history) = if !options.no_history {
            self.replay_sldprt_history(
                path,
                configuration,
                &built.bodies,
                (&built.read, &built.walks),
                &label,
                options.preserve_history,
            )
        } else {
            (false, Value::Null)
        };
        let history_seconds = mitcad_model::monitor::since(clock).as_secs_f64() - stored_seconds;
        trace(&format!(
            "{name}: the feature history {}",
            if replayed { "kept" } else { "not kept" }
        ));
        // Why the history is not kept, as a warning in every case: not
        // read, features not translated, or a replay not kept (mitcad#4551).
        // A part that keeps no body and is no layout part has no history to
        // use: its "keeps no bodies" warning says it.
        let sketches_only = history["sketches_only"] == true;
        if body_count > 0 || sketches_only {
            warnings.extend(mitcad_sldprt::history::not_used_warning(&history));
        }
        // A layout part's sketches came in: its keeping no body is no fault.
        if replayed && sketches_only {
            warnings.retain(|w| w != "the part keeps no bodies");
        }
        if body_count > 0 && !replayed {
            let depth = self.0.undo_depth();
            let added = self.0.add_colored_base_features(
                &label,
                vec![BaseInput {
                    name: Some(stem(path)),
                    source: Some(format!(
                        "{name}, {}",
                        built
                            .configuration
                            .as_deref()
                            .unwrap_or("its configuration")
                    )),
                    ..BaseInput::new(built.bodies)
                }],
            )?;
            self.0.merge_undo(depth, &label);
            warnings.extend(added.into_iter().flat_map(|a| a.warnings));
            trace(&format!("{name}: the stored bodies came in as they are"));
        }
        let bodies = built.report["bodies"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let n = |key: &str| bodies.iter().filter(|b| b[key] == true).count();
        let built_count = n("built");
        let holds_own = bodies
            .iter()
            .filter(|b| b["box_holds_geometry"] == true)
            .count();
        let checked = bodies
            .iter()
            .filter(|b| b["box_holds_geometry"].is_boolean())
            .count();
        let solids = bodies.iter().filter(|b| b["kind"] == "solid").count();
        let valid_solids = bodies
            .iter()
            .filter(|b| b["kind"] == "solid" && b["solid"] == true && b["valid"] == true)
            .count();
        let checks = vec![
            // (None in a part of sketches only, whose sketches came in.)
            json!({"name": "bodies stored", "expected": "> 0, or none with a history of sketches only",
                   "found": bodies.len(),
                   "pass": !bodies.is_empty() || (replayed && history["sketches_only"] == true)}),
            json!({"name": "every body built", "expected": bodies.len(), "found": built_count, "pass": built_count == bodies.len()}),
            json!({"name": "every solid valid", "expected": solids, "found": valid_solids, "pass": valid_solids == solids}),
            json!({"name": "each body's box holds its own geometry", "expected": checked, "found": holds_own, "pass": holds_own == checked}),
        ];
        let pass = checks.iter().all(|c| c["pass"] == true);
        let mut notices =
            mitcad_model::notice::to_json(&BodyOutcome::notices(built.outcomes.clone(), &warnings));
        // The features' own rows and notices where the history was
        // preserved: the stored bodies were compared with, not brought in
        // (mitcad#7372).
        let preserved = history["history_preserved"] == true;
        if preserved {
            notices = history["notices"].clone();
            if let Some(list) = notices.as_array_mut() {
                list.extend(
                    warnings
                        .iter()
                        .map(|w| mitcad_model::Notice::warning(w.as_str()).to_json()),
                );
            }
        }
        let history_items = preserved.then(|| history["replay"]["items"].clone());
        let mut report = built.report;
        report["file"] = json!(name);
        report["format"] = json!("sldprt");
        report["history"] = history;
        report["bounds"] = bounds_value(built.bounds);
        report["checks"] = json!(checks);
        report["pass"] = json!(pass);
        report["warnings"] = json!(warnings);
        // The bodies as the Import Report's rows: how each came in, and
        // what OCCT's checker or the reader said.
        report["items"] = json!(
            bodies
                .iter()
                .enumerate()
                .map(|(i, b)| {
                    let outcome = if b["built"] != true {
                        "not built"
                    } else if b["valid"] == true {
                        "valid"
                    } else {
                        "not valid"
                    };
                    // In words: the geometry the reader could not read, and
                    // the kernel's verdict (its own messages are in the
                    // report's `builder_messages`).
                    let mut said: Vec<String> = b["issues"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|v| v.as_str().map(|s| format!("not read: {s}")))
                        .collect();
                    match outcome {
                        "not built" => said.push("it could not be built".to_owned()),
                        "not valid" => {
                            said.push("the geometry kernel finds it not valid".to_owned())
                        }
                        _ => {}
                    }
                    let note = said.join("; ");
                    json!({
                        "index": i + 1,
                        "name": b["name"],
                        "type": b["kind"],
                        "outcome": outcome,
                        "note": note,
                    })
                })
                .collect::<Vec<_>>()
        );
        if let Some(items) = history_items {
            report["items"] = items;
            report["history_preserved"] = json!(true);
        }
        report["notices"] = notices;
        report["seconds"] = json!(started.elapsed().as_secs_f64());
        // Where the part's time went, on the import's clock, to the
        // hundredth: its stored bodies built, its feature history (read,
        // replayed, compared and, when not kept, undone) and the rest (the
        // stored bodies taken in, the checks, the report), so that a slow
        // part shows its slow step in every run (mitcad#5048).
        let total_seconds = mitcad_model::monitor::since(clock).as_secs_f64();
        let hundredths = |s: f64| (s.max(0.0) * 100.0).round() / 100.0;
        report["step_seconds"] = json!({
            "stored_bodies": hundredths(stored_seconds),
            "history": hundredths(history_seconds),
            "rest": hundredths(total_seconds - stored_seconds - history_seconds),
        });
        trace(&format!("{name}: the part's report made"));
        Ok(report)
    }

    /// An assembly's import, or its file listing.
    fn import_assembly_report(
        &mut self,
        path: &Path,
        options: &Options,
    ) -> Result<Value, ApiError> {
        let name = file_name(path);
        let started = std::time::Instant::now();
        let assembly = AssemblyFile::open(path).map_err(|e| ApiError(format!("{name}: {e}")))?;
        let root = assembly
            .tree
            .root
            .ok_or_else(|| ApiError(format!("{name}: its component list names no assembly")))?;
        let saved = assembly
            .tree
            .files
            .first()
            .map(|f| f.path.clone())
            .unwrap_or_default();
        let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
        catch_occt_crashes();
        let mut import = Import {
            doc: self,
            options,
            top: path.to_path_buf(),
            files: Vec::new(),
            top_saved: saved.clone(),
            search: folder_search(path, &options.search_paths, ENDINGS),
            counts: BTreeMap::new(),
            warnings: Vec::new(),
            boxes_compared: 0,
            boxes_agree: 0,
            placed: Vec::new(),
            sub_assemblies: Vec::new(),
            part_faces: HashMap::new(),
            left: Vec::new(),
        };
        let file_values = |files: &[FileEntry]| -> Vec<Value> {
            files
                .iter()
                .map(|f| {
                    json!({
                        "saved": f.saved,
                        "name": saved_name(&f.saved),
                        "kind": match f.kind { DocKind::Part => "part", DocKind::Assembly => "assembly", DocKind::Other => "other" },
                        "found": f.found.text(),
                        "found_by": f.found.key(),
                        "path": f.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
                        "occurrences": f.occurrences,
                        "outcome": f.outcome.map(|o| format!("{o:?}").to_lowercase()),
                        // As the Import Report shows it.
                        "status": match f.outcome {
                            Some(FileOutcome::Bodies) => "imported",
                            Some(FileOutcome::Assembly) => "placed",
                            Some(FileOutcome::Missing) => "missing",
                            Some(FileOutcome::Failed) => "failed",
                            Some(_) => "imported",
                            None => if f.found == Found::Missing { "missing" } else { "found" },
                        },
                        "error": f.error,
                        "configurations": f.reports,
                        "components": f.components.values().map(ToString::to_string).collect::<Vec<_>>(),
                    })
                })
                .collect()
        };
        if options.list_files {
            import.survey(&assembly.tree, root, &saved, &dir, 0);
            // As the `.iam` listing gives them: `occurrences` the names of
            // the references that use each file.
            let mut files = file_values(&import.files);
            for (value, f) in files.iter_mut().zip(&import.files) {
                value["occurrences"] = json!(f.used_by);
            }
            let missing = import
                .files
                .iter()
                .filter(|f| f.found == Found::Missing)
                .count();
            return Ok(json!({
                "file": name,
                "format": "sldasm",
                "files": files,
                "missing": missing,
                "warnings": import.warnings,
            }));
        }
        let depth = import.doc.0.undo_depth();
        let label = format!("Import {name}");
        import.place_all(&assembly.tree, root, ComponentUid::ROOT, &saved, &dir, 0);
        whole_import::check().map_err(ApiError)?;
        // The mates as joints (mitcad#2930): the assembly's own, then each
        // sub-assembly's from its file.
        let root_model = &assembly.tree.models[root];
        let mut mates = mitcad_import_sldprt::mates::joints(
            &mut import.doc.0,
            &import.placed,
            &import.part_faces,
            &import.left,
            ComponentUid::ROOT,
            &root_model.name,
            &assembly.mates(root_model.configuration_id.unwrap_or(0)),
        );
        let mut sub_mates = Vec::new();
        for (component, index, configuration, model) in import.sub_assemblies.clone() {
            let Some(path) = import.files[index].path.clone() else {
                continue;
            };
            let Ok(sub) = AssemblyFile::open(&path) else {
                continue;
            };
            let list = sub.mates(configuration);
            if list.is_empty() {
                continue;
            }
            let mut report = mitcad_import_sldprt::mates::joints(
                &mut import.doc.0,
                &import.placed,
                &import.part_faces,
                &import.left,
                component,
                &model,
                &list,
            );
            report["assembly"] = json!(saved_name(&import.files[index].saved));
            sub_mates.push(report);
        }
        mates["sub_assemblies"] = json!(sub_mates);
        // Not silently without what was asked for (mitcad#7372).
        if options.preserve_history {
            import.warnings.push(
                "the parametric history is not preserved: an assembly's parts come in as their \
                 stored bodies, their design history is not read"
                    .to_owned(),
            );
        }
        import.doc.0.merge_undo(depth, &label);
        let Import {
            files,
            counts,
            warnings,
            boxes_compared,
            boxes_agree,
            ..
        } = import;
        let mut by_outcome: BTreeMap<FileOutcome, usize> = BTreeMap::new();
        for o in files.iter().filter_map(|f| f.outcome) {
            *by_outcome.entry(o).or_default() += 1;
        }
        let mut problems = Vec::new();
        if boxes_agree < boxes_compared {
            problems.push(format!(
                "{} of {} parts' bodies do not lie within the boxes the assembly stores for them",
                boxes_compared - boxes_agree,
                boxes_compared
            ));
        }
        problems.extend(warnings.iter().cloned());
        let notices = FileOutcome::notices(by_outcome.clone(), &problems);
        // Files not found whose components are empty (a sub-assembly whose
        // components the tree lists is placed without its own file).
        let missing = files
            .iter()
            .filter(|f| f.outcome == Some(FileOutcome::Missing))
            .count();
        let failed = files
            .iter()
            .filter(|f| f.outcome == Some(FileOutcome::Failed))
            .count();
        let pass = missing == 0 && failed == 0 && boxes_agree == boxes_compared;
        let report = json!({
            "file": name,
            "format": "sldasm",
            "container": assembly.container.kind.name(),
            "version": assembly.container.version(),
            "occurrences": counts,
            "files": file_values(&files),
            "parts": {
                "files": files.iter().filter(|f| f.kind == DocKind::Part).count(),
                "imported": files.iter().filter(|f| f.outcome == Some(FileOutcome::Bodies)).count(),
                "missing": missing,
                "failed": failed,
                // Imported, but a configuration they are placed in keeps
                // no bodies (saved without its geometry).
                "without_bodies": files
                    .iter()
                    .filter(|f| f.reports.values().any(|r| r["bodies"].as_array().is_none_or(Vec::is_empty)))
                    .count(),
            },
            "assemblies": files.iter().filter(|f| f.kind == DocKind::Assembly).count(),
            "boxes": {"compared": boxes_compared, "agree": boxes_agree},
            "mates": mates,
            "pass": pass,
            "warnings": warnings,
            "notices": mitcad_model::notice::to_json(&notices),
            "seconds": started.elapsed().as_secs_f64(),
        });
        Ok(report)
    }

    fn import_sldprt_report(&mut self, path: &str, options: &Options) -> Result<Value, ApiError> {
        let p = Path::new(path);
        let report = if mitcad_sldprt::is_assembly_path(p) {
            self.import_assembly_report(p, options)?
        } else {
            if options.list_files {
                return Err(ApiError(format!(
                    "{}: a part references no files",
                    file_name(p)
                )));
            }
            self.import_part_report(p, options)?
        };
        if let Some(out) = &options.report_path {
            let text = serde_json::to_string_pretty(&report).expect("the report serializes");
            std::fs::write(out, format!("{text}\n"))
                .map_err(|e| ApiError(format!("{out}: {e}")))?;
        }
        Ok(report)
    }

    /// Locate Missing File for a component an assembly's import left empty
    /// (`locate_missing_file`, whose `.iam` path hands these files here):
    /// filled from the chosen part's bodies or assembly's components, its
    /// mark cleared, as one undo step. The answer as `locate_missing_file`
    /// gives it: `part` (`bodies`), `occurrences` (`placed`), `missing`,
    /// `renamed`.
    pub(crate) fn locate_missing_sldprt(
        &mut self,
        component: ComponentUid,
        saved: &str,
        file: &Path,
    ) -> Result<Value, ApiError> {
        let wants_assembly = mitcad_sldprt::is_assembly_path(Path::new(saved_name(saved)));
        if mitcad_sldprt::is_assembly_path(file) != wants_assembly {
            return Err(ApiError(
                if wants_assembly {
                    "the missing file is an assembly, but the chosen file is not one"
                } else {
                    "the missing file is a part, but the chosen file is not one"
                }
                .to_owned(),
            ));
        }
        let name = self.0.assembly().name(component).to_owned();
        let renamed = !saved_name(saved).eq_ignore_ascii_case(&file_name(file));
        catch_occt_crashes();
        let start = self.0.command_start();
        let depth = self.0.undo_depth();
        let filled = self.fill_missing_sldprt(component, file, wants_assembly);
        let (bodies, placed, missing) = match filled {
            Ok(x) => x,
            Err(e) => {
                // Nothing of it left for Redo (mitcad#6663).
                self.0.back_to_start(start)?;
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
    fn fill_missing_sldprt(
        &mut self,
        component: ComponentUid,
        file: &Path,
        assembly: bool,
    ) -> Result<(usize, usize, usize), ApiError> {
        let fail =
            |e: &dyn std::fmt::Display| ApiError(format!("the chosen file cannot be read: {e}"));
        let result = if assembly {
            let a = AssemblyFile::open(file).map_err(|e| fail(&e))?;
            let root = a
                .tree
                .root
                .ok_or_else(|| ApiError("the chosen assembly lists no components".to_owned()))?;
            let saved = a
                .tree
                .files
                .first()
                .map(|f| f.path.clone())
                .unwrap_or_default();
            let dir = file.parent().unwrap_or(Path::new(".")).to_path_buf();
            let options = Options::default();
            let mut import = Import {
                doc: self,
                options: &options,
                top: file.to_path_buf(),
                files: Vec::new(),
                top_saved: saved.clone(),
                search: folder_search(file, &options.search_paths, ENDINGS),
                counts: BTreeMap::new(),
                warnings: Vec::new(),
                boxes_compared: 0,
                boxes_agree: 0,
                placed: Vec::new(),
                sub_assemblies: Vec::new(),
                part_faces: HashMap::new(),
                left: Vec::new(),
            };
            import.place_all(&a.tree, root, component, &saved, &dir, 0);
            whole_import::check().map_err(ApiError)?;
            // Its own mates as joints of the component (mitcad#2930).
            let model = &a.tree.models[root];
            mitcad_import_sldprt::mates::joints(
                &mut import.doc.0,
                &import.placed,
                &import.part_faces,
                &import.left,
                component,
                &model.name,
                &a.mates(model.configuration_id.unwrap_or(0)),
            );
            let placed = import.counts.get("placed").copied().unwrap_or(0);
            let missing = import
                .files
                .iter()
                .filter(|f| f.outcome == Some(FileOutcome::Missing))
                .count();
            (0, placed, missing)
        } else {
            let built = build_part(file, None).map_err(|e| fail(&e))?;
            whole_import::check().map_err(ApiError)?;
            let count = built.bodies.len();
            if count > 0 {
                self.0.add_colored_base_features(
                    &format!("Import {}", stem(file)),
                    vec![BaseInput {
                        name: Some(stem(file)),
                        source: Some(format!(
                            "{}, {}",
                            file_name(file),
                            built
                                .configuration
                                .as_deref()
                                .unwrap_or("its configuration")
                        )),
                        component: Some(component),
                        ..BaseInput::new(built.bodies)
                    }],
                )?;
            }
            (count, 0, 0)
        };
        self.0.set_component_missing_file(component, None)?;
        Ok(result)
    }

    /// The bridge's `import_sldprt`: the report as JSON, or text. On a
    /// thread with the assembly import's stack (mitcad#4325): a `.sldasm`
    /// assembly's sub-assemblies are placed by recursion.
    pub fn import_sldprt(&mut self, path: &str, json: &str) -> Result<String, ApiError> {
        crate::assembly_stack::on_assembly_stack(self, |document| {
            document.import_sldprt_here(path, json)
        })
    }

    /// [`Document::import_sldprt`] on this thread.
    fn import_sldprt_here(&mut self, path: &str, json: &str) -> Result<String, ApiError> {
        let json = if json.trim().is_empty() { "{}" } else { json };
        let options: Options = serde_json::from_str(json)
            .map_err(|e| ApiError(format!("invalid import options: {e}")))?;
        let report = self.without_job(|document| {
            document.guarded_import(|document| document.import_sldprt_report(path, &options))
        })?;
        Ok(if options.text {
            summary(&report)
        } else {
            serde_json::to_string_pretty(&report).expect("the report serializes")
        })
    }

    /// `{"cmd": "import_sldprt", "path": ..., ...}`, on a thread with the
    /// assembly import's stack (mitcad#4325).
    pub fn import_sldprt_command(&mut self, command: Value) -> Result<Value, ApiError> {
        crate::assembly_stack::on_assembly_stack(self, |document| {
            document.import_sldprt_command_here(command)
        })
    }

    /// [`Document::import_sldprt_command`] on this thread.
    fn import_sldprt_command_here(&mut self, mut command: Value) -> Result<Value, ApiError> {
        let path = command
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| ApiError("import_sldprt needs a \"path\"".to_owned()))?
            .to_owned();
        if let Some(map) = command.as_object_mut() {
            map.remove("cmd");
            map.remove("path");
        }
        let options: Options = serde_json::from_value(command)
            .map_err(|e| ApiError(format!("invalid import options: {e}")))?;
        let report = self.without_job(|document| {
            document.guarded_import(|document| document.import_sldprt_report(&path, &options))
        })?;
        Ok(json!({
            "file": report["file"],
            "format": report["format"],
            "notices": report["notices"],
            "report": report,
        }))
    }
}

/// The import report as text.
fn summary(report: &Value) -> String {
    let n = |v: &Value| v.as_u64().unwrap_or(0);
    let mut text = String::new();
    if report["format"] == "sldasm" {
        let p = &report["parts"];
        text.push_str(&format!(
            "Imported {} ({}): {} part files ({} imported, {} missing, {} failed), {} sub-assemblies, {} occurrences placed\n",
            report["file"].as_str().unwrap_or_default(),
            report["container"].as_str().unwrap_or_default(),
            n(&p["files"]),
            n(&p["imported"]),
            n(&p["missing"]),
            n(&p["failed"]),
            n(&report["assemblies"]),
            n(&report["occurrences"]["placed"]),
        ));
        for f in report["files"].as_array().into_iter().flatten() {
            text.push_str(&format!(
                "  {}: {} ({})\n",
                f["name"].as_str().unwrap_or_default(),
                f["outcome"].as_str().unwrap_or("not placed"),
                f["found"].as_str().unwrap_or_default(),
            ));
        }
        text.push_str(&format!(
            "  boxes: {} of {} parts within their stored boxes\n",
            n(&report["boxes"]["agree"]),
            n(&report["boxes"]["compared"])
        ));
        text.push_str(&mates_summary(&report["mates"]));
    } else {
        let bodies = report["bodies"].as_array().cloned().unwrap_or_default();
        text.push_str(&format!(
            "Imported {} ({}, configuration {}, from its {}): {} bodies\n",
            report["file"].as_str().unwrap_or_default(),
            report["container"].as_str().unwrap_or_default(),
            report["configuration"].as_str().unwrap_or_default(),
            report["source"].as_str().unwrap_or_default(),
            bodies.len(),
        ));
        for b in &bodies {
            text.push_str(&format!(
                "  {}: {} {}, {} faces, volume {:.3} mm³{}\n",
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
            ));
            for m in b["builder_messages"]
                .as_array()
                .into_iter()
                .flatten()
                .take(5)
            {
                text.push_str(&format!("    {}\n", m.as_str().unwrap_or_default()));
            }
            let all = n(&b["builder_message_count"]);
            if all > 5 {
                text.push_str(&format!("    ({} more from the builder)\n", all - 5));
            }
            for i in b["issues"].as_array().into_iter().flatten().take(5) {
                text.push_str(&format!(
                    "    not read: {}\n",
                    i.as_str().unwrap_or_default()
                ));
            }
        }
        for c in report["checks"].as_array().into_iter().flatten() {
            text.push_str(&format!(
                "  check {}: {} ({})\n",
                c["name"].as_str().unwrap_or_default(),
                if c["pass"] == true { "pass" } else { "FAIL" },
                c["found"]
            ));
        }
        text.push_str(&history_summary(&report["history"]));
    }
    for w in report["warnings"].as_array().into_iter().flatten() {
        text.push_str(&format!("  warning: {}\n", w.as_str().unwrap_or_default()));
    }
    text.push_str(if report["pass"] == true {
        "pass\n"
    } else {
        "FAIL\n"
    });
    text
}

/// The mates' lines of an assembly's report (mitcad#2930): how many
/// became joints and of which kinds, and why the others did not.
fn mates_summary(mates: &Value) -> String {
    let n = |v: &Value| v.as_u64().unwrap_or(0);
    let mut lists = vec![mates];
    lists.extend(mates["sub_assemblies"].as_array().into_iter().flatten());
    let mut text = String::new();
    for m in lists {
        if n(&m["read"]) == 0 {
            continue;
        }
        let kinds: Vec<String> = m["made"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|j| j["kind"].as_str().unwrap_or_default().to_owned())
            .collect();
        text.push_str(&format!(
            "  mates{}: {} read, {} in {} joints{}, {} not mapped; frames on faces: {} of {} sides\n",
            m["assembly"]
                .as_str()
                .map(|a| format!(" of {a}"))
                .unwrap_or_default(),
            n(&m["read"]),
            n(&m["in_joints"]),
            n(&m["joints"]),
            if kinds.is_empty() {
                String::new()
            } else {
                format!(" ({})", kinds.join(", "))
            },
            n(&m["not_mapped"]),
            n(&m["sides_on_faces"]),
            n(&m["sides"]),
        ));
        for i in m["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|i| i["outcome"] != "joint")
            .take(10)
        {
            text.push_str(&format!(
                "    {} ({}): {}\n",
                i["name"].as_str().unwrap_or_default(),
                i["kind"].as_str().unwrap_or_default(),
                i["note"].as_str().unwrap_or_default()
            ));
        }
    }
    text
}

/// The feature history's lines of a part's report (mitcad#2930): the
/// features by kind (translated of read), whether the history was
/// replayed, and the features not translated.
fn history_summary(history: &Value) -> String {
    if history["read"] != true {
        return match history["reason"].as_str() {
            Some(r) => format!("  feature history: not read ({r})\n"),
            None => String::new(),
        };
    }
    let kinds: Vec<String> = history["counts"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, c)| format!("{k} {}/{}", c["translated"], c["read"]))
        .collect();
    let mut text = format!(
        "  feature history: {}; {}\n",
        if kinds.is_empty() {
            "no features".to_owned()
        } else {
            kinds.join(", ")
        },
        if history["replayed"] == true && history["sketches_only"] == true {
            "replayed, its sketches are the design (it makes no body)".to_owned()
        } else if history["replayed"] == true {
            "replayed, its result is the stored bodies".to_owned()
        } else {
            format!(
                "not replayed: {}",
                history["reason"].as_str().unwrap_or_default()
            )
        }
    );
    for f in history["features"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["translated"] != true)
        .take(10)
    {
        let notes: Vec<&str> = f["notes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        text.push_str(&format!(
            "    {}: {}\n",
            f["name"].as_str().unwrap_or_default(),
            notes.join("; ")
        ));
    }
    // The replay's own report: its line of the items' outcomes and a row
    // per timeline item with its type and outcome, as the `.ipt` import
    // prints its design's (mitcad#2930: the import lab's rows per feature
    // type).
    for line in history["replay"]["text"]
        .as_str()
        .unwrap_or_default()
        .lines()
    {
        text.push_str(&format!("  {line}\n"));
    }
    text
}

/// The text form of an `import_sldprt` report given as JSON.
pub fn sldprt_report_text(json: &str) -> String {
    serde_json::from_str::<Value>(json)
        .map_or_else(|e| format!("not a report: {e}\n"), |v| summary(&v))
}

/// Whether an `import_sldprt` report given as JSON passes its checks.
pub fn sldprt_report_passes(json: &str) -> bool {
    serde_json::from_str::<Value>(json).is_ok_and(|v| v["pass"] == true)
}

/// Writes the reader's test files into `dir` (tests): `Block.SLDPRT` (a
/// 10 mm cube, one face red, the record container), `Pin.sldprt` (a pin
/// of radius 5 mm in two configurations, 10 and 40 mm long, the longer
/// active; a compound file), `Imported.sldprt` (a 20 mm cube kept by an
/// imported feature), `Sub.SLDASM` (the imported cube 30 mm along y) and
/// `Top.SLDASM`, an assembly of them: the cube twice (once hidden, half a
/// turn about x, 100 mm along x; once suppressed), the long pin 50 mm up
/// z, the sub-assembly, and a part file that is not there; `Mated.SLDASM`
/// (mitcad#2930), the cube with the long pin standing on it (a
/// coincident mate: a planar joint, its frame on the cube's top face), the
/// short pin on the long one (a concentric and a coincident mate: a
/// revolute joint), a second cube 20 mm along x and 5 mm up (a distance
/// mate between the cubes' top faces: a planar joint on both faces, its
/// offset the 5 mm; a coincident mate that does not hold) and a tangent
/// mate (not mapped); `Lacking.SLDASM` (mitcad#6663), an assembly of one
/// sub-assembly, `Lost.SLDASM`, which is not there; `project/` and
/// `regrouped/` ([`moved_projects`]); and `Outline.sldprt` (mitcad#6674), a
/// layout part: no body, its history one sketch of a rectangle.
pub fn sldprt_write_test_files(dir: &str) -> Result<(), String> {
    use mitcad_sldprt::ContainerKind;
    use mitcad_sldprt::write;
    use mitcad_xt::testdata;
    let dir = Path::new(dir);
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let put = |name: &str, bytes: Vec<u8>| {
        std::fs::write(dir.join(name), bytes).map_err(|e| format!("{name}: {e}"))
    };
    put(
        "Block.SLDPRT",
        write::part(
            ContainerKind::Records,
            &[("Default", 0, true, testdata::cube(0.01, true))],
        ),
    )?;
    put(
        "Pin.sldprt",
        write::part(
            ContainerKind::Compound,
            &[
                ("Short", 0, false, testdata::cylinder(0.005, 0.01, true)),
                ("Long", 1, true, testdata::cylinder(0.005, 0.04, true)),
            ],
        ),
    )?;
    put(
        "Imported.sldprt",
        write::imported_part(ContainerKind::Compound, &testdata::cube(0.02, false)),
    )?;
    let tree = r#"<?xml version="1.0" encoding="UTF-8"?>
<root xmlns="urn:test"><swHeader>
<swFile id="1" swDocType="ASSEMBLY" swPath="C:\work\Top.SLDASM"/>
<swFile id="2" swDocType="PART" swPath="C:\work\Block.SLDPRT"/>
<swFile id="3" swDocType="PART" swPath="C:\work\Pin.SLDPRT"/>
<swFile id="4" swDocType="ASSEMBLY" swPath="C:\work\Sub.SLDASM"/>
<swFile id="5" swDocType="PART" swPath="C:\work\Imported.sldprt"/>
<swFile id="6" swDocType="PART" swPath="C:\work\Gone.sldprt"/>
</swHeader><swModelList>
<swModel id="10" swName="Block" swConfigurationName="Default" swConfigurationId="0" swFileRef="2" swBoundingBox="0 0 0 0.01 0.01 0.01"/>
<swModel id="11" swName="Pin" swConfigurationName="Long" swConfigurationId="1" swFileRef="3" swBoundingBox="-0.005 -0.005 0 0.005 0.005 0.04"/>
<swModel id="12" swName="Imported" swConfigurationName="Default" swConfigurationId="0" swFileRef="5" swBoundingBox="0 0 0 0.02 0.02 0.02"/>
<swModel id="13" swName="Gone" swConfigurationName="Default" swConfigurationId="0" swFileRef="6"/>
<swModel id="14" swName="Sub" swConfigurationName="Default" swConfigurationId="0" swFileRef="4">
<swReference id="30" swName="Imported" swModelRef="12" swSuppressed="NO" swHidden="NO" swTransform="1 0 0 0 0 1 0 0 0 0 1 0 0 0.03 0 1"/>
</swModel>
<swModel id="15" swName="Top" swConfigurationName="Default" swConfigurationId="0" swFileRef="1">
<swReference id="20" swName="Block" swModelRef="10" swSuppressed="NO" swHidden="YES" swTransform="1 0 0 0 0 -1 0 0 0 0 -1 0 0.1 0 0 1"/>
<swReference id="21" swName="Block" swModelRef="10" swSuppressed="YES" swHidden="YES" swTransform="1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1"/>
<swReference id="22" swName="Pin" swModelRef="11" swSuppressed="NO" swHidden="NO" swTransform="1 0 0 0 0 1 0 0 0 0 1 0 0 0 0.05 1"/>
<swReference id="23" swName="Sub" swModelRef="14" swSuppressed="NO" swHidden="NO"/>
<swReference id="24" swName="Gone" swModelRef="13" swSuppressed="NO" swHidden="NO"/>
</swModel>
</swModelList></root>"#;
    put("Top.SLDASM", write::assembly(ContainerKind::Records, tree))?;
    let sub = r#"<?xml version="1.0" encoding="UTF-8"?>
<root xmlns="urn:test"><swHeader>
<swFile id="1" swDocType="ASSEMBLY" swPath="C:\work\Sub.SLDASM"/>
<swFile id="2" swDocType="PART" swPath="C:\work\Imported.sldprt"/>
</swHeader><swModelList>
<swModel id="10" swName="Imported" swConfigurationName="Default" swConfigurationId="0" swFileRef="2" swBoundingBox="0 0 0 0.02 0.02 0.02"/>
<swModel id="11" swName="Sub" swConfigurationName="Default" swConfigurationId="0" swFileRef="1">
<swReference id="20" swName="Imported" swModelRef="10" swSuppressed="NO" swHidden="NO" swTransform="1 0 0 0 0 1 0 0 0 0 1 0 0 0.03 0 1"/>
</swModel>
</swModelList></root>"#;
    put("Sub.SLDASM", write::assembly(ContainerKind::Compound, sub))?;
    put("Mated.SLDASM", mated_assembly())?;
    let lacking = r#"<?xml version="1.0" encoding="UTF-8"?>
<root xmlns="urn:test"><swHeader>
<swFile id="1" swDocType="ASSEMBLY" swPath="C:\work\Lacking.SLDASM"/>
<swFile id="2" swDocType="ASSEMBLY" swPath="C:\work\Lost.SLDASM"/>
</swHeader><swModelList>
<swModel id="10" swName="Lost" swConfigurationName="Default" swConfigurationId="0" swFileRef="2"/>
<swModel id="11" swName="Lacking" swConfigurationName="Default" swConfigurationId="0" swFileRef="1">
<swReference id="20" swName="Lost" swModelRef="10" swSuppressed="NO" swHidden="NO"/>
</swModel>
</swModelList></root>"#;
    put(
        "Lacking.SLDASM",
        write::assembly(ContainerKind::Records, lacking),
    )?;
    put("Outline.sldprt", write::layout_part(ContainerKind::Records))?;
    moved_projects(dir)
}

/// Two projects moved from where they were saved, each with two parts of
/// one name (mitcad#6464), for [`sldprt_write_test_files`]: the 10 mm cube
/// that the assembly uses and a 20 mm one under `versions/`. In `project/`
/// `Machine.SLDASM` places `sub/Frame.SLDASM`, which places
/// `parts/Bracket.sldprt`: the part is where it was, seen from the
/// sub-assembly. In `regrouped/` `Loose.SLDASM` places
/// `parts/Bracket.sldprt`, which is under `new/` now: only the search by
/// name finds it.
fn moved_projects(dir: &Path) -> Result<(), String> {
    use mitcad_sldprt::{ContainerKind, write};
    let put = |name: &str, bytes: Vec<u8>| {
        let path = name.split('/').fold(dir.to_path_buf(), |p, s| p.join(s));
        std::fs::create_dir_all(path.parent().unwrap_or(dir))
            .and_then(|()| std::fs::write(&path, bytes))
            .map_err(|e| format!("{name}: {e}"))
    };
    let cube = |size: f64| {
        write::part(
            ContainerKind::Records,
            &[("Default", 0, true, mitcad_xt::testdata::cube(size, true))],
        )
    };
    for (name, size) in [
        ("project/parts/Bracket.sldprt", 0.01),
        ("project/versions/Bracket.sldprt", 0.02),
        ("regrouped/new/parts/Bracket.sldprt", 0.01),
        ("regrouped/versions/Bracket.sldprt", 0.02),
    ] {
        put(name, cube(size))?;
    }
    let bracket = r#"<swModel id="10" swName="Bracket" swConfigurationName="Default" swConfigurationId="0" swFileRef="2" swBoundingBox="0 0 0 0.01 0.01 0.01"/>"#;
    let frame = r#"<swReference id="20" swName="Bracket" swModelRef="10" swSuppressed="NO" swHidden="NO" swTransform="1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1"/>"#;
    let tree = |files: &str, models: &str| {
        write::assembly(
            ContainerKind::Records,
            &format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<root xmlns="urn:test"><swHeader>{files}</swHeader><swModelList>{models}</swModelList></root>"#
            ),
        )
    };
    put(
        "project/sub/Frame.SLDASM",
        tree(
            r#"<swFile id="1" swDocType="ASSEMBLY" swPath="C:\design\machine\sub\Frame.SLDASM"/><swFile id="2" swDocType="PART" swPath="C:\design\machine\parts\Bracket.sldprt"/>"#,
            &format!(
                r#"{bracket}<swModel id="11" swName="Frame" swConfigurationName="Default" swConfigurationId="0" swFileRef="1">{frame}</swModel>"#
            ),
        ),
    )?;
    put(
        "project/Machine.SLDASM",
        tree(
            r#"<swFile id="1" swDocType="ASSEMBLY" swPath="C:\design\machine\Machine.SLDASM"/><swFile id="2" swDocType="PART" swPath="C:\design\machine\parts\Bracket.sldprt"/><swFile id="3" swDocType="ASSEMBLY" swPath="C:\design\machine\sub\Frame.SLDASM"/>"#,
            &format!(
                r#"{bracket}<swModel id="11" swName="Frame" swConfigurationName="Default" swConfigurationId="0" swFileRef="3">{frame}</swModel><swModel id="12" swName="Machine" swConfigurationName="Default" swConfigurationId="0" swFileRef="1"><swReference id="21" swName="Frame" swModelRef="11" swSuppressed="NO" swHidden="NO"/></swModel>"#
            ),
        ),
    )?;
    put(
        "regrouped/Loose.SLDASM",
        tree(
            r#"<swFile id="1" swDocType="ASSEMBLY" swPath="C:\design\Loose.SLDASM"/><swFile id="2" swDocType="PART" swPath="C:\design\parts\Bracket.sldprt"/>"#,
            &format!(
                r#"{bracket}<swModel id="11" swName="Loose" swConfigurationName="Default" swConfigurationId="0" swFileRef="1">{frame}</swModel>"#
            ),
        ),
    )
}

/// `Mated.SLDASM` of [`sldprt_write_test_files`].
fn mated_assembly() -> Vec<u8> {
    use mitcad_sldprt::mates::{Shape, write as write_mates};
    use mitcad_sldprt::{ContainerKind, write};
    let tree = r#"<?xml version="1.0" encoding="UTF-8"?>
<root xmlns="urn:test"><swHeader>
<swFile id="1" swDocType="ASSEMBLY" swPath="C:\work\Mated.SLDASM"/>
<swFile id="2" swDocType="PART" swPath="C:\work\Block.SLDPRT"/>
<swFile id="3" swDocType="PART" swPath="C:\work\Pin.SLDPRT"/>
</swHeader><swModelList>
<swModel id="10" swName="Block" swConfigurationName="Default" swConfigurationId="0" swFileRef="2" swBoundingBox="0 0 0 0.01 0.01 0.01"/>
<swModel id="11" swName="Pin" swConfigurationName="Long" swConfigurationId="1" swFileRef="3" swBoundingBox="-0.005 -0.005 0 0.005 0.005 0.04"/>
<swModel id="12" swName="Pin" swConfigurationName="Short" swConfigurationId="0" swFileRef="3" swBoundingBox="-0.005 -0.005 0 0.005 0.005 0.01"/>
<swModel id="15" swName="Mated" swConfigurationName="Default" swConfigurationId="0" swFileRef="1">
<swReference id="20" swName="Block" swReferenceNumber="1" swModelRef="10" swSuppressed="NO" swHidden="NO" swTransform="1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1"/>
<swReference id="21" swName="Pin" swReferenceNumber="1" swModelRef="11" swSuppressed="NO" swHidden="NO" swTransform="1 0 0 0 0 1 0 0 0 0 1 0 0.005 0.005 0.01 1"/>
<swReference id="22" swName="Pin" swReferenceNumber="2" swModelRef="12" swSuppressed="NO" swHidden="NO" swTransform="1 0 0 0 0 1 0 0 0 0 1 0 0.005 0.005 0.05 1"/>
<swReference id="23" swName="Block" swReferenceNumber="2" swModelRef="10" swSuppressed="NO" swHidden="NO" swTransform="1 0 0 0 0 1 0 0 0 0 1 0 0.02 0 0.005 1"/>
</swModel>
</swModelList></root>"#;
    let at = |t: [f64; 3]| {
        Some([
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, t[0], t[1], t[2], 1.0,
        ])
    };
    let (block, long, short, other) = (
        at([0.0; 3]),
        at([0.005, 0.005, 0.01]),
        at([0.005, 0.005, 0.05]),
        at([0.02, 0.0, 0.005]),
    );
    let plane = |point: [f64; 3], normal: [f64; 3]| Shape::Plane { point, normal };
    let axis = |point: [f64; 3]| Shape::Axis {
        point,
        direction: [0.0, 0.0, 1.0],
        radius: 0.005,
    };
    let (up, down) = ([0.0, 0.0, 1.0], [0.0, 0.0, -1.0]);
    // The cube's top face carries an id (`mitcad_xt::testdata::cube`).
    let top = Some((30, 1_718_509_253, 4));
    let mates = write_mates(&[
        (
            "moMateCoincident",
            "Coincident1",
            vec![
                (block, plane([0.005, 0.005, 0.01], up), top),
                (long, plane([0.005, 0.005, 0.01], down), None),
            ],
        ),
        (
            "moMateConcentric",
            "Concentric1",
            vec![
                (long, axis([0.005, 0.005, 0.01]), None),
                (short, axis([0.005, 0.005, 0.05]), None),
            ],
        ),
        (
            "moMateCoincident",
            "Coincident2",
            vec![
                (long, plane([0.005, 0.005, 0.05], up), None),
                (short, plane([0.005, 0.005, 0.05], down), None),
            ],
        ),
        (
            "moMateDistanceDim_c",
            "Distance1",
            vec![
                (block, plane([0.005, 0.005, 0.01], up), top),
                (other, plane([0.025, 0.005, 0.015], up), top),
            ],
        ),
        (
            "moMateCoincident",
            "Coincident3",
            vec![
                (other, plane([0.025, 0.005, 0.015], up), None),
                (block, plane([0.005, 0.005, 0.011], down), None),
            ],
        ),
        (
            "moMateTangent",
            "Tangent1",
            vec![
                (other, plane([0.02, 0.005, 0.01], [-1.0, 0.0, 0.0]), None),
                (short, axis([0.005, 0.005, 0.05]), None),
            ],
        ),
    ]);
    write::assembly_with_mates(ContainerKind::Compound, tree, mates)
}
