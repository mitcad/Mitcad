// SPDX-License-Identifier: MIT
//! Export Drawing Pack (mitcad#3493; `reference/import-export.md`, "Export Drawing
//! Pack"): the deliverables of several designs of a project written into
//! one folder in one run, each file named after its item with the pack's
//! prefix and date and time before it.
//!
//! Three functions, each JSON in and out, which the application and
//! `mitcad-cli pack` call through the bridge on designs read without a
//! window (the saved files or saved versions, computed):
//!
//! - [`pack_items`]: what a design offers a pack: the design, each
//!   component that places bodies and each body, with the export items of
//!   each kind (STEP, 3MF, its drawings as PDF, its sheet-metal bodies'
//!   Flat Patterns as DXF, a body's planar faces' outlines as DXF,
//!   mitcad#3531) and the stem its files are named after; a kind it cannot
//!   give says why.
//! - [`export_pack_items`]: writes a design's items, each by the command
//!   its single export runs (`export`, `export_drawing`, `export_face_dxf`,
//!   `export_flat_pattern_dxf`) with that export's options, so that the
//!   files are those File › Export…, a drawing's Export, Export Face as
//!   DXF… and Export Flat Pattern… write. One item that fails does not stop
//!   the others; a file that is already there is not written over unless
//!   the item says `replace`. Nothing is added to the design.
//! - [`pack_file_names`]: the files' names, the prefix and the date and
//!   time before each item's stem, and the names that are taken (twice in
//!   the pack, or already in the folder) with what the user chose for
//!   them.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::wing_structures::WingStructuresOps;
use super::{ApiError, DocumentApi};
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::notice::FeatureError;
use mitcad_model::topo::FaceName;
use mitcad_model::{Document, REFERENCE_WING};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemsRequest {
    /// The design's name (its file's name without the extension): the
    /// stem of the design's own files when its root has no part number.
    #[serde(default)]
    name: Option<String>,
}

/// A component's or the design's stem: its part number, else its name.
fn own_stem<K: Kernel>(doc: &Document<K>, component: ComponentUid, name: &str) -> String {
    part_number(doc, component).unwrap_or_else(|| name.to_owned())
}

