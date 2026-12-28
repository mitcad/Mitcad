// SPDX-License-Identifier: MIT
//! Shop drawings of the wooden parts (mitcad#2604, step 5;
//! `reference/drawing-views.md`, "Shop drawings"): `add_shop_drawings`
//! makes a drawing with a sheet per part, one undo step.
//!
//! The parts are the bodies given, else every BUILD panel's bodies,
//! every body a Wood Joint joins and every body of wood or a wood-based
//! panel (a Casework's panels), in that order, each once. Each sheet,
//! named after its part, has a base view
//! looking at the part's largest face (along its thinnest extent in its
//! own coordinates, its longest side across the sheet), the views right of
//! it and above it, which show the dados, grooves and tongues on its
//! edges, the drawing's automatic dimensions, and notes: the part's size,
//! its material, its grain and edge banding (a BUILD panel's, as the cut
//! list gives them) and the joints it is in.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::{ApiError, DocumentApi, DocumentCrateOps};
use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::material::{MaterialClass, material_class};
use mitcad_model::transform::Transform;
use mitcad_model_build::BuildRole;
use mitcad_model_build::prelude::*;

/// `add_shop_drawings`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AddShopDrawings {
    /// The parts (body uids); left out: every panel and every body a Wood
    /// Joint joins.
    #[serde(default)]
    bodies: Option<Vec<String>>,
    /// The drawing's name (`add_drawing`'s: the next free `Drawing<n>`).
    #[serde(default)]
    name: Option<String>,
}

/// The height of a note's text (mm on the sheet) and the step between its
/// lines.
const NOTE_HEIGHT: f64 = 3.5;
const NOTE_STEP: f64 = 6.0;
/// Where a sheet's notes start: its lower left, above the frame.
const NOTE_AT: [f64; 2] = [20.0, 70.0];

/// A part to draw.
struct Part {
    body: BodyUid,
    name: String,
    lines: Vec<String>,
}

/// A text a kind of joint is written as: its words.
fn kind_words(kind: &Value) -> String {
    kind.as_str().unwrap_or("joint").replace('_', " ")
}

/// The unit vector of axis `k`.
fn axis(k: usize) -> [f64; 3] {
    let mut v = [0.0; 3];
    v[k] = 1.0;
    v
}

/// A length in mm as a sheet's note writes it.
fn mm(value: f64) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    if (rounded - rounded.round()).abs() < 1e-9 {
        format!("{rounded:.0}")
    } else {
        format!("{rounded:.1}")
    }
}

pub(crate) fn add<K: Kernel>(
    doc: &mut Document<K>,
    c: &AddShopDrawings,
) -> Result<Value, ApiError> {
    let parts = parts(doc, c)?;
    if parts.is_empty() {
        return Err(ApiError(
            "the design has no panels or parts joined by wood joints to draw".into(),
        ));
    }
    doc.all_or_nothing(|doc| {
        let depth = doc.undo_depth();
        let mut add_drawing = json!({"cmd": "add_drawing", "annotations": {"dimensions": true}});
        if let Some(name) = &c.name {
            add_drawing["name"] = json!(name);
        }
        let made = doc.run_command(add_drawing)?;
        let drawing = made["drawing"].clone();
        let drawing_name = made["name"].as_str().unwrap_or("Drawing").to_owned();
        let mut sheets = Vec::with_capacity(parts.len());
        for (index, part) in parts.iter().enumerate() {
            let sheet = if index == 0 {
                doc.run_command(json!({"cmd": "edit_drawing_sheet", "drawing": drawing,
                    "sheet": 0, "name": part.name}))?;
                0
            } else {
                let added = doc.run_command(json!({"cmd": "add_drawing_sheet",
                    "drawing": drawing, "name": part.name}))?;
                added["sheet"].as_u64().unwrap_or(index as u64) as usize
            };
            let (toward_eye, x_axis) = facing(doc, part.body)
                .ok_or_else(|| ApiError("a part has no shape to draw".into()))?;
            let base = doc.run_command(json!({"cmd": "add_drawing_view", "drawing": drawing,
                "sheet": sheet, "type": "base",
                "direction": {"toward_eye": toward_eye, "x_axis": x_axis},
                "subject": {"type": "bodies", "bodies": [{"body": part.body}]}}))?;
            let base_view = base["view"].clone();
            let mut views = vec![base_view.clone()];
            for side in ["right", "above"] {
                let view = doc.run_command(json!({"cmd": "add_drawing_view",
                    "drawing": drawing, "sheet": sheet, "type": "projected",
                    "parent": base_view, "side": side}))?;
                views.push(view["view"].clone());
            }
            for (k, line) in part.lines.iter().enumerate() {
                doc.run_command(json!({"cmd": "add_drawing_annotation", "drawing": drawing,
                    "type": "text", "sheet": sheet,
                    "at": [NOTE_AT[0], NOTE_AT[1] - NOTE_STEP * k as f64],
                    "text": line, "height": NOTE_HEIGHT}))?;
            }
            sheets.push(json!({"sheet": sheet, "body": part.body, "name": part.name,
                "views": views, "notes": part.lines}));
        }
        doc.merge_undo(depth, &format!("Shop Drawings {drawing_name}"));
        Ok(json!({"drawing": drawing, "name": drawing_name, "sheets": sheets}))
    })
}

