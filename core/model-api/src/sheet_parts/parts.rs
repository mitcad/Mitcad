// SPDX-License-Identifier: MIT
//! `sheet.parts_from_sketch` (mitcad#5795, steps 2 and 4 to 6; reference
//! `sheet-metal.md`, "Insert Sheet Parts"): each chosen profile of the
//! source sketch (an outline with its holes) becomes a sheet part in a
//! component of its own, as one undo step:
//!
//! - the component, named by the text inside the outline (else its layer
//!   and a number), placed where the drawing has the part on the source
//!   sketch's plane: its origin at the lower left corner of the part's box;
//! - in it a sketch of the part's loops on its XY plane (each segment as
//!   the profile has it, a piece of a longer curve too), Sheet Rules whose
//!   thickness is the layer's shared parameter (`Thickness_<layer>`), the
//!   layer's material on the component, and a Face of the loops;
//! - the bend lines inside its outline as construction lines of its sketch
//!   (they divide no region) and a Fold along each, its stationary side
//!   and angle as given; refused on a part whose process does not fold
//!   (Laser Sheet: a Kerf Bend is the way there);
//! - parts of the same shape (turned, moved or mirrored, within 0.01 mm),
//!   layer and settings, without bend lines, are one component with an
//!   occurrence at each place unless `same_shapes` is false, so that the
//!   Bill of Materials counts them;
//! - with `keep_layout`, a cut sheet with each part at its place in the
//!   drawing (seen along its top face, a folded part's Flat Pattern seen
//!   from its back, which is the blank as drawn) and, for the flat parts of
//!   each thickness, a CAM nest with the same places (`nest_parts`'
//!   `places`), also when the source sketch is in a component below the
//!   top one. The components stay free to move and join.
//!
//! The source sketch is hidden; with `with_source_step` the source step
//! (`sheet.insert_source`) and this one are one undo step. A feature that
//! fails refuses the whole command, nothing of it kept.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Value, json};

use super::shapes::{self, P2, Placement2, SAME_SHAPE};
use super::source::SOURCE_LABEL;
use crate::cut_sheets::nest::placed_by;
use crate::sketch::{SketchCommand, SketchOps};
use crate::{ApiError, DocumentCrateOps};
use mitcad_dxf::{Drawing, Geometry, Point2, Units};
use mitcad_model::cam::nest::{NestPart, NestPlace, PartGrain};
use mitcad_model::expr::Unit;
use mitcad_model::features::sheet_folded::StationarySide;
use mitcad_model::features::{FeatureDef, OccurrencePath, SketchPlane, ValueInput};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::internal::build::value_in;
use mitcad_model::kernel::Kernel;
use mitcad_model::profile::{ProfileRegion, SketchFrame};
use mitcad_model::sheet::process::SheetProcess;
use mitcad_model::sketch::Ref;
use mitcad_model::sketch::dxf::DxfRole;
use mitcad_model::sketch::geometry::Curve2;
use mitcad_model::topo::RegionKey;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};

/// The margin round the parts on a Keep Layout sheet when left out, mm.
const DEFAULT_MARGIN: f64 = 10.0;

/// The K-factor of the parts' rules.
const K_FACTOR: f64 = 0.44;

fn yes() -> bool {
    true
}

/// A chosen profile, as a Face takes it, with what it may set for itself.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PartProfile {
    /// The source sketch (the command's `sketch` when left out).
    #[serde(default)]
    sketch: Option<FeatureUid>,
    region: RegionKey,
    /// Its layer: its settings in `layers` apply.
    #[serde(default)]
    layer: Option<String>,
    /// Its component's name; the text inside it, else its layer and a
    /// number, when left out.
    #[serde(default)]
    name: Option<String>,
    /// Its own thickness and material, in place of its layer's.
    #[serde(default)]
    thickness: Option<ValueInput>,
    #[serde(default)]
    material: Option<String>,
}

/// A layer's settings.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LayerSettings {
    name: String,
    #[serde(default)]
    thickness: Option<ValueInput>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    process: Option<SheetProcess>,
    #[serde(default)]
    bend_radius: Option<ValueInput>,
}

/// A bend line: a straight line of the source sketch inside a part.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BendLineInput {
    curve: Ref,
    /// Left when left out.
    #[serde(default)]
    stationary_side: Option<StationarySide>,
    /// 90 degrees when left out.
    #[serde(default)]
    angle: Option<ValueInput>,
}

/// A text of the drawing, as `sheet.insert_source` answers it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TextInput {
    text: String,
    at: P2,
    #[serde(default)]
    layer: Option<String>,
}

