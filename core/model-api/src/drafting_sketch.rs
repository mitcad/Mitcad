// SPDX-License-Identifier: MIT
//! Sketch interop of 2D drafting as JSON (mitcad#4754; `reference/drafting.md` "2D
//! drafting: sketch interop"): the command `drafting_from_sketch` copies a
//! sketch's curves into a drawing's space, `drafting_to_sketch` pastes a
//! drafting clip into a sketch through the sketch's own DXF import, each
//! one undo step, and the query `drafting_clip_outline` gives a clip's
//! curves as polylines for the sketch's Paste preview. The `sketch_fragment`
//! query's `clip` (the same curves as a drafting clip) is made here too.
//!
//! The mapping is the drafting crate's (`mitcad_drafting::sketch_interop`):
//! a sketch's curves as lines, circles, arcs, ellipses, splines and points
//! on the layers `0` and `construction`, in millimeters; a clip's entities
//! as the `mitcad_dxf` drawing the sketch's DXF import takes. Nothing is
//! constrained or kept linked: the copies are plain geometry. A sketch's
//! construction curves and points and its center lines carry MitCad's mark
//! into the drawing, and an entity with it goes back into a sketch as what
//! it was (mitcad#5190); the layer `construction` alone means nothing.

use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::sketch::{report_json, with_shown_texts};
use mitcad_model::drafting::Handle;
use mitcad_model::drafting::clipboard::{self, Clip};
use mitcad_model::drafting::sketch_interop::{self, SketchPiece, SketchRole};
use mitcad_model::features::{FeatureDef, SketchOutput};
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::sketch::clipboard::copy;
use mitcad_model::sketch::dxf::DxfRole;
use mitcad_model::sketch::modify::Item;
use mitcad_model::sketch::{Entity, EntityKind};
use mitcad_model::{Document, EntityUid};

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingSketchCommand {
        "drafting_from_sketch" => FromSketch {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// A sheet (from 0): its paper space; else the model space.
            #[serde(default)]
            sheet: Option<usize>,
            /// The 2D sketch.
            sketch: FeatureUid,
            /// Its points, curves and texts to copy (`p3`, `c4`, `t5`);
            /// every curve, point and text but the axes and the origin
            /// when left out.
            #[serde(default)]
            items: Option<Vec<String>>,
            /// Where the base point goes (the first item's first point,
            /// or the sketch's origin for the whole sketch); at the base
            /// point itself when left out, so the sketch's coordinates.
            #[serde(default)]
            at: Option<[f64; 2]>,
        },
        "drafting_to_sketch" => ToSketch {
            /// The 2D sketch.
            sketch: FeatureUid,
            /// The clip, as `drafting_copy` or the command line's copy
            /// gave it.
            clip: Value,
            /// Where its base point goes, in millimeters of the sketch;
            /// at the base point itself when left out.
            #[serde(default)]
            at: Option<[f64; 2]>,
        },
    }
}

/// The `drafting_clip_outline` query: a clip as the sketch's Paste
/// preview draws it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingClipOutlineQuery {
    /// The clip, as `drafting_copy` or the command line's copy gave it.
    clip: Value,
}

/// A sketch's `entities` and texts (those `text` keeps) as pieces of a
/// clip: curves as the sketch solved them, the points no curve of them
/// uses, and the texts' glyph outlines as curves. A construction curve or
/// point is construction geometry, a center line a center line.
fn sketch_pieces(
    output: Option<&SketchOutput>,
    entities: &[&Entity],
    text: impl Fn(EntityUid) -> bool,
) -> Vec<SketchPiece> {
    let used: BTreeSet<EntityUid> = entities.iter().flat_map(|e| e.kind.points()).collect();
    let mut pieces = Vec::new();
    for e in entities {
        let centerline = matches!(
            e.kind,
            EntityKind::Line {
                centerline: true,
                ..
            }
        );
        let construction = e.construction;
        match &e.kind {
            EntityKind::Point { at } => {
                if !used.contains(&e.id) {
                    let at = output
                        .and_then(|o| o.solved.points.get(&e.id))
                        .copied()
                        .unwrap_or(*at);
                    pieces.push(SketchPiece::Point { at, construction });
                }
            }
            _ => {
                if let Some(curve) = output.and_then(|o| o.solved.curves.get(&e.id)) {
                    pieces.push(if centerline && !construction {
                        SketchPiece::CenterLine {
                            curve: curve.clone(),
                        }
                    } else {
                        SketchPiece::Curve {
                            curve: curve.clone(),
                            construction: construction || centerline,
                        }
                    });
                }
            }
        }
    }
    if let Some(output) = output {
        for outline in output.texts.iter().filter(|t| text(t.id)) {
            for contour in &outline.contours {
                for part in &contour.parts {
                    pieces.push(SketchPiece::Curve {
                        curve: part.clone(),
                        construction: false,
                    });
                }
            }
        }
    }
    pieces
}

