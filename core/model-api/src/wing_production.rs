// SPDX-License-Identifier: MIT
//! The parts of a wing for the workshop (mitcad#7785,
//! `reference/solid-features.md`, "Wing parts"): the
//! query `wing_production`, every body a Wing Structure has now with its
//! mark, stock and mass, and the commands that write them
//! (`export_wing_production`) and nest the flat ones
//! (`nest_wing_production`).
//!
//! Nothing is kept: each answer is read from the structure's last result, so
//! an edit of the wing or of the ribs leaves no part behind. The files are
//! those of the single exports (`export_face_dxf`, `export`), and the nests
//! are Nest Parts' own.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::cut_sheets::{CutSheetCommand, CutSheetsOps, nest};
use super::exchange::{ExchangeOps, ExportCommand};
use super::pack::file_name_part;
use super::wing_structures::WingStructuresOps;
use mitcad_model::features::FeatureDef;
use mitcad_model::features::wing_structure::built::Grain;
use mitcad_model::features::wing_structure::record::{
    PartKind, PartSide, StockForm, StockRecord, StructurePart,
};
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::topo::FaceName;
use mitcad_model::{Document, MassTarget, MaterialSource, REFERENCE_WING};

/// The `wing_production` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WingProductionQuery {
    /// The Wing Structure.
    uid: FeatureUid,
}

/// `export_wing_production`: the parts written into a folder, a list of
/// them among the files.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ExportWingProductionCommand {
    uid: FeatureUid,
    /// A folder that is there.
    directory: String,
    /// Only the parts with these marks; all when left out.
    #[serde(default)]
    marks: Option<Vec<String>>,
    /// Write over files of the same names.
    #[serde(default)]
    replace: bool,
}

/// `nest_wing_production`: a nest of each group of flat parts of one
/// material, thickness and grain.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NestWingProductionCommand {
    uid: FeatureUid,
    /// The sheets' sizes, the grain along the width; numbers of mm or
    /// expressions.
    width: Value,
    height: Value,
    #[serde(default)]
    spacing: Option<Value>,
    #[serde(default)]
    edge: Option<Value>,
}