/// `sheet.parts_from_sketch`'s fields.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PartsCommand {
    sketch: FeatureUid,
    profiles: Vec<PartProfile>,
    #[serde(default)]
    layers: Vec<LayerSettings>,
    /// For the parts whose layer gives none.
    #[serde(default)]
    thickness: Option<ValueInput>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    process: Option<SheetProcess>,
    #[serde(default)]
    bend_radius: Option<ValueInput>,
    #[serde(default)]
    bend_lines: Vec<BendLineInput>,
    /// The drawing's texts, which name the parts they lie in.
    #[serde(default)]
    texts: Vec<TextInput>,
    #[serde(default)]
    keep_layout: bool,
    #[serde(default)]
    layout_margin: Option<f64>,
    #[serde(default = "yes")]
    same_shapes: bool,
    #[serde(default)]
    with_source_step: bool,
}

/// A part's settings as resolved from its own, its layer's and the
/// command's.
#[derive(Debug, Clone, PartialEq)]
struct Settings {
    /// The layer whose shared parameter holds the thickness; None for a
    /// part with a thickness of its own.
    shared: Option<String>,
    thickness: ValueInput,
    material: Option<String>,
    process: Option<SheetProcess>,
    bend_radius: Option<ValueInput>,
}

/// A bend line resolved: its ends in the source sketch, its side and
/// angle.
#[derive(Debug, Clone)]
struct Bend {
    a: P2,
    b: P2,
    side: StationarySide,
    angle: Value,
}

/// A chosen profile resolved.
struct Part {
    region: ProfileRegion,
    area: f64,
    layer: Option<String>,
    name: String,
    settings: Settings,
    bends: Vec<Bend>,
    lo: P2,
    hi: P2,
}

/// A part placed in the design: the component, its occurrence, its body
/// and face, where it lies in the drawing.
struct Placed {
    component: ComponentUid,
    occurrence: OccurrenceUid,
    face: FeatureUid,
    mirrored: bool,
    folded: bool,
    thickness: f64,
    lo: P2,
    hi: P2,
}

fn value_json(value: &ValueInput) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

/// A thickness as a parameter's expression.
fn expression(value: &ValueInput) -> String {
    match value {
        ValueInput::Number(n) => format!("{n} mm"),
        ValueInput::Name(text) => text.clone(),
    }
}

/// A free parameter name for a layer's thickness: `Thickness_<layer>`,
/// the layer's name with characters a name cannot hold as `_`.
fn thickness_name<K: Kernel>(doc: &Document<K>, layer: &str) -> String {
    let cleaned: String = layer
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let base = if cleaned.trim_matches('_').is_empty() {
        "Sheet_Thickness".to_owned()
    } else {
        format!("Thickness_{cleaned}")
    };
    let mut name = base.clone();
    let mut k = 2;
    while doc.parameters().find(&name).is_some() {
        name = format!("{base}_{k}");
        k += 1;
    }
    name
}

/// A component name not taken: `base`, else `base (2)`, `base (3)`, …
/// (as Casework's).
fn free_component_name<K: Kernel>(doc: &Document<K>, base: &str) -> String {
    let a = doc.assembly();
    let taken = |name: &str| a.root_name == name || a.components.iter().any(|c| c.name == name);
    if !taken(base) {
        return base.to_owned();
    }
    (2..10_000)
        .map(|k| format!("{base} ({k})"))
        .find(|name| !taken(name))
        .unwrap_or_else(|| base.to_owned())
}

/// A feature that failed, in words.
fn ensure_ok<K: Kernel>(doc: &Document<K>, uid: FeatureUid, what: &str) -> Result<(), ApiError> {
    match doc.status(uid) {
        Some(FeatureStatus::Ok) => Ok(()),
        Some(FeatureStatus::Failed(error)) => {
            let text = if error.message.is_empty() {
                error.agent_text()
            } else {
                error.message.as_str()
            };
            Err(ApiError(format!("{what} could not be made: {text}")))
        }
        _ => Err(ApiError(format!("{what} could not be made"))),
    }
}

fn uid_of(answer: &Value) -> Result<FeatureUid, ApiError> {
    answer["uid"]
        .as_str()
        .and_then(|uid| uid.parse().ok())
        .ok_or_else(|| ApiError("a feature of the sheet parts was not made".to_owned()))
}