/// The `clip` of a `sketch_fragment` answer: the copied entities and texts
/// as a drafting clip with the fragment's base point, which a drawing's
/// PasteClip pastes; None when nothing of them is a drafting entity.
pub(super) fn fragment_clip(
    output: Option<&SketchOutput>,
    entities: &[Entity],
    texts: &[EntityUid],
    base: [f64; 2],
) -> Option<Value> {
    let entities: Vec<&Entity> = entities.iter().filter(|e| e.axis.is_none()).collect();
    let pieces = sketch_pieces(output, &entities, |id| texts.contains(&id));
    let clip = sketch_interop::sketch_clip(&pieces, base).ok()?;
    serde_json::to_value(&clip).ok()
}

/// The clip of a sketch's `items`, or of all its curves, points and texts
/// but the axes and the origin, with its base point.
pub(super) fn sketch_of<K: Kernel>(
    doc: &Document<K>,
    sketch: FeatureUid,
    items: Option<&[String]>,
) -> Result<(String, Clip), ApiError> {
    let entry = doc
        .feature(sketch)
        .ok_or_else(|| ApiError(format!("feature {sketch} does not exist")))?;
    let FeatureDef::Sketch(def) = &entry.def else {
        return Err(ApiError(match &entry.def {
            FeatureDef::SpatialSketch(_) => {
                "A 3D sketch's curves cannot be copied into a drawing: copy a 2D sketch's"
                    .to_owned()
            }
            _ => format!("{} is not a sketch", entry.name),
        }));
    };
    // Linked projections where their sources are now.
    let followed = doc.followed_sketch(sketch, def);
    let def = followed.as_ref().unwrap_or(def);
    let output = doc.sketch_output(sketch);
    let (pieces, base) = match items {
        Some(items) => {
            let items = items
                .iter()
                .map(|i| i.parse::<Item>())
                .collect::<Result<Vec<_>, _>>()
                .map_err(ApiError)?;
            let fragment = copy(def, doc.parameters(), sketch, &items).map_err(ApiError)?;
            let entities: Vec<&Entity> = fragment
                .entities
                .iter()
                .filter(|e| e.axis.is_none())
                .collect();
            let texts: Vec<EntityUid> = fragment.texts.iter().map(|t| t.id).collect();
            let pieces = sketch_pieces(output, &entities, |id| texts.contains(&id));
            (pieces, fragment.base)
        }
        None => {
            let origin = mitcad_model::sketch::axes::origin_point(def);
            let entities: Vec<&Entity> = def
                .entities
                .iter()
                .filter(|e| e.axis.is_none() && Some(e.id) != origin)
                .collect();
            (sketch_pieces(output, &entities, |_| true), [0.0, 0.0])
        }
    };
    if pieces.is_empty() {
        return Err(ApiError(format!(
            "{} has no curves, points or texts to copy",
            entry.name
        )));
    }
    let clip = sketch_interop::sketch_clip(&pieces, base).map_err(ApiError)?;
    Ok((entry.name.clone(), clip))
}

/// Runs a command of this family.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingSketchCommand,
) -> Result<Value, ApiError> {
    match command {
        DraftingSketchCommand::FromSketch {
            drawing,
            sheet,
            sketch,
            items,
            at,
        } => from_sketch(doc, &drawing, sheet, sketch, items.as_deref(), at),
        DraftingSketchCommand::ToSketch { sketch, clip, at } => to_sketch(doc, sketch, clip, at),
    }
}