fn part_number<K: Kernel>(doc: &Document<K>, component: ComponentUid) -> Option<String> {
    doc.component_stored_property(component, "Part number")
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

/// An item of `owner` among `count` of its kind: a lone one takes its
/// owner's stem, one of several its own name after it.
fn item_stem(owner: &str, count: usize, own: &str) -> String {
    if count <= 1 {
        owner.to_owned()
    } else {
        format!("{owner} {own}")
    }
}

/// A body's planar faces as face DXF items (mitcad#3531), as Export Face
/// as DXF… takes them: each face the kernel names and gives a plane of,
/// the largest first (equal ones by name), numbered from 1 in that order:
/// `{"kind": "face_dxf", "body", "face", "name" (the body's), "index",
/// "area", "stem"}`, the stem `<face stem> <index>` (the body's face stem
/// alone for a lone face).
fn planar_faces<K: Kernel>(
    doc: &Document<K>,
    body: BodyUid,
    name: &str,
    face_stem: &str,
) -> Vec<Value> {
    let Some(shape) = doc.body_shape(body) else {
        return Vec::new();
    };
    let kernel = doc.kernel();
    let Ok(infos) = kernel.faces(shape) else {
        return Vec::new();
    };
    let mut faces: Vec<(FaceName, f64)> = infos
        .into_iter()
        .filter(|info| info.surface == "plane")
        .filter_map(|info| {
            let face = info.names.first()?.parse::<FaceName>().ok()?;
            kernel.face_plane(shape, &face).ok()?;
            Some((face, info.area))
        })
        .collect();
    faces.sort_by(|a, b| {
        b.1.total_cmp(&a.1)
            .then_with(|| a.0.to_string().cmp(&b.0.to_string()))
    });
    let count = faces.len();
    faces
        .into_iter()
        .enumerate()
        .map(|(i, (face, area))| {
            let index = i + 1;
            let stem = if count == 1 {
                face_stem.to_owned()
            } else {
                format!("{face_stem} {index}")
            };
            json!({"kind": "face_dxf", "body": body, "face": face.to_string(), "name": name,
                   "index": index, "area": area, "stem": stem})
        })
        .collect()
}

/// The `pack_items` answer of a computed design: `name`, `stem`,
/// `part_number`, `units` (the design's length unit, the DXF files' unit)
/// and `rows`: the design's, then each component that places bodies or
/// has drawings, then each body. A row has `row` (`design`, `component`,
/// `body`), its `name`, `stem` and `part_number`, `component` (a
/// component's uid; a body's component), `body` (a body's uid), and its
/// items: `step` and `3mf` (an item, or null), `drawings` and
/// `flat_patterns` (lists of items), and a body's `face_stem` (the stem of
/// its faces' DXF files) and `faces` (its planar faces, `planar_faces`).
/// `notes` says why a kind is not offered (`step`, `drawings`,
/// `flat_patterns`, a body's `faces`).
pub fn pack_items<K: Kernel>(doc: &Document<K>, request: &str) -> Result<String, ApiError> {
    let request: ItemsRequest = if request.trim().is_empty() {
        ItemsRequest { name: None }
    } else {
        serde_json::from_str(request).map_err(|e| ApiError(format!("pack_items: {e}")))?
    };
    Ok(items_json(doc, request.name.as_deref().unwrap_or("Design")).to_string())
}

fn items_json<K: Kernel>(doc: &Document<K>, name: &str) -> Value {
    let assembly = doc.assembly();
    let bodies = doc.bodies();
    let component_of = |body: BodyUid| doc.body_component(body).unwrap_or(ComponentUid::ROOT);
    let design_stem = own_stem(doc, ComponentUid::ROOT, name);
    // The stem of each component's own items' owner.
    let mut owners: BTreeMap<ComponentUid, String> = BTreeMap::new();
    owners.insert(ComponentUid::ROOT, design_stem.clone());
    for def in &assembly.components {
        owners.insert(def.uid, own_stem(doc, def.uid, &def.name));
    }
    let owner_stem = |component: ComponentUid| {
        owners
            .get(&component)
            .cloned()
            .unwrap_or_else(|| assembly.name(component))
    };
    // Bodies by their own component.
    let mut own_bodies: BTreeMap<ComponentUid, Vec<BodyUid>> = BTreeMap::new();
    for body in &bodies {
        own_bodies
            .entry(component_of(body.uid))
            .or_default()
            .push(body.uid);
    }
    let body_stem = |body: BodyUid, name: &str| {
        let component = component_of(body);
        let count = own_bodies.get(&component).map_or(0, Vec::len);
        item_stem(&owner_stem(component), count, name)
    };
    // The drawings (cut sheets are not offered), by component.
    let mut own_drawings: BTreeMap<ComponentUid, usize> = BTreeMap::new();
    for drawing in doc.drawings().iter().filter(|d| d.cut_sheet.is_none()) {
        *own_drawings.entry(drawing.component).or_default() += 1;
    }
    let drawing_item = |drawing: &mitcad_model::drawing::def::Drawing| {
        let count = own_drawings.get(&drawing.component).copied().unwrap_or(0);
        json!({"kind": "drawing", "drawing": drawing.uid, "name": drawing.name,
               "stem": item_stem(&owner_stem(drawing.component), count, &drawing.name)})
    };
    let drawings_in = |inside: &dyn Fn(ComponentUid) -> bool| -> Vec<Value> {
        doc.drawings()
            .iter()
            .filter(|d| d.cut_sheet.is_none() && inside(d.component))
            .map(|d| drawing_item(d))
            .collect()
    };
    // The sheet-metal bodies, with a Flat Pattern that is not valid apart.
    let mut sheets: Vec<(BodyUid, Option<String>)> = Vec::new();
    if let Value::Array(rows) = doc.sheet_bodies_json() {
        for row in rows {
            let Some(uid) = bodies
                .iter()
                .find(|b| json!(b.uid) == row["body"])
                .map(|b| b.uid)
            else {
                continue;
            };
            let status = row["flat_pattern"]["status"].as_str().unwrap_or("valid");
            let problem = (status != "valid")
                .then(|| format!("the Flat Pattern of {} is not valid", doc.body_name(uid)));
            sheets.push((uid, problem));
        }
    }
    let flat_item = |body: BodyUid| {
        let name = doc.body_name(body);
        json!({"kind": "flat_dxf", "body": body, "name": name, "stem": body_stem(body, &name)})
    };
    let flats_of = |placed: &dyn Fn(BodyUid) -> bool| -> Vec<Value> {
        sheets
            .iter()
            .filter(|(body, problem)| problem.is_none() && placed(*body))
            .map(|(body, _)| flat_item(*body))
            .collect()
    };
    let flat_note = |placed: &dyn Fn(BodyUid) -> bool, none: &str| -> Option<String> {
        let mine: Vec<&(BodyUid, Option<String>)> =
            sheets.iter().filter(|(body, _)| placed(*body)).collect();
        if mine.is_empty() {
            Some(none.to_owned())
        } else if mine.iter().all(|(_, problem)| problem.is_some()) {
            mine.iter().find_map(|(_, problem)| problem.clone())
        } else {
            None
        }
    };
    let mut rows = Vec::new();

    // The design: every body, every drawing, every sheet.
    let mut notes = Map::new();
    if bodies.is_empty() {
        notes.insert("step".into(), json!("the design has no bodies"));
    }
    let drawings = drawings_in(&|_| true);
    if drawings.is_empty() {
        notes.insert("drawings".into(), json!("the design has no drawings"));
    }
    if let Some(note) = flat_note(&|_| true, "the design has no sheet-metal body") {
        notes.insert("flat_patterns".into(), json!(note));
    }
    let whole =
        |kind: &str| (!bodies.is_empty()).then(|| json!({"kind": kind, "stem": design_stem}));
    let (step, three_mf) = (whole("step"), whole("3mf"));
    rows.push(json!({
        "row": "design",
        "name": name,
        "stem": design_stem,
        "part_number": part_number(doc, ComponentUid::ROOT),
        "component": ComponentUid::ROOT,
        "step": step,
        "3mf": three_mf,
        "drawings": drawings,
        "flat_patterns": flats_of(&|_| true),
        "notes": notes,
    }));

    // Each component: the bodies it places (its own and those of the
    // components placed in it), its own drawings.
    for def in &assembly.components {
        let inside = |c: ComponentUid| assembly.contains(def.uid, c);
        let placed: Vec<BodyUid> = bodies
            .iter()
            .map(|b| b.uid)
            .filter(|b| inside(component_of(*b)))
            .collect();
        // Its files name their bodies, so the wings that are only
        // references are left out here, and the items say so; the design's
        // name none, and the export leaves them out (mitcad#7196).
        let (references, written): (Vec<BodyUid>, Vec<BodyUid>) =
            placed.iter().partition(|b| doc.is_reference_body(**b));
        let left_out: Vec<Value> = references
            .iter()
            .map(|b| doc.left_out_row(*b, REFERENCE_WING))
            .collect();
        let drawings = drawings_in(&|c| c == def.uid);
        if placed.is_empty() && drawings.is_empty() {
            continue;
        }
        let stem = owner_stem(def.uid);
        let mut notes = Map::new();
        if placed.is_empty() {
            notes.insert("step".into(), json!("the component places no bodies"));
        } else if written.is_empty() {
            notes.insert(
                "step".into(),
                json!("the component places only the wing that a wing structure is made in"),
            );
        }
        if drawings.is_empty() {
            notes.insert("drawings".into(), json!("the component has no drawings"));
        }
        let in_it = |b: BodyUid| placed.contains(&b);
        if let Some(note) = flat_note(&in_it, "the component places no sheet-metal body") {
            notes.insert("flat_patterns".into(), json!(note));
        }
        let item = |kind: &str| {
            (!written.is_empty()).then(|| {
                let mut item = json!({"kind": kind, "bodies": written, "stem": stem});
                if !left_out.is_empty() {
                    item["left_out"] = json!(left_out);
                }
                item
            })
        };
        rows.push(json!({
            "row": "component",
            "component": def.uid,
            "name": def.name,
            "stem": stem,
            "part_number": part_number(doc, def.uid),
            "step": item("step"),
            "3mf": item("3mf"),
            "drawings": drawings,
            "flat_patterns": flats_of(&in_it),
            "notes": notes,
        }));
    }

    // Each body.
    for body in &bodies {
        let stem = body_stem(body.uid, &body.name);
        let mut notes = Map::new();
        let only = |b: BodyUid| b == body.uid;
        if let Some(note) = flat_note(&only, "the body is not sheet metal") {
            notes.insert("flat_patterns".into(), json!(note));
        }
        let faces = planar_faces(doc, body.uid, &body.name, &format!("{stem} face"));
        if faces.is_empty() {
            notes.insert("faces".into(), json!("the body has no planar face"));
        }
        notes.insert(
            "drawings".into(),
            json!("drawings belong to the design or a component"),
        );
        let item = |kind: &str| json!({"kind": kind, "bodies": [body.uid], "stem": stem});
        rows.push(json!({
            "row": "body",
            "body": body.uid,
            "name": body.name,
            "stem": stem,
            "component": component_of(body.uid),
            "step": item("step"),
            "3mf": item("3mf"),
            "drawings": [],
            "flat_patterns": flats_of(&only),
            "face_stem": format!("{stem} face"),
            "faces": faces,
            "notes": notes,
        }));
    }

    let context = doc.parameters().context();
    json!({
        "name": name,
        "stem": design_stem,
        "part_number": part_number(doc, ComponentUid::ROOT),
        "units": context.default_length_unit.symbol(),
        "rows": rows,
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExportRequest {
    /// The design's file name: the title of a drawing that has none of its
    /// own, as its single export gives it.
    #[serde(default)]
    title: Option<String>,
    /// The bodies' colours in a 3MF file ({uid: [r, g, b]}), as File ›
    /// Export… gives the view's.
    #[serde(default)]
    colors: Option<Map<String, Value>>,
    /// STEP: `ap214` (default) or `ap242`.
    #[serde(default)]
    schema: Option<String>,
    /// STEP: the file's length unit (default `mm`).
    #[serde(default)]
    unit: Option<String>,
    /// 3MF: `low`, `medium` (default) or `high`.
    #[serde(default)]
    refinement: Option<String>,
    /// DXF: the files' length unit (default: the design's).
    #[serde(default)]
    units: Option<String>,
    /// A Flat Pattern laid flat by triangulation: its fold lines too.
    #[serde(default)]
    folds: bool,
    items: Vec<Map<String, Value>>,
}

fn text<'a>(item: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    item.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

fn needed<'a>(item: &'a Map<String, Value>, key: &str, kind: &str) -> Result<&'a str, ApiError> {
    text(item, key).ok_or_else(|| ApiError(format!("a {kind} item of the pack has no {key}")))
}

/// The command an item's single export runs.
fn item_command(request: &ExportRequest, item: &Map<String, Value>) -> Result<Value, ApiError> {
    let kind =
        text(item, "kind").ok_or_else(|| ApiError("an item of the pack has no kind".to_owned()))?;
    let path = needed(item, "path", kind)?;
    let bodies: Option<Vec<String>> = match item.get("bodies") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            serde_json::from_value(value.clone())
                .map_err(|e| ApiError(format!("the bodies of a pack item: {e}")))?,
        ),
    };
    let mut command = match kind {
        "step" => json!({"cmd": "export", "path": path, "format": "step",
                         "schema": request.schema.as_deref().unwrap_or("ap214"),
                         "unit": request.unit.as_deref().unwrap_or("mm")}),
        "3mf" => {
            let mut command = json!({"cmd": "export", "path": path, "format": "3mf",
                                     "refinement": request.refinement.as_deref().unwrap_or("medium")});
            // The parts in the colours the view shows, of the bodies
            // written (as File › Export… gives them).
            if let Some(colors) = &request.colors {
                let chosen: Map<String, Value> = colors
                    .iter()
                    .filter(|(uid, _)| bodies.as_ref().is_none_or(|b| b.contains(uid)))
                    .map(|(uid, color)| (uid.clone(), color.clone()))
                    .collect();
                command["colors"] = Value::Object(chosen);
            }
            command
        }
        "drawing" => {
            let mut command = json!({"cmd": "export_drawing", "path": path, "format": "pdf",
                                     "drawing": needed(item, "drawing", kind)?});
            if let Some(title) = request.title.as_deref().filter(|t| !t.is_empty()) {
                command["title"] = json!(title);
            }
            command
        }
        "face_dxf" => {
            let mut command = json!({"cmd": "export_face_dxf", "path": path,
                                     "body": needed(item, "body", kind)?,
                                     "face": needed(item, "face", kind)?});
            if let Some(occurrence) = text(item, "occurrence") {
                command["occurrence"] = json!(occurrence);
            }
            command
        }
        "flat_dxf" => json!({"cmd": "export_flat_pattern_dxf", "path": path,
                             "body": needed(item, "body", kind)?, "folds": request.folds}),
        other => return Err(ApiError(format!("unknown kind of pack item “{other}”"))),
    };
    if (kind == "step" || kind == "3mf")
        && let Some(bodies) = bodies
    {
        command["bodies"] = json!(bodies);
    }
    if (kind == "face_dxf" || kind == "flat_dxf")
        && let Some(units) = request.units.as_deref().filter(|u| !u.is_empty())
    {
        command["units"] = json!(units);
    }
    Ok(command)
}