/// The occurrence of a part placed by `placement` from the part whose
/// component it shares (`origin` that part's corner), on a sheet
/// `thickness` thick.
fn placed_transform(
    base: &Transform,
    origin: P2,
    placement: Option<&Placement2>,
    thickness: f64,
) -> Transform {
    let corner = Transform::translation([origin[0], origin[1], 0.0]);
    let Some(p) = placement else {
        return base.after(&corner);
    };
    let (s, c) = p.rotation.sin_cos();
    let flip = if p.mirrored { -1.0 } else { 1.0 };
    let moved = Transform {
        linear: [[c, -s * flip, 0.0], [s, c * flip, 0.0], [0.0, 0.0, flip]],
        translation: [
            p.translation[0],
            p.translation[1],
            if p.mirrored { thickness } else { 0.0 },
        ],
    };
    base.after(&moved.after(&corner))
}

/// Runs `sheet.parts_from_sketch` (see the module's text).
pub(crate) fn parts_from_sketch<K: Kernel>(
    doc: &mut Document<K>,
    c: &PartsCommand,
) -> Result<Value, ApiError> {
    let entry = doc
        .feature(c.sketch)
        .ok_or_else(|| ApiError("The source sketch is not in the design.".to_owned()))?;
    let FeatureDef::Sketch(_) = &entry.def else {
        return Err(ApiError(
            "The source of the sheet parts is no sketch.".to_owned(),
        ));
    };
    let source_component = entry.component;
    if c.profiles.is_empty() {
        return Err(ApiError(
            "Choose the closed profiles that become sheet parts.".to_owned(),
        ));
    }
    let margin = c.layout_margin.unwrap_or(DEFAULT_MARGIN);
    if !(margin.is_finite() && margin >= 0.0) {
        return Err(ApiError(
            "The layout's margin must not be negative.".to_owned(),
        ));
    }
    let (frame, mut parts) = resolve(doc, c)?;
    let groups = group(&parts, c.same_shapes);

    doc.all_or_nothing(|doc| {
        let merge = c.with_source_step
            && doc
                .undo_label()
                .is_some_and(|l| l.starts_with(SOURCE_LABEL));
        let label = if merge {
            doc.undo_label().unwrap_or("Insert Sheet Parts").to_owned()
        } else {
            "Insert Sheet Parts".to_owned()
        };
        let depth = if merge {
            doc.undo_depth().saturating_sub(1)
        } else {
            doc.undo_depth()
        };
        let previous = doc.active_component();
        if previous != source_component {
            doc.activate_component(source_component)?;
        }
        // The layers' shared thickness parameters.
        let mut parameters: BTreeMap<String, String> = BTreeMap::new();
        for part in &mut parts {
            let Some(layer) = part.settings.shared.clone() else {
                continue;
            };
            if !parameters.contains_key(&layer) {
                let name = thickness_name(doc, &layer);
                doc.run_command(json!({
                    "cmd": "add_parameter",
                    "name": name,
                    "expression": expression(&part.settings.thickness),
                    "group": "Sheet Parts",
                    "comment": if layer.is_empty() {
                        "The thickness of the sheet parts".to_owned()
                    } else {
                        format!("The thickness of the sheet parts on layer {layer}")
                    },
                }))?;
                parameters.insert(layer.clone(), name);
            }
            part.settings.thickness = ValueInput::Name(parameters[&layer].clone());
        }
        let base = Transform::between_frames(&SketchFrame::XY, &frame);
        let mut placed: Vec<Placed> = Vec::new();
        let mut listed = Vec::new();
        for (canonical, members) in &groups {
            let part = &parts[*canonical];
            let thickness = value_in(doc, &part.settings.thickness, Unit::MM)?;
            if !(thickness.is_finite() && thickness > 0.0) {
                return Err(ApiError(
                    "A sheet part's thickness must be more than zero.".to_owned(),
                ));
            }
            // Each part's component beside the others, in the source's
            // component: making one activates it.
            if doc.active_component() != source_component {
                doc.activate_component(source_component)?;
            }
            let made = make_part(doc, part, &base, thickness, c.keep_layout)?;
            placed.push(Placed {
                component: made.component,
                occurrence: made.occurrence,
                face: made.face,
                mirrored: false,
                folded: !made.folds.is_empty(),
                thickness,
                lo: part.lo,
                hi: part.hi,
            });
            let mut occurrences =
                vec![json!({"occurrence": made.occurrence.to_string(), "mirrored": false})];
            // The others of the same shape: occurrences of the same component.
            if !members.is_empty() {
                doc.activate_component(source_component)?;
            }
            for (member, placement) in members {
                let transform = placed_transform(&base, part.lo, Some(placement), thickness);
                let occurrence = doc.copy_occurrence(made.occurrence, Some(transform))?;
                let other = &parts[*member];
                placed.push(Placed {
                    component: made.component,
                    occurrence,
                    face: made.face,
                    mirrored: placement.mirrored,
                    folded: false,
                    thickness,
                    lo: other.lo,
                    hi: other.hi,
                });
                occurrences.push(
                    json!({"occurrence": occurrence.to_string(), "mirrored": placement.mirrored}),
                );
            }
            listed.push(json!({
                "component": made.component.to_string(),
                "name": made.name,
                "layer": part.layer,
                "sketch": made.sketch,
                "rules": made.rules,
                "face": made.face,
                "body": BodyUid::new(made.face, 0),
                "folds": made.folds,
                "thickness": thickness,
                "parameter": part.settings.shared.as_ref().and_then(|l| parameters.get(l)),
                "occurrences": occurrences,
            }));
        }
        if doc.active_component() != source_component {
            doc.activate_component(source_component)?;
        }
        let mut warnings: Vec<String> = Vec::new();
        let layout = if c.keep_layout {
            Some(keep_layout(
                doc,
                &placed,
                &frame,
                source_component,
                margin,
                &mut warnings,
            )?)
        } else {
            None
        };
        doc.run_command(json!({"cmd": "set_feature_visible", "uid": c.sketch, "visible": false}))?;
        if doc.active_component() != previous {
            doc.activate_component(previous)?;
        }
        doc.merge_undo(depth, &label);
        Ok(json!({
            "components": listed,
            "parts": placed.len(),
            "parameters": parameters.values().collect::<Vec<_>>(),
            "layout": layout,
            "source": c.sketch,
            "warnings": warnings,
        }))
    })
}