/// `drafting_from_sketch`: the pasted entities' `handles` in draw order
/// and how many curves were `left_out`.
fn from_sketch<K: Kernel>(
    doc: &mut Document<K>,
    drawing: &str,
    sheet: Option<usize>,
    sketch: FeatureUid,
    items: Option<&[String]>,
    at: Option<[f64; 2]>,
) -> Result<Value, ApiError> {
    let (name, clip) = sketch_of(doc, sketch, items)?;
    let old = doc.find_drawing(drawing)?;
    let uid = old.uid;
    let space = match sheet.and_then(|si| old.sheets.get(si)) {
        Some(s) => format!("the paper space of {}", s.name),
        None => "the model space".to_owned(),
    };
    let label = format!("Copy {name} into {space} of {}", old.name);
    let mut changed = old.clone();
    // The space made when it has none yet.
    changed.space_mut(sheet).map_err(ApiError)?;
    let id = changed.space_id(sheet).map_err(ApiError)?;
    let drafting = changed.drafting_for_commands().map_err(ApiError)?;
    let handles =
        clipboard::paste(drafting, &id, &clip, at.unwrap_or(clip.base)).map_err(ApiError)?;
    doc.set_drawing(uid, label, changed)?;
    let handles: Vec<String> = handles.iter().map(Handle::to_string).collect();
    Ok(json!({"drawing": uid, "handles": handles, "left_out": clip.left_out}))
}

/// The sketch's DXF import's role of a piece of a clip (mitcad#5190).
fn dxf_role(role: SketchRole) -> DxfRole {
    match role {
        SketchRole::Profile => DxfRole::Profile,
        SketchRole::Construction => DxfRole::Construction,
        SketchRole::CenterLine => DxfRole::CenterLine,
    }
}

/// `drafting_to_sketch`: the sketch edit's report (`report_json`) with
/// what it `made` (curves, points and texts, to select), how many
/// `curves`, `points` and texts (`text_count`) came, of them how many
/// `construction` curves, `center_lines` and `construction_points`
/// (mitcad#5190), how many of the clip's entities a sketch has no place
/// for (`left_out`), what the import `skipped` (each with its place, for
/// agents) and `warnings` in words.
fn to_sketch<K: Kernel>(
    doc: &mut Document<K>,
    sketch: FeatureUid,
    clip: Value,
    at: Option<[f64; 2]>,
) -> Result<Value, ApiError> {
    let clip = Clip::from_json(clip).map_err(ApiError)?;
    let flat = sketch_interop::clip_drawing(&clip);
    if flat.drawing.entities.is_empty() {
        return Err(ApiError(
            "These drafting entities have nothing a sketch can hold: hatches, dimensions, \
             leaders and the like stay in the drawing"
                .to_owned(),
        ));
    }
    let at = at.unwrap_or(flat.base);
    let by = [at[0] - flat.base[0], at[1] - flat.base[1]];
    let roles: Vec<DxfRole> = flat.roles.iter().map(|r| dxf_role(*r)).collect();
    let (inserted, report) = doc.edit_sketch(sketch, "Paste into {sketch}", |edit| {
        mitcad_model::sketch::dxf::insert_drawing_as(edit, &flat.drawing, by, &roles)
    })?;
    let def = match doc.feature(sketch).map(|entry| &entry.def) {
        Some(FeatureDef::Sketch(def)) => Some(def),
        _ => None,
    };
    let mut value = report_json(&report, def);
    let mut made: Vec<Value> = value["entities"].as_array().cloned().unwrap_or_default();
    if let Some(texts) = value["texts"].as_array() {
        made.extend(texts.iter().cloned());
    }
    // In words for a person; which ones and why in `skipped`.
    let mut warnings: Vec<Value> = value["warnings"].as_array().cloned().unwrap_or_default();
    match inserted.skipped.len() {
        0 => {}
        1 => warnings.push(json!(
            "1 pasted entity could not be made into sketch geometry"
        )),
        n => warnings.push(json!(format!(
            "{n} pasted entities could not be made into sketch geometry"
        ))),
    }
    value["made"] = json!(made);
    value["curves"] = json!(inserted.curves);
    value["points"] = json!(inserted.points);
    value["text_count"] = json!(inserted.texts);
    value["construction"] = json!(inserted.construction);
    value["center_lines"] = json!(inserted.center_lines);
    value["construction_points"] = json!(inserted.construction_points);
    value["left_out"] = json!(flat.left_out);
    value["skipped"] = json!(inserted.skipped);
    if !warnings.is_empty() {
        value["warnings"] = json!(warnings);
    }
    // `warning_messages` beside them in plain words, as a sketch
    // command's (mitcad#1612), which the application shows.
    Ok(with_shown_texts(value))
}