/// How a part leaves the design.
#[derive(Debug, Clone, PartialEq)]
enum Output {
    /// Its outline, seen along this face.
    Flat(FaceName),
    /// Its solid, and why it has no outline to cut.
    Solid(&'static str),
}

/// A part of the wing.
#[derive(Debug, Clone)]
struct Part {
    body: BodyUid,
    mark: String,
    name: String,
    kind: PartKind,
    side: PartSide,
    panel: Option<u32>,
    quantity: usize,
    /// None: the body has no material.
    material: Option<(String, String)>,
    stock: Option<StockRecord>,
    /// kg, one of them.
    mass: Option<f64>,
    volume: f64,
    output: Output,
}

/// The mark of a part: its key in the definition, which stays when others
/// come and go, with the side it is on: `R1-P1.3-L`, `S1-R`, `J1-JOINER`.
fn mark(part: &StructurePart) -> String {
    let own = part.key.strip_suffix(":m").unwrap_or(&part.key);
    // `+`, the outer one of a pair, is no letter a cutter's label needs.
    let own = own.replace(':', "-").replace('+', "B").to_uppercase();
    match part.side {
        PartSide::Both => own,
        PartSide::Left => format!("{own}-L"),
        PartSide::Right => format!("{own}-R"),
    }
}

const CURVED: &str = "It has no flat outline to cut.";
const FOLLOWS: &str = "It follows the wing across its thickness: its edges are not square.";
const ROUND_STOCK: &str = "It is cut to length from its stock.";
const SKIN: &str = "It is bent round the wing: its surface has no flat outline.";
const PRINTED: &str = "It is a hollow body.";

fn output<K: Kernel>(doc: &Document<K>, body: BodyUid, part: &StructurePart) -> Output {
    let stock = part.stock.as_ref();
    match (part.kind, stock.map(|stock| stock.form)) {
        (_, Some(StockForm::Rod | StockForm::Tube | StockForm::RectangularTube)) => {
            return Output::Solid(ROUND_STOCK);
        }
        (_, Some(StockForm::Shell)) => return Output::Solid(PRINTED),
        (PartKind::Skin, _) => return Output::Solid(SKIN),
        (PartKind::Rib, _) if !stock.is_some_and(|stock| stock.flat) => {
            return Output::Solid(FOLLOWS);
        }
        _ => {}
    }
    if !stock.is_some_and(|stock| stock.flat) {
        return Output::Solid(CURVED);
    }
    let kernel = doc.kernel();
    let largest = doc
        .body_shape(body)
        .and_then(|shape| Some((shape, kernel.faces(shape).ok()?)))
        .and_then(|(shape, faces)| {
            faces
                .into_iter()
                // The flat sides of a web whose height changes are ruled ones.
                .filter(|face| matches!(face.surface.as_str(), "plane" | "bspline"))
                .filter_map(|face| {
                    let name = face.names.first()?.parse::<FaceName>().ok()?;
                    kernel.face_plane(shape, &name).ok()?;
                    Some((face.area, name))
                })
                .max_by(|a, b| {
                    // Equal ones by name: the same one each time.
                    a.0.total_cmp(&b.0)
                        .then_with(|| b.1.to_string().cmp(&a.1.to_string()))
                })
        });
    match largest {
        Some((_, face)) => Output::Flat(face),
        None => Output::Solid(CURVED),
    }
}

/// The volume and the mass of one of a body; no mass without a material.
fn weighed<K: Kernel>(doc: &Document<K>, body: BodyUid) -> (f64, Option<f64>) {
    let volume = doc
        .body_shape(body)
        .and_then(|shape| doc.kernel().mass_properties(shape).ok())
        .map_or(0.0, |properties| properties.volume.abs());
    if let Some(manual) = doc.mass_override(&MassTarget::Body(body)) {
        return (volume, Some(manual.mass));
    }
    let (material, source) = doc.body_material(body, None);
    let mass = (source != MaterialSource::Default).then_some(volume * material.density * 1e-6);
    (volume, mass)
}

/// Bodies that a later feature took away, with their names.
type Gone = Vec<(BodyUid, String)>;

/// The parts of the structure `uid`, those that a later feature took away
/// apart.
fn parts<K: Kernel>(doc: &Document<K>, uid: FeatureUid) -> Result<(Vec<Part>, Gone), ApiError> {
    let entry = doc
        .feature(uid)
        .ok_or_else(|| ApiError(format!("feature {uid} does not exist")))?;
    if !matches!(entry.def, FeatureDef::WingStructure(_)) {
        return Err(ApiError(format!("{} is not a wing structure", entry.name)));
    }
    let record = doc.wing_structure_record(uid).ok_or_else(|| {
        ApiError(format!(
            "{} has no result: its parts are listed when it can be made",
            entry.name
        ))
    })?;
    let mut placed: BTreeMap<BodyUid, usize> = BTreeMap::new();
    for instance in doc.instances() {
        *placed.entry(instance.body).or_default() += 1;
    }
    let (mut found, mut gone) = (Vec::new(), Vec::new());
    for part in &record.parts {
        let body = part.body;
        if doc.body_shape(body).is_none() {
            gone.push((body, part.name.clone()));
            continue;
        }
        let (volume, mass) = weighed(doc, body);
        let (material, source) = doc.body_material(body, None);
        found.push(Part {
            body,
            mark: mark(part),
            name: doc.body_name(body),
            kind: part.kind,
            side: part.side,
            panel: part.panel,
            quantity: placed.get(&body).copied().unwrap_or(1).max(1),
            material: (source != MaterialSource::Default)
                .then(|| (material.id.clone(), material.name.clone())),
            stock: part.stock.clone(),
            mass,
            volume,
            output: output(doc, body, part),
        });
    }
    Ok((found, gone))
}

/// A length in mm for a list: three places at most.
fn millimetres(value: f64) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

/// The stock's section: `12 x 1 mm`.
fn size(stock: &StockRecord) -> String {
    let one = |value: Option<f64>| value.map(millimetres);
    let sizes: Vec<String> = match stock.form {
        StockForm::Sheet | StockForm::Shell => {
            [one(stock.thickness)].into_iter().flatten().collect()
        }
        StockForm::Rod => [one(stock.diameter)].into_iter().flatten().collect(),
        StockForm::Tube => [one(stock.diameter), one(stock.wall)]
            .into_iter()
            .flatten()
            .collect(),
        StockForm::Bar | StockForm::Block => [one(stock.width), one(stock.height)]
            .into_iter()
            .flatten()
            .collect(),
        StockForm::RectangularTube => [one(stock.width), one(stock.height), one(stock.wall)]
            .into_iter()
            .flatten()
            .collect(),
        StockForm::Hardware => Vec::new(),
    };
    if sizes.is_empty() {
        String::new()
    } else {
        format!("{} mm", sizes.join(" x "))
    }
}

fn part_json(part: &Part) -> Value {
    let stock = part.stock.as_ref();
    let (output, reason) = match &part.output {
        Output::Flat(_) => ("dxf", None),
        Output::Solid(why) => ("3d", Some(*why)),
    };
    json!({
        "mark": part.mark,
        "name": part.name,
        "body": part.body,
        "kind": part.kind,
        "side": part.side,
        "panel": part.panel.map(|panel| format!("p{panel}")),
        "quantity": part.quantity,
        "material": part.material.as_ref().map(|(id, _)| id),
        "material_name": part.material.as_ref().map(|(_, name)| name),
        "form": stock.map(|stock| stock.form),
        "size": stock.map(size).unwrap_or_default(),
        "thickness": stock.and_then(|stock| stock.thickness),
        "length": stock.and_then(|stock| stock.length),
        "end_angles": stock.and_then(|stock| stock.end_angles),
        "grain": stock.and_then(|stock| stock.grain),
        "volume": part.volume,
        "mass": part.mass,
        "output": output,
        "reason": reason,
    })
}

/// What flat parts are cut together from: the material's id, the thickness
/// in micrometres and the grain.
type Sheet = (Option<String>, i64, Option<Grain>);

fn micrometres(value: f64) -> i64 {
    (value * 1000.0).round() as i64
}

/// The flat parts by the sheets they are cut from.
fn sheets(parts: &[Part]) -> BTreeMap<Sheet, Vec<&Part>> {
    let mut groups: BTreeMap<Sheet, Vec<&Part>> = BTreeMap::new();
    for part in parts {
        let (Output::Flat(_), Some(stock)) = (&part.output, &part.stock) else {
            continue;
        };
        let material = part.material.as_ref().map(|(id, _)| id.clone());
        let thickness = micrometres(stock.thickness.unwrap_or(0.0));
        groups
            .entry((material, thickness, stock.grain))
            .or_default()
            .push(part);
    }
    groups
}

fn group_json(sheet: &Sheet, parts: &[&Part]) -> Value {
    let first = parts.first().and_then(|part| part.material.as_ref());
    json!({
        "material": sheet.0,
        "material_name": first.map(|(_, name)| name),
        "thickness": sheet.1 as f64 / 1000.0,
        "grain": sheet.2,
        "marks": parts.iter().map(|part| &part.mark).collect::<Vec<_>>(),
        "quantity": parts.iter().map(|part| part.quantity).sum::<usize>(),
    })
}

/// What bars, rods and tubes are cut together from: the material's id, the
/// form and the section.
type Section = (Option<String>, StockForm, String);

/// The bars, rods, tubes and blocks to buy: the parts of one section and
/// material with their cut lengths.
fn lengths_json(parts: &[Part]) -> Vec<Value> {
    let mut rows: BTreeMap<Section, (Vec<f64>, Vec<&str>)> = BTreeMap::new();
    for part in parts {
        let Some(stock) = &part.stock else { continue };
        if matches!(
            stock.form,
            StockForm::Sheet | StockForm::Shell | StockForm::Hardware
        ) {
            continue;
        }
        let Some(length) = stock.length else { continue };
        let material = part.material.as_ref().map(|(id, _)| id.clone());
        let row = rows.entry((material, stock.form, size(stock))).or_default();
        row.0.extend(std::iter::repeat_n(length, part.quantity));
        row.1.push(&part.mark);
    }
    rows.into_iter()
        .map(|((material, form, size), (lengths, marks))| {
            json!({
                "material": material, "form": form, "size": size, "marks": marks,
                "total_length": lengths.iter().sum::<f64>(), "lengths": lengths,
            })
        })
        .collect()
}

fn listed<K: Kernel>(
    doc: &Document<K>,
    uid: FeatureUid,
    parts: &[Part],
    gone: &[(BodyUid, String)],
) -> Value {
    let mut left_out: Vec<Value> = gone
        .iter()
        .map(|(body, name)| {
            json!({"body": body, "name": name,
                   "reason": "a later feature uses it up"})
        })
        .collect();
    if let Some(record) = doc.wing_structure_record(uid) {
        left_out.extend(
            doc.reference_wing_bodies()
                .into_iter()
                .filter(|body| body.feature == record.source)
                .map(|body| doc.left_out_row(body, REFERENCE_WING)),
        );
    }
    let counted = |part: &Part| part.quantity as f64;
    let unweighed: Vec<&str> = parts
        .iter()
        .filter(|part| part.mass.is_none())
        .map(|part| part.mark.as_str())
        .collect();
    json!({
        "structure": doc.feature(uid).map(|entry| &entry.name),
        "parts": parts.iter().map(part_json).collect::<Vec<_>>(),
        "groups": sheets(parts)
            .iter()
            .map(|(sheet, parts)| group_json(sheet, parts))
            .collect::<Vec<_>>(),
        "stock": lengths_json(parts),
        "totals": {
            "parts": parts.iter().map(|part| part.quantity).sum::<usize>(),
            "volume": parts.iter().map(|part| part.volume * counted(part)).sum::<f64>(),
            // What has no material has no mass: named, not counted as none.
            "mass": parts.iter().filter_map(|part| Some(part.mass? * counted(part))).sum::<f64>(),
            "without_material": unweighed,
        },
        "left_out": left_out,
    })
}

/// The `wing_production` query.
pub(super) fn production_json<K: Kernel>(
    doc: &Document<K>,
    query: &WingProductionQuery,
) -> Result<Value, ApiError> {
    let (parts, gone) = parts(doc, query.uid)?;
    Ok(listed(doc, query.uid, &parts, &gone))
}

/// A field of a CSV file.
fn field(text: &str) -> String {
    if text.contains(['"', ',', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

const HEADER: [&str; 17] = [
    "Mark",
    "Name",
    "Kind",
    "Side",
    "Panel",
    "Quantity",
    "Material",
    "Stock",
    "Section",
    "Thickness (mm)",
    "Length (mm)",
    "Inner end angle (deg)",
    "Outer end angle (deg)",
    "Grain",
    "Mass (g)",
    "File",
    "Note",
];

/// The column of the files' names in the list.
const FILE: usize = 15;

/// A value as the queries name it.
fn word<T: serde::Serialize>(value: &T) -> String {
    match json!(value) {
        Value::String(text) => text.replace('_', " "),
        _ => String::new(),
    }
}

fn row(part: &Part, file: &str) -> Vec<String> {
    let stock = part.stock.as_ref();
    let length = |value: Option<f64>| value.map(millimetres).unwrap_or_default();
    let angle = |end: usize| {
        stock
            .and_then(|stock| stock.end_angles)
            .map(|angles| millimetres(angles[end].to_degrees()))
            .unwrap_or_default()
    };
    vec![
        part.mark.clone(),
        part.name.clone(),
        word(&part.kind),
        word(&part.side),
        part.panel
            .map(|panel| format!("p{panel}"))
            .unwrap_or_default(),
        part.quantity.to_string(),
        part.material
            .as_ref()
            .map(|(_, name)| name.clone())
            .unwrap_or_default(),
        stock.map(|stock| word(&stock.form)).unwrap_or_default(),
        stock.map(size).unwrap_or_default(),
        length(stock.and_then(|stock| stock.thickness)),
        length(stock.and_then(|stock| stock.length)),
        angle(0),
        angle(1),
        stock.map(|stock| word(&stock.grain)).unwrap_or_default(),
        part.mass
            .map(|mass| millimetres(mass * 1000.0))
            .unwrap_or_default(),
        file.to_owned(),
        match &part.output {
            Output::Flat(_) => String::new(),
            Output::Solid(why) => (*why).to_owned(),
        },
    ]
}

/// The files an earlier list in the folder names.
fn listed_files(csv: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut fields: Vec<String> = Vec::new();
    let mut text = String::new();
    let mut quoted = false;
    let mut signs = csv.chars().peekable();
    while let Some(sign) = signs.next() {
        match sign {
            '"' if quoted && signs.peek() == Some(&'"') => {
                signs.next();
                text.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => fields.push(std::mem::take(&mut text)),
            '\r' if !quoted => {}
            '\n' if !quoted => {
                fields.push(std::mem::take(&mut text));
                out.extend(fields.get(FILE).filter(|name| !name.is_empty()).cloned());
                fields.clear();
            }
            sign => text.push(sign),
        }
    }
    out.remove(HEADER[FILE]);
    out
}

fn typed<T: serde::de::DeserializeOwned>(fields: Value) -> Result<T, ApiError> {
    serde_json::from_value(fields).map_err(|e| ApiError(e.to_string()))
}

/// `export_wing_production`.
pub(super) fn export<K: Kernel>(
    doc: &mut Document<K>,
    command: &ExportWingProductionCommand,
) -> Result<Value, ApiError> {
    let folder = Path::new(&command.directory);
    if !folder.is_dir() {
        return Err(ApiError(
            "the folder for the wing's parts is not there: choose one".to_owned(),
        ));
    }
    let (mut parts, _) = parts(doc, command.uid)?;
    if let Some(marks) = &command.marks {
        if let Some(unknown) = marks
            .iter()
            .find(|mark| parts.iter().all(|part| part.mark != **mark))
        {
            return Err(ApiError(format!(
                "the wing has no part with the mark {unknown}"
            )));
        }
        parts.retain(|part| marks.contains(&part.mark));
    }
    let structure = doc
        .feature(command.uid)
        .map(|entry| file_name_part(&entry.name))
        .unwrap_or_default();
    let named = |part: &Part| {
        let extension = match part.output {
            Output::Flat(_) => "dxf",
            Output::Solid(_) => "step",
        };
        format!("{structure} {}.{extension}", part.mark)
    };
    let list = format!("{structure} Parts.csv");
    let names: Vec<String> = parts.iter().map(named).collect();
    if !command.replace
        && let Some(there) = names
            .iter()
            .chain([&list])
            .find(|name| folder.join(name).exists())
    {
        return Err(ApiError(format!(
            "{there} is already in the folder: choose another folder, or let the files be replaced"
        )));
    }
    let earlier = std::fs::read_to_string(folder.join(&list))
        .map(|csv| listed_files(&csv))
        .unwrap_or_default();
    let path = |name: &str| -> Result<String, ApiError> {
        folder
            .join(name)
            .into_os_string()
            .into_string()
            .map_err(|_| ApiError("the folder's name is not readable as text".to_owned()))
    };
    let mut files = Vec::with_capacity(parts.len() + 1);
    for (part, name) in parts.iter().zip(&names) {
        let kind = match &part.output {
            Output::Flat(face) => {
                let flat: CutSheetCommand = typed(json!({
                    "cmd": "export_face_dxf", "path": path(name)?, "body": part.body,
                    "face": face.to_string(), "units": "mm", "label": part.mark,
                }))?;
                doc.run_cut_sheet_command(flat)?;
                "dxf"
            }
            Output::Solid(_) => {
                let solid: ExportCommand = typed(json!({
                    "path": path(name)?, "format": "step", "unit": "mm",
                    "bodies": [part.body], "coordinates": "component",
                }))?;
                doc.export_command(solid)?;
                "step"
            }
        };
        files.push(json!({"name": name, "kind": kind, "mark": part.mark, "body": part.body}));
    }
    let mut csv = HEADER.map(field).join(",");
    csv.push_str("\r\n");
    for (part, name) in parts.iter().zip(&names) {
        let line: Vec<String> = row(part, name).iter().map(|text| field(text)).collect();
        csv.push_str(&line.join(","));
        csv.push_str("\r\n");
    }
    std::fs::write(folder.join(&list), csv)
        .map_err(|e| ApiError(format!("cannot write {list}: {e}")))?;
    files.push(json!({"name": list, "kind": "list"}));
    // What an earlier export wrote for parts that are gone stays there, and
    // is told: a file of the user's folder is never deleted.
    let stale: Vec<&String> = earlier
        .iter()
        .filter(|name| !names.contains(name) && folder.join(name).is_file())
        .collect();
    let mut warnings: Vec<String> = Vec::new();
    if !stale.is_empty() && command.marks.is_none() {
        warnings.push(format!(
            "The folder still has files of parts that the wing no longer has: {}. Remove them \
             before you cut.",
            stale
                .iter()
                .map(|name| name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    Ok(json!({
        "directory": command.directory,
        "files": files,
        "stale": if command.marks.is_none() { stale } else { Vec::new() },
        "warnings": warnings,
    }))
}

/// The grain of a part along the longer or the shorter side of its outline.
fn nest_grain(part: &Part) -> &'static str {
    let grain = part.stock.as_ref().and_then(|stock| stock.grain);
    match (part.kind, grain) {
        // A rib is longest along the chord, a web along the span.
        (PartKind::Rib, Some(Grain::Chord)) => "length",
        (PartKind::Rib, Some(Grain::Span)) => "width",
        (_, Some(Grain::Span)) => "length",
        (_, Some(Grain::Chord)) => "width",
        (_, Some(Grain::Diagonal) | None) => "free",
    }
}

/// `nest_wing_production`: every group's nest or none, in one undo step.
pub(super) fn nest_groups<K: Kernel>(
    doc: &mut Document<K>,
    command: &NestWingProductionCommand,
) -> Result<Value, ApiError> {
    doc.taken_back_if_failed(|doc| {
        let depth = doc.undo_depth();
        let answer = nested_groups(doc, command)?;
        doc.merge_undo(depth, "Nest Wing Parts");
        Ok(answer)
    })
}

/// A group nested before is nested again, and a nest of a group that is gone
/// goes with it.
fn nested_groups<K: Kernel>(
    doc: &mut Document<K>,
    command: &NestWingProductionCommand,
) -> Result<Value, ApiError> {
    let (parts, _) = parts(doc, command.uid)?;
    let structure = doc
        .feature(command.uid)
        .map(|entry| entry.name.clone())
        .unwrap_or_default();
    let groups = sheets(&parts);
    if groups.is_empty() {
        return Err(ApiError(
            "the wing structure has no flat parts to nest".to_owned(),
        ));
    }
    let known: BTreeMap<String, u64> = nest::nests_json(doc)["nests"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|nest| Some((nest["name"].as_str()?.to_owned(), nest["id"].as_u64()?)))
        .collect();
    let mut nests = Vec::with_capacity(groups.len());
    let mut names = BTreeSet::new();
    for (sheet, of) in &groups {
        let material = of
            .first()
            .and_then(|part| part.material.as_ref())
            .map_or("no material", |(_, name)| name.as_str());
        let grain = sheet
            .2
            .map(|grain| format!(", grain {}", word(&grain)))
            .unwrap_or_default();
        let name = format!(
            "{structure}: {material} {} mm{grain}",
            millimetres(sheet.1 as f64 / 1000.0)
        );
        let bodies: Vec<Value> = of
            .iter()
            .map(|part| {
                let mut one = json!({
                    "body": part.body, "count": part.quantity, "grain": nest_grain(part),
                });
                if let Output::Flat(face) = &part.output {
                    one["face"] = json!(face.to_string());
                }
                one
            })
            .collect();
        let mut fields = json!({
            "cmd": "nest_parts",
            "name": name,
            "parts": bodies,
            "stocks": [{"kind": "rectangle", "width": command.width, "height": command.height}],
        });
        if let Some(id) = known.get(&name) {
            fields["nest"] = json!(id);
        }
        for (key, value) in [("spacing", &command.spacing), ("edge", &command.edge)] {
            if let Some(value) = value {
                fields[key] = value.clone();
            }
        }
        let mut nested = nest::run(doc, typed(fields)?)?;
        nested["name"] = json!(name);
        nested["marks"] = json!(of.iter().map(|part| &part.mark).collect::<Vec<_>>());
        nests.push(nested);
        names.insert(name);
    }
    let own = format!("{structure}: ");
    let mut removed = Vec::new();
    for (name, id) in known {
        if name.starts_with(&own) && !names.contains(&name) {
            nest::run(doc, typed(json!({"cmd": "delete_nest", "nest": id}))?)?;
            removed.push(name);
        }
    }
    Ok(json!({"nests": nests, "removed": removed}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(key: &str, side: PartSide) -> StructurePart {
        serde_json::from_value(json!({
            "body": "F2.b1", "kind": "rib", "key": key, "name": "Rib 1", "side": side,
        }))
        .unwrap()
    }

    /// A mark is the part's own key, whatever its place in the list, and the
    /// two halves' parts have different ones.
    #[test]
    fn a_mark_is_the_key_with_its_side() {
        assert_eq!(mark(&part("r1:p1.3", PartSide::Left)), "R1-P1.3-L");
        assert_eq!(mark(&part("r1:p1.3:m", PartSide::Right)), "R1-P1.3-R");
        assert_eq!(mark(&part("r1:root", PartSide::Both)), "R1-ROOT");
        assert_eq!(mark(&part("r1:p1+", PartSide::Left)), "R1-P1B-L");
    }

    /// The files of an earlier list are found again, also behind a name with
    /// a comma and quotation marks in it.
    #[test]
    fn an_earlier_list_tells_its_files() {
        let mut line = vec![String::new(); HEADER.len()];
        line[1] = "Rib \"A\", front".to_owned();
        line[FILE] = "Wing R1-ROOT.dxf".to_owned();
        let csv = [
            HEADER.map(field).join(","),
            line.iter()
                .map(|text| field(text))
                .collect::<Vec<_>>()
                .join(","),
            String::new(),
        ]
        .join("\r\n");
        assert_eq!(
            listed_files(&csv),
            BTreeSet::from(["Wing R1-ROOT.dxf".to_owned()])
        );
    }

    #[test]
    fn a_length_has_no_empty_places() {
        assert_eq!(millimetres(12.0), "12");
        assert_eq!(millimetres(0.15), "0.15");
        assert_eq!(millimetres(1.234_56), "1.235");
        assert_eq!(millimetres(-0.000_01), "0");
    }
}