/// The source sketch's frame and the chosen profiles resolved, each with
/// its settings, name and bend lines; refused in words where a profile, a
/// bend line or a thickness is missing.
fn resolve<K: Kernel>(
    doc: &Document<K>,
    c: &PartsCommand,
) -> Result<(SketchFrame, Vec<Part>), ApiError> {
    let output = doc.sketch_output(c.sketch).ok_or_else(|| {
        ApiError("The source sketch does not evaluate, so it has no profiles.".to_owned())
    })?;
    let mut parts: Vec<Part> = Vec::new();
    let mut numbers: BTreeMap<String, usize> = BTreeMap::new();
    for profile in &c.profiles {
        if profile.sketch.is_some_and(|s| s != c.sketch) {
            return Err(ApiError(
                "Every profile of the sheet parts is in the source sketch.".to_owned(),
            ));
        }
        let region = output.resolved(&profile.region).ok_or_else(|| {
            ApiError(
                "A chosen profile is no longer in the source sketch: choose it again.".to_owned(),
            )
        })?;
        if parts.iter().any(|p| p.region.key == region.key) {
            return Err(ApiError("A profile is chosen twice.".to_owned()));
        }
        let info = output
            .region_info
            .iter()
            .find(|r| r.profile.key == region.key);
        let outline: Vec<P2> = info.map(|r| r.outline.clone()).unwrap_or_default();
        let area = info.map_or(0.0, |r| r.area);
        let (lo, hi) = if outline.is_empty() {
            region.bounds()
        } else {
            shapes::bounds(&outline)
        };
        let layer = profile.layer.clone();
        let settings = settings_of(c, profile, layer.as_deref())?;
        let holes: Vec<Vec<P2>> = info.map(|r| r.holes.clone()).unwrap_or_default();
        let name = match &profile.name {
            Some(name) if !name.trim().is_empty() => name.trim().to_owned(),
            // A text inside it, one on its own layer first.
            _ => match c
                .texts
                .iter()
                .filter(|t| {
                    shapes::inside(t.at, &outline) && !holes.iter().any(|h| shapes::inside(t.at, h))
                })
                .min_by_key(|t| t.layer.is_none() || t.layer != layer)
            {
                Some(text) => text
                    .text
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_owned(),
                None => {
                    let word = layer
                        .as_deref()
                        .filter(|l| !l.trim().is_empty())
                        .unwrap_or("Sheet Part")
                        .to_owned();
                    let n = numbers.entry(word.clone()).or_insert(0);
                    *n += 1;
                    format!("{word} {n}")
                }
            },
        };
        parts.push(Part {
            region: region.clone(),
            area,
            layer,
            name,
            settings,
            bends: Vec::new(),
            lo,
            hi,
        });
    }
    // The bend lines, each to the part it lies in.
    for bend in &c.bend_lines {
        let Ref::Curve(uid) = bend.curve else {
            return Err(ApiError("A bend line is a line, not a point.".to_owned()));
        };
        let Some(Curve2::Line { a, b }) = output.solved.curves.get(&uid) else {
            return Err(ApiError(
                "A bend line must be a straight line of the source sketch.".to_owned(),
            ));
        };
        let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let part = parts
            .iter_mut()
            .find(|p| p.region.encloses(middle))
            .ok_or_else(|| {
                ApiError(
                    "A bend line lies inside none of the chosen profiles: pick a line across a profile."
                        .to_owned(),
                )
            })?;
        if part.settings.process == Some(SheetProcess::LaserSheet) {
            return Err(laser_refusal());
        }
        part.bends.push(Bend {
            a: *a,
            b: *b,
            side: bend.stationary_side.unwrap_or(StationarySide::Left),
            angle: bend
                .angle
                .as_ref()
                .map_or(json!(std::f64::consts::FRAC_PI_2), value_json),
        });
    }
    Ok((output.frame, parts))
}