/// The file's name for a message: its name in its folder.
fn file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(path)
        .to_owned()
}

/// `export_pack_items`: writes the items of one design (the request's
/// `items`, each with `kind`, `path` and the fields of its kind, `replace`
/// to write over a file that is there) with the pack's options. The
/// answer: `items`, each `kind`, `path`, `written`, and `result` (the
/// single export's answer, with the item's `left_out`) or `error` (why it
/// was not written, in words); `written` and `failed` (counts). Refused
/// only for a request that is not one; an item that fails is that item's
/// `error`.
pub fn export_pack_items<K: Kernel>(
    doc: &mut Document<K>,
    request: &str,
) -> Result<String, ApiError> {
    let request: ExportRequest =
        serde_json::from_str(request).map_err(|e| ApiError(format!("export_pack_items: {e}")))?;
    let mut answers = Vec::with_capacity(request.items.len());
    let (mut written, mut failed) = (0usize, 0usize);
    for item in &request.items {
        let kind = text(item, "kind").unwrap_or_default();
        let path = text(item, "path").unwrap_or_default();
        let replace = item
            .get("replace")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let outcome = item_command(&request, item).and_then(|command| {
            if !replace && Path::new(path).exists() {
                return Err(ApiError(format!(
                    "{} is already in the folder; it was left as it is",
                    file_name(path)
                )));
            }
            let answer = doc.command(&command.to_string())?;
            let mut result = serde_json::from_str::<Value>(&answer).unwrap_or(Value::Null);
            // An item that names its bodies: what `pack_items` left out of
            // them (mitcad#7196).
            if let (Some(left_out), Some(result)) = (item.get("left_out"), result.as_object_mut()) {
                result.insert("left_out".to_owned(), left_out.clone());
            }
            Ok(result)
        });
        match outcome {
            Ok(result) => {
                written += 1;
                answers
                    .push(json!({"kind": kind, "path": path, "written": true, "result": result}));
            }
            Err(error) => {
                failed += 1;
                // As the application reads a refusal: names and ids out of
                // its words, into its places and detail.
                let error = FeatureError::from_text(&error.0).text();
                answers.push(json!({"kind": kind, "path": path, "written": false, "error": error}));
            }
        }
    }
    Ok(json!({"items": answers, "written": written, "failed": failed}).to_string())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NamesRequest {
    #[serde(default)]
    prefix: String,
    #[serde(default)]
    stamp: String,
    #[serde(default)]
    separator: Option<String>,
    /// The names of the files already in the folder.
    #[serde(default)]
    existing: Vec<String>,
    files: Vec<NameInput>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NameInput {
    stem: String,
    extension: String,
    /// What to do when its name is taken: `number` (the first free
    /// `<name> (2)`), `skip`, `replace` (a file in the folder only); none:
    /// not chosen yet.
    #[serde(default)]
    resolution: Option<String>,
    /// Left out of the pack (default: in it).
    #[serde(default = "included")]
    include: bool,
}

fn included() -> bool {
    true
}

/// A part of a file's name with what no file system takes replaced: the
/// characters `<>:"/\|?*` and control characters by `-`, spaces at its
/// ends and dots at its end left out.
pub fn file_name_part(text: &str) -> String {
    let replaced: String = text
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    replaced.trim().trim_end_matches('.').trim_end().to_owned()
}

/// A name Windows keeps for its devices (`CON`, `NUL`, `COM1`, …), whatever
/// its extension.
fn reserved(base: &str) -> bool {
    let upper = base.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.len() == 4
            && upper.as_bytes()[3].is_ascii_digit()
            && upper.as_bytes()[3] != b'0')
}

/// `pack_file_names`: each file's name, the prefix and the stamp (each
/// left out when empty) and the item's stem joined by the separator
/// (default `_`), with its extension. A name is taken when an earlier file
/// of the pack has it (`duplicate`) or a file in the folder has it
/// (`exists`), compared without regard to case as Windows and macOS
/// compare them; the file's `resolution` says what then happens. The
/// answer: `files`, each `name` (what is written), `conflict` (null,
/// `duplicate`, `exists`), `resolution`, `write`; `unresolved` (taken
/// names without a choice, or with one that does not apply), `count` (the
/// files written).
pub fn pack_file_names(request: &str) -> Result<String, ApiError> {
    let request: NamesRequest =
        serde_json::from_str(request).map_err(|e| ApiError(format!("pack_file_names: {e}")))?;
    let separator = request.separator.as_deref().unwrap_or("_");
    let existing: HashSet<String> = request.existing.iter().map(|n| n.to_lowercase()).collect();
    let mut claimed: HashSet<String> = HashSet::new();
    let mut files = Vec::with_capacity(request.files.len());
    let (mut unresolved, mut count) = (0usize, 0usize);
    let base_of = |file: &NameInput| {
        let mut stem = file_name_part(&file.stem);
        if stem.is_empty() {
            stem = "Unnamed".to_owned();
        }
        let parts: Vec<String> = [
            file_name_part(&request.prefix),
            file_name_part(&request.stamp),
            stem,
        ]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect();
        let mut base = parts.join(separator);
        if reserved(&base) {
            base.push('_');
        }
        base
    };
    for file in &request.files {
        let base = base_of(file);
        let extension = file.extension.trim_start_matches('.');
        let name = format!("{base}.{extension}");
        if !file.include {
            files.push(json!({"name": name, "conflict": null, "resolution": null, "write": false}));
            continue;
        }
        let key = name.to_lowercase();
        let conflict = if claimed.contains(&key) {
            Some("duplicate")
        } else if existing.contains(&key) {
            Some("exists")
        } else {
            None
        };
        let resolution = file.resolution.as_deref().filter(|r| !r.is_empty());
        let (written, write) = match (conflict, resolution) {
            (None, _) => (name, true),
            (Some(_), Some("number")) => {
                let free = (2..)
                    .map(|n| format!("{base} ({n}).{extension}"))
                    .find(|candidate| {
                        let key = candidate.to_lowercase();
                        !claimed.contains(&key) && !existing.contains(&key)
                    })
                    .expect("a free name exists");
                (free, true)
            }
            (Some(_), Some("skip")) => (name, false),
            (Some("exists"), Some("replace")) => (name, true),
            (Some(_), _) => {
                unresolved += 1;
                (name, false)
            }
        };
        if write {
            claimed.insert(written.to_lowercase());
            count += 1;
        }
        files.push(
            json!({"name": written, "conflict": conflict, "resolution": resolution,
                          "write": write}),
        );
    }
    Ok(json!({"files": files, "unresolved": unresolved, "count": count}).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(request: Value) -> Value {
        serde_json::from_str(&pack_file_names(&request.to_string()).unwrap()).unwrap()
    }

    #[test]
    fn the_prefix_and_the_stamp_come_before_the_item_s_name() {
        let answer = names(json!({"prefix": "DP-0042", "stamp": "20261205-1430",
            "files": [{"stem": "BR-100", "extension": "step"},
                      {"stem": "Bracket Drawing1", "extension": "pdf"}]}));
        assert_eq!(
            answer["files"][0]["name"],
            "DP-0042_20261205-1430_BR-100.step"
        );
        assert_eq!(
            answer["files"][1]["name"],
            "DP-0042_20261205-1430_Bracket Drawing1.pdf"
        );
        assert_eq!(answer["count"], 2);
        assert_eq!(answer["unresolved"], 0);
        // Without a prefix or a stamp, the item's name alone.
        let answer = names(json!({"files": [{"stem": "Plate", "extension": "dxf"}]}));
        assert_eq!(answer["files"][0]["name"], "Plate.dxf");
    }

    #[test]
    fn what_no_file_system_takes_is_replaced() {
        assert_eq!(file_name_part(" A/B: c?. "), "A-B- c-");
        assert_eq!(file_name_part("x\ty"), "x-y");
        let answer = names(json!({"files": [{"stem": "con", "extension": "pdf"},
                                            {"stem": "", "extension": "step"}]}));
        assert_eq!(answer["files"][0]["name"], "con_.pdf");
        assert_eq!(answer["files"][1]["name"], "Unnamed.step");
    }

    #[test]
    fn a_taken_name_waits_for_a_choice() {
        let files = |first: Value, second: Value, third: Value| {
            json!({"prefix": "P", "existing": ["p_old.STEP"],
                   "files": [{"stem": "A", "extension": "step"},
                             {"stem": "A", "extension": "step", "resolution": first},
                             {"stem": "Old", "extension": "step", "resolution": second},
                             {"stem": "B", "extension": "step", "include": third}]})
        };
        // Unresolved: the duplicate and the file in the folder (compared
        // without case); neither is written.
        let answer = names(files(Value::Null, Value::Null, json!(true)));
        assert_eq!(answer["files"][1]["conflict"], "duplicate");
        assert_eq!(answer["files"][2]["conflict"], "exists");
        assert_eq!(answer["files"][1]["write"], false);
        assert_eq!(answer["unresolved"], 2);
        assert_eq!(answer["count"], 2);
        // Numbered, replaced: written; replacing a duplicate is no choice.
        let answer = names(files(json!("number"), json!("replace"), json!(false)));
        assert_eq!(answer["files"][1]["name"], "P_A (2).step");
        assert_eq!(answer["files"][2]["name"], "P_Old.step");
        assert_eq!(answer["files"][2]["write"], true);
        assert_eq!(answer["files"][3]["write"], false);
        assert_eq!(answer["unresolved"], 0);
        assert_eq!(answer["count"], 3);
        let answer = names(files(json!("replace"), json!("skip"), json!(true)));
        assert_eq!(answer["unresolved"], 1);
        assert_eq!(answer["files"][2]["write"], false);
        // A number goes past the names that are taken.
        let answer = names(json!({"existing": ["A (2).pdf"],
            "files": [{"stem": "A", "extension": "pdf"},
                      {"stem": "A", "extension": "pdf", "resolution": "number"}]}));
        assert_eq!(answer["files"][1]["name"], "A (3).pdf");
    }

    #[test]
    fn a_lone_item_takes_its_owner_s_stem() {
        assert_eq!(item_stem("BR-100", 1, "Body1"), "BR-100");
        assert_eq!(item_stem("Bracket", 2, "Body2"), "Bracket Body2");
    }
}