/// The way a view looks at a body's largest face, in the design: towards
/// the eye along its thinnest extent, its longest side across the sheet
/// (each an axis of its component, turned by where the component is
/// placed). None for a body without a shape or a box.
fn facing<K: Kernel>(doc: &Document<K>, body: BodyUid) -> Option<([f64; 3], [f64; 3])> {
    let shape = doc.body_shape(body)?;
    let b = doc.kernel().bounding_box(shape).ok()??;
    let size: [f64; 3] = std::array::from_fn(|i| b.max[i] - b.min[i]);
    let mut order = [0usize, 1, 2];
    order.sort_by(|&p, &q| size[p].total_cmp(&size[q]));
    let placement = doc
        .body_component(body)
        .filter(|c| !c.is_root())
        .and_then(|c| doc.assembly().paths_to(c).into_iter().next())
        .map_or(Transform::IDENTITY, |path| doc.path_transform(&path));
    Some((
        placement.apply_vector(axis(order[0])),
        placement.apply_vector(axis(order[2])),
    ))
}

/// The parts and their notes.
fn parts<K: Kernel>(doc: &Document<K>, c: &AddShopDrawings) -> Result<Vec<Part>, ApiError> {
    let names: BTreeMap<BodyUid, String> = doc
        .bodies()
        .iter()
        .map(|b| (b.uid, b.name.clone()))
        .collect();
    // The BUILD panels' rows of the cut list, by component: size as cut,
    // grain, material, joinery, edge banding.
    let list: Value = doc
        .query(r#"{"query": "build_cut_list"}"#)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    let mut rows: BTreeMap<String, Value> = BTreeMap::new();
    for row in list["sheets"].as_array().into_iter().flatten() {
        for component in row["components"].as_array().into_iter().flatten() {
            if let Some(component) = component.as_str() {
                rows.insert(component.to_owned(), row.clone());
            }
        }
    }
    // The Wood Joints: each body's joints, in the timeline's order.
    let mut joints: BTreeMap<BodyUid, Vec<String>> = BTreeMap::new();
    let mut joined: Vec<BodyUid> = Vec::new();
    for entry in doc.features() {
        let FeatureDef::WoodJoint(def) = &entry.def else {
            continue;
        };
        if entry.suppressed {
            continue;
        }
        let kind = kind_words(&json!(def.kind));
        let name = |b: BodyUid| names.get(&b).cloned().unwrap_or_else(|| b.to_string());
        joints
            .entry(def.body)
            .or_default()
            .push(format!("{kind} into {}", name(def.other)));
        joints
            .entry(def.other)
            .or_default()
            .push(format!("{kind} for {}", name(def.body)));
        joined.push(def.body);
        joined.push(def.other);
    }
    let wanted: Vec<BodyUid> = match &c.bodies {
        Some(given) => given
            .iter()
            .map(|text| {
                text.parse::<BodyUid>()
                    .ok()
                    .filter(|b| doc.body_shape(*b).is_some())
                    .ok_or_else(|| ApiError("a body given is not in the design".into()))
            })
            .collect::<Result<_, _>>()?,
        None => {
            let mut all = Vec::new();
            for info in doc.build_parts_info() {
                if info.meta.role == BuildRole::Panel {
                    all.extend(doc.component_bodies(info.component));
                }
            }
            all.extend(joined);
            // Every body of wood or a wood-based panel (a Casework's
            // bottom and lid, held in grooves, too).
            for b in doc.physical_bodies() {
                if material_class(doc.body_material(b.uid, None).0) == MaterialClass::Wood {
                    all.push(b.uid);
                }
            }
            all
        }
    };
    let mut seen = BTreeSet::new();
    let mut parts = Vec::new();
    for body in wanted {
        if !seen.insert(body) || doc.body_shape(body).is_none() {
            continue;
        }
        let component = doc.body_component(body);
        let row = component.and_then(|c| rows.get(&c.to_string()));
        let name = match (row, component) {
            (Some(_), Some(c)) => doc
                .assembly()
                .component(c)
                .map(|d| d.name.clone())
                .unwrap_or_else(|| names.get(&body).cloned().unwrap_or_default()),
            _ => names
                .get(&body)
                .cloned()
                .unwrap_or_else(|| body.to_string()),
        };
        let mut lines = vec![name.clone()];
        match row {
            Some(row) => {
                lines.push(format!(
                    "Size as cut: {} x {} x {} mm",
                    mm(row["width"].as_f64().unwrap_or(f64::NAN)),
                    mm(row["height"].as_f64().unwrap_or(f64::NAN)),
                    mm(row["thickness"].as_f64().unwrap_or(f64::NAN))
                ));
                let material = &row["material"];
                let material = material["species"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .or_else(|| material["product"].as_str())
                    .unwrap_or("");
                if !material.is_empty() {
                    lines.push(format!("Material: {material}"));
                }
                lines.push(
                    if row["grain"] == "height" {
                        "Grain: along its height"
                    } else {
                        "Grain: along its width"
                    }
                    .to_owned(),
                );
                if let Some(banding) = row["edge_banding"].as_object() {
                    let edges: Vec<String> = banding["edges"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(|e| e.replace('_', " "))
                        .collect();
                    lines.push(format!(
                        "Edge banding: {}, {} mm; size before banding {} x {} mm",
                        edges.join(", "),
                        mm(banding["thickness"].as_f64().unwrap_or(f64::NAN)),
                        mm(row["cut_width"].as_f64().unwrap_or(f64::NAN)),
                        mm(row["cut_height"].as_f64().unwrap_or(f64::NAN))
                    ));
                }
                for cut in row["machining"].as_array().into_iter().flatten() {
                    let size: Vec<String> = cut["size"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_f64)
                        .map(mm)
                        .collect();
                    lines.push(format!(
                        "{} {} mm",
                        kind_words(&cut["kind"]),
                        size.join(" x ")
                    ));
                }
            }
            None => {
                if let Some(shape) = doc.body_shape(body)
                    && let Ok(Some(b)) = doc.kernel().bounding_box(shape)
                {
                    let mut size: [f64; 3] = std::array::from_fn(|i| b.max[i] - b.min[i]);
                    size.sort_by(|p, q| q.total_cmp(p));
                    lines.push(format!(
                        "Size: {} x {} x {} mm",
                        mm(size[0]),
                        mm(size[1]),
                        mm(size[2])
                    ));
                }
            }
        }
        if let Some(own) = joints.get(&body) {
            lines.push(format!("Joints: {}", own.join("; ")));
        }
        parts.push(Part { body, name, lines });
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_and_kinds_are_written_in_words() {
        assert_eq!(mm(18.0), "18");
        assert_eq!(mm(18.04), "18");
        assert_eq!(mm(6.1), "6.1");
        assert_eq!(kind_words(&json!("tongue_and_groove")), "tongue and groove");
        assert_eq!(kind_words(&Value::Null), "joint");
        assert_eq!(axis(1), [0.0, 1.0, 0.0]);
    }
}