fn laser_refusal() -> ApiError {
    ApiError(
        "A sheet part of the Laser Sheet process does not fold: draw a Kerf Bend there, or make \
         its layer Metal or Board."
            .to_owned(),
    )
}

/// A part's settings: its own, else its layer's, else the command's.
fn settings_of(
    c: &PartsCommand,
    profile: &PartProfile,
    layer: Option<&str>,
) -> Result<Settings, ApiError> {
    let own = layer.and_then(|l| c.layers.iter().find(|s| s.name == l));
    let layer_thickness = own.and_then(|s| s.thickness.clone());
    let (shared, thickness) = match (&profile.thickness, layer_thickness) {
        (Some(t), _) => (None, t.clone()),
        (None, Some(t)) => (Some(layer.unwrap_or_default().to_owned()), t),
        (None, None) => match &c.thickness {
            Some(t) => (Some(String::new()), t.clone()),
            None => {
                return Err(ApiError(
                    "Give a thickness for every layer of the chosen profiles, or one for all of them."
                        .to_owned(),
                ));
            }
        },
    };
    Ok(Settings {
        shared,
        thickness,
        material: profile
            .material
            .clone()
            .or_else(|| own.and_then(|s| s.material.clone()))
            .or_else(|| c.material.clone()),
        process: own.and_then(|s| s.process).or(c.process),
        bend_radius: own
            .and_then(|s| s.bend_radius.clone())
            .or_else(|| c.bend_radius.clone()),
    })
}

/// The parts grouped by shape: each group's first part and the others
/// with where each lies against it. Parts with bend lines, and all of them
/// when `same_shapes` is off, are groups of their own.
fn group(parts: &[Part], same_shapes: bool) -> Vec<(usize, Vec<(usize, Placement2)>)> {
    let mut groups: Vec<(usize, Vec<(usize, Placement2)>)> = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        if same_shapes && part.bends.is_empty() {
            let found = groups.iter_mut().find_map(|(first, members)| {
                let other = &parts[*first];
                if !other.bends.is_empty()
                    || other.settings != part.settings
                    || other.layer != part.layer
                {
                    return None;
                }
                shapes::same_shape(&other.region, &part.region, true, SAME_SHAPE)
                    .map(|placement| (members, placement))
            });
            if let Some((members, placement)) = found {
                members.push((i, placement));
                continue;
            }
        }
        groups.push((i, Vec::new()));
    }
    groups
}

/// What a part's component holds.
struct Made {
    component: ComponentUid,
    occurrence: OccurrenceUid,
    name: String,
    sketch: FeatureUid,
    rules: FeatureUid,
    face: FeatureUid,
    folds: Vec<FeatureUid>,
}