/// The points of a circle, closed, for a preview.
fn circle_points(center: [f64; 2], radius: f64) -> Vec<[f64; 2]> {
    const STEPS: usize = 64;
    (0..=STEPS)
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / STEPS as f64;
            [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
        })
        .collect()
}

/// A drawing's lines, arcs and curves as polylines, for a preview.
pub(super) fn polylines(drawing: &mitcad_dxf::Drawing) -> Vec<Vec<[f64; 2]>> {
    use mitcad_dxf::Geometry;
    let xy = |p: mitcad_dxf::Point2| [p.x, p.y];
    drawing
        .entities
        .iter()
        .filter_map(|entity| match &entity.geometry {
            Geometry::Point(_) | Geometry::Text(_) => None,
            Geometry::Circle { center, radius } => Some(circle_points(xy(*center), *radius)),
            other => Some(other.extent_points().into_iter().map(xy).collect()),
        })
        .collect()
}

/// Runs `drafting_clip_outline`: the clip's `base` point, the `outline` of
/// what a sketch takes of it as profile geometry as polylines and its lone
/// `points`, the same of what it takes as construction geometry and center
/// lines (`construction`, `construction_points`; mitcad#5190), all in
/// millimeters, the clip's coordinates scaled from its unit, how many
/// `entities` that is and how many a sketch has no place for
/// (`left_out`).
pub(crate) fn clip_outline<K: Kernel>(
    _doc: &Document<K>,
    query: &DraftingClipOutlineQuery,
) -> Result<Value, ApiError> {
    use mitcad_dxf::Geometry;
    let clip = Clip::from_json(query.clip.clone()).map_err(ApiError)?;
    let flat = sketch_interop::clip_drawing(&clip);
    let xy = |p: mitcad_dxf::Point2| [p.x, p.y];
    let mut outline: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut points: Vec<[f64; 2]> = Vec::new();
    let mut construction: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut construction_points: Vec<[f64; 2]> = Vec::new();
    for (index, entity) in flat.drawing.entities.iter().enumerate() {
        let role = flat.roles.get(index).copied().unwrap_or_default();
        let (outline, points) = if role.is_construction() {
            (&mut construction, &mut construction_points)
        } else {
            (&mut outline, &mut points)
        };
        match &entity.geometry {
            Geometry::Point(p) => points.push(xy(*p)),
            Geometry::Circle { center, radius } => {
                outline.push(circle_points(xy(*center), *radius));
            }
            // A text's box along its baseline, as wide as its characters
            // at a usual aspect.
            Geometry::Text(t) => {
                let width = 0.6 * t.height * t.content.chars().count().max(1) as f64;
                let (s, c) = t.rotation.sin_cos();
                let p = xy(t.position);
                let along = [c * width, s * width];
                let up = [-s * t.height, c * t.height];
                outline.push(vec![
                    p,
                    [p[0] + along[0], p[1] + along[1]],
                    [p[0] + along[0] + up[0], p[1] + along[1] + up[1]],
                    [p[0] + up[0], p[1] + up[1]],
                    p,
                ]);
            }
            other => outline.push(other.extent_points().into_iter().map(xy).collect()),
        }
    }
    Ok(json!({
        "base": flat.base,
        "outline": outline,
        "points": points,
        "construction": construction,
        "construction_points": construction_points,
        "entities": flat.drawing.entities.len(),
        "left_out": flat.left_out,
    }))
}