/// A part's component with its sketch, rules, material, Face and Folds.
fn make_part<K: Kernel>(
    doc: &mut Document<K>,
    part: &Part,
    base: &Transform,
    thickness: f64,
    keep_layout: bool,
) -> Result<Made, ApiError> {
    let name = free_component_name(doc, &part.name);
    let (component, occurrence) = doc.create_component(
        Some(&name),
        placed_transform(base, part.lo, None, thickness),
        true,
    )?;
    let created = doc.run_sketch_command(SketchCommand::Create {
        plane: SketchPlane::Xy,
        frame: None,
        name: Some(format!("{name} Outline")),
        occurrence: None,
        context: None,
        upright: false,
        project_face: false,
        project_face_construction: false,
        origin: None,
    })?;
    let sketch: FeatureUid =
        serde_json::from_value(created["uid"].clone()).map_err(|e| ApiError(e.to_string()))?;
    // The loops, then the bend lines as construction lines.
    let mut drawing = Drawing::new(Units::Millimeters);
    let layer = part.layer.clone().unwrap_or_else(|| "0".to_owned());
    for geometry in shapes::loops_as_entities(&part.region, part.lo).map_err(ApiError)? {
        drawing.push(layer.clone(), geometry);
    }
    let mut roles = vec![DxfRole::Profile; drawing.entities.len()];
    let first_bend = drawing.entities.len();
    let local = |p: P2| Point2::new(p[0] - part.lo[0], p[1] - part.lo[1]);
    for bend in &part.bends {
        drawing.push(
            layer.clone(),
            Geometry::Line {
                start: local(bend.a),
                end: local(bend.b),
            },
        );
        roles.push(DxfRole::Construction);
    }
    let (inserted, _) = doc.edit_sketch(sketch, "Insert the outline into {sketch}", |edit| {
        mitcad_model::sketch::dxf::insert_drawing_as(edit, &drawing, [0.0, 0.0], &roles)
    })?;
    let region = doc
        .sketch_output(sketch)
        .and_then(|output| {
            output
                .region_info
                .iter()
                .find(|r| {
                    r.profile.loops.len() == part.region.loops.len()
                        && (r.area - part.area).abs() <= 1e-6 * part.area.abs() + 1e-3
                })
                .map(|r| r.profile.key.to_string())
        })
        .ok_or_else(|| {
            ApiError(
                "The outline of a sheet part did not close again in its own sketch.".to_owned(),
            )
        })?;
    // Its rules: the thickness its parameter (or its own), bends as thick.
    let t = value_json(&part.settings.thickness);
    let radius = part
        .settings
        .bend_radius
        .as_ref()
        .map_or_else(|| t.clone(), value_json);
    let mut rules = json!({
        "type": "sheet_rules",
        "thickness": t,
        "bend_radius": radius,
        "allowance": {"type": "k_factor", "k": K_FACTOR},
        "reference_side": "front",
        "bend_relief": {"type": "round", "width": t, "depth": t},
        "corner_relief": {"type": "round", "width": t, "depth": t},
    });
    if let Some(process) = part.settings.process {
        rules["process"] = serde_json::to_value(process).unwrap_or(Value::Null);
    }
    let rules = uid_of(&doc.run_command(json!({"cmd": "add_feature", "def": rules}))?)?;
    if let Some(material) = &part.settings.material {
        doc.run_command(
            json!({"cmd": "set_component_material", "component": component.to_string(),
                               "material": material}),
        )?;
    }
    let face = uid_of(&doc.run_command(json!({"cmd": "add_feature", "def": {
        "type": "sheet_face", "rules": rules,
        "profiles": [{"sketch": sketch, "region": region}]}}))?)?;
    ensure_ok(doc, face, &format!("The Face of {name}"))?;
    let mut folds = Vec::new();
    if !part.bends.is_empty() && !doc.sheet_process_of_rules(rules).folds() {
        return Err(laser_refusal());
    }
    for (k, bend) in part.bends.iter().enumerate() {
        let curve = inserted
            .entity_curves
            .get(first_bend + k)
            .and_then(|c| c.first())
            .ok_or_else(|| {
                ApiError("A bend line could not be drawn in its sheet part's sketch.".to_owned())
            })?;
        let fold = uid_of(&doc.run_command(json!({"cmd": "add_feature", "def": {
            "type": "sheet_fold",
            "body": BodyUid::new(face, 0),
            "panel": {"feature": face, "slot": 0},
            "line": {"sketch": sketch, "curve": Ref::Curve(*curve).to_string()},
            "stationary_side": bend.side,
            "angle": bend.angle,
            "position": "bend_line"}}))?)?;
        ensure_ok(doc, fold, &format!("A Fold of {name}"))?;
        folds.push(fold);
    }
    // The blank as drawn: its Flat Pattern seen from the back.
    if keep_layout && !folds.is_empty() {
        doc.run_command(
            json!({"cmd": "set_flat_pattern", "body": BodyUid::new(face, 0),
                               "reference_side": "back"}),
        )?;
    }
    Ok(Made {
        component,
        occurrence,
        name,
        sketch,
        rules,
        face,
        folds,
    })
}

/// The turn (degrees) that brings a part seen along the sketch's normal,
/// as a cut sheet sees it (its x axis across the design's Z), back to the
/// drawing's way round.
fn view_turn(frame: &SketchFrame) -> f64 {
    let n = frame.normal();
    let x = [-n[1], n[0], 0.0];
    let length = x[0].hypot(x[1]);
    let x = if length > 1e-12 {
        [x[0] / length, x[1] / length, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let turn = dot(x, frame.y_axis)
        .atan2(dot(x, frame.x_axis))
        .to_degrees();
    if turn.abs() < 1e-9 { 0.0 } else { turn }
}

/// A frame of a component's coordinates where `placement` puts that
/// component.
fn placed_frame(placement: &Transform, frame: &SketchFrame) -> SketchFrame {
    SketchFrame {
        origin: placement.apply_point(frame.origin),
        x_axis: placement.apply_vector(frame.x_axis),
        y_axis: placement.apply_vector(frame.y_axis),
    }
}

/// A point's coordinates in a frame, seen along its normal.
fn in_frame(frame: &SketchFrame, point: [f64; 3]) -> P2 {
    let d: [f64; 3] = std::array::from_fn(|i| point[i] - frame.origin[i]);
    [frame.x_axis, frame.y_axis].map(|a| a[0] * d[0] + a[1] * d[1] + a[2] * d[2])
}

/// Keep Layout: a cut sheet with every part at its place in the drawing,
/// and a nest of the flat parts of each thickness with the same places.
fn keep_layout<K: Kernel>(
    doc: &mut Document<K>,
    placed: &[Placed],
    frame: &SketchFrame,
    component: ComponentUid,
    margin: f64,
    warnings: &mut Vec<String>,
) -> Result<Value, ApiError> {
    let corners: Vec<P2> = placed.iter().flat_map(|p| [p.lo, p.hi]).collect();
    let (lo, hi) = shapes::bounds(&corners);
    let width = hi[0] - lo[0] + 2.0 * margin;
    let height = hi[1] - lo[1] + 2.0 * margin;
    let middle = |p: &Placed| {
        [
            (p.lo[0] + p.hi[0]) / 2.0 - lo[0] + margin,
            (p.lo[1] + p.hi[1]) / 2.0 - lo[1] + margin,
        ]
    };
    let turn = view_turn(frame);
    // The face a part is seen along: its top, the back of a flat part
    // (the front of a mirrored one, turned over).
    let face_of = |p: &Placed| {
        let side = if p.mirrored {
            "sheet_front"
        } else {
            "sheet_back"
        };
        format!("{}:{side}(0)", p.face)
    };
    let sheet = doc.run_command(json!({
        "cmd": "add_cut_sheet",
        "component": component.to_string(),
        "width": width,
        "height": height,
    }))?;
    let drawing = sheet["drawing"].clone();
    let mut cut_parts = Vec::new();
    for p in placed {
        let mut command = json!({
            "cmd": "add_cut_sheet_parts",
            "drawing": drawing,
            "bodies": [{"body": BodyUid::new(p.face, 0), "occurrence": p.occurrence.to_string()}],
            "at": middle(p),
        });
        if p.folded {
            command["flat"] = json!(true);
        } else {
            command["face"] = json!(face_of(p));
        }
        let added = doc.run_command(command)?;
        let id = added["parts"][0].clone();
        if !p.folded && turn != 0.0 {
            doc.run_command(json!({"cmd": "edit_cut_sheet_part", "drawing": drawing,
                                   "part": id, "rotation": turn}))?;
        }
        cut_parts.push(json!({"part": id, "component": p.component.to_string(), "occurrence": p.occurrence.to_string(),
                              "place": middle(p)}));
    }
    // The nests: the flat sheet parts by thickness, placed as on the cut
    // sheet. A nest takes each by its occurrence path from the root; of a
    // source component placed several times its first placement, the one the
    // cut sheet is seen in, so that each profile is cut once (mitcad#6136).
    let above = doc
        .assembly()
        .paths_to(component)
        .into_iter()
        .next()
        .ok_or_else(|| ApiError("The source sketch is not in the design.".to_owned()))?;
    let seen = placed_frame(&doc.path_transform(&above), frame);
    let turn = view_turn(&seen);
    let mut nests = Vec::new();
    let mut thicknesses: Vec<f64> = Vec::new();
    for p in placed.iter().filter(|p| !p.folded) {
        if !thicknesses.iter().any(|t| (t - p.thickness).abs() <= 1e-6) {
            thicknesses.push(p.thickness);
        }
    }
    for thickness in thicknesses {
        let chosen: Vec<&Placed> = placed
            .iter()
            .filter(|p| !p.folded && (p.thickness - thickness).abs() <= 1e-6)
            .collect();
        let mut parts: Vec<NestPart> = Vec::new();
        let mut places: Vec<NestPlace> = Vec::new();
        for (i, p) in chosen.iter().enumerate() {
            let mut path = above.clone();
            path.push(p.occurrence);
            let placement = doc.path_transform(&path);
            let part = NestPart {
                body: BodyUid::new(p.face, 0),
                occurrence: OccurrencePath(path),
                count: 1,
                face: Some(face_of(p).parse().map_err(|_| {
                    ApiError("a feature of the sheet parts was not made".to_owned())
                })?),
                grain: Some(PartGrain::Free),
            };
            // Where the drawing has the point the nest places it by.
            let middle = placed_by(doc, &part).map_or_else(
                || middle(p),
                |point| {
                    let at = in_frame(&seen, placement.apply_point(point));
                    [at[0] - lo[0] + margin, at[1] - lo[1] + margin]
                },
            );
            parts.push(part);
            places.push(NestPlace {
                part: i,
                middle,
                rotation: turn,
            });
        }
        let nested = doc.run_command(json!({
            "cmd": "nest_parts",
            "parts": parts,
            "stocks": [{"kind": "rectangle", "width": width, "height": height, "count": 1}],
            "spacing": 0,
            "edge": 0,
            "thickness": thickness,
            "places": places,
        }))?;
        for warning in nested["warnings"].as_array().into_iter().flatten() {
            if let Some(text) = warning.as_str() {
                warnings.push(text.to_owned());
            }
        }
        nests.push(json!({"nest": nested["nest"], "thickness": thickness,
                          "copies": nested["copies"]}));
    }
    if placed.iter().any(|p| p.folded) {
        warnings.push(
            "Folded sheet parts are on the cut sheet as their blanks and not in a nest: a router \
             cuts flat sheet parts."
                .to_owned(),
        );
    }
    Ok(json!({
        "cut_sheet": drawing,
        "width": width,
        "height": height,
        "margin": margin,
        "parts": cut_parts,
        "nests": nests,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mirrored_copy_stays_on_its_sheet_s_side() {
        let base = Transform::IDENTITY;
        let placement = Placement2 {
            rotation: 0.0,
            mirrored: true,
            translation: [100.0, 0.0],
        };
        let t = placed_transform(&base, [10.0, 0.0], Some(&placement), 6.0);
        assert!(t.is_rigid());
        // The part's lower face (z 0) goes up to its sheet's top and back.
        let bottom = t.apply_point([0.0, 0.0, 0.0]);
        assert!((bottom[2] - 6.0).abs() < 1e-12, "{bottom:?}");
        let top = t.apply_point([0.0, 0.0, 6.0]);
        assert!(top[2].abs() < 1e-12, "{top:?}");
        // Its corner where the placement puts the first part's.
        assert!((bottom[0] - 110.0).abs() < 1e-12 && bottom[1].abs() < 1e-12);
    }

    #[test]
    fn a_sketch_on_the_xy_plane_needs_no_turn() {
        assert_eq!(view_turn(&SketchFrame::XY), 0.0);
        // On a plane seen from the front (XZ, normal -Y): the cut sheet's x
        // is the design's X, as the sketch's.
        let front = SketchFrame {
            origin: [0.0; 3],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, 0.0, 1.0],
        };
        assert_eq!(view_turn(&front), 0.0);
    }

    #[test]
    fn a_sketch_in_a_turned_component_is_turned_back() {
        // The component turned a quarter about Z: its sketch's x runs along
        // the design's Y, and a nest sees the sheet parts from the root.
        let quarter = Transform {
            linear: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            translation: [50.0, 20.0, 5.0],
        };
        let placed = placed_frame(&quarter, &SketchFrame::XY);
        assert_eq!(placed.origin, [50.0, 20.0, 5.0]);
        assert_eq!(placed.x_axis, [0.0, 1.0, 0.0]);
        assert!((view_turn(&placed) + 90.0).abs() < 1e-9);
        // A point of the sketch, seen again where it was drawn.
        let point = quarter.apply_point([3.0, 4.0, 2.0]);
        let [u, v] = in_frame(&placed, point);
        assert!((u - 3.0).abs() < 1e-9 && (v - 4.0).abs() < 1e-9);
        // Moved only, no turn.
        let moved = placed_frame(&Transform::translation([5.0, 6.0, 7.0]), &SketchFrame::XY);
        assert_eq!(view_turn(&moved), 0.0);
    }
}
