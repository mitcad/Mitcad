// SPDX-License-Identifier: MIT
//! Convert Solids to Sheet Parts: the solids of a whole design that are
//! plates, and the accepted ones made sheet parts in one undo step.
//!
//! - **Detection** ([`Document::detect_sheet_parts`], changes nothing). A
//!   solid is a plate when flat faces lie opposite its largest flat face,
//!   parallel to it at one distance `t` and as large as it, when that area
//!   times `t` is its volume and its centre of mass lies midway, and when
//!   every other face stands square to it. Holes and openings through it are
//!   part of the outline. A wall of a kind that is not checked (neither flat
//!   nor a cylinder) makes the plate uncertain. The thickness must be in a
//!   range and the plate's shorter side a number of thicknesses wide: a
//!   square bar is no plate.
//! - **Conversion** ([`Document::convert_sheet_parts`]). A `sheet_convert`
//!   (`features/sheet_convert.rs`) for each body in the body's own
//!   component, by the component's Sheet Rules of the same thickness or
//!   new ones. New rules take the parameter the plate's thickness was made
//!   with, so that a change of it changes both. A body the conversion
//!   refuses is left as it was and told; the others stay converted.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::{Document, MaterialSource, ModelError, invalid, properties::NO_MATERIAL};
use crate::datum::SurfaceGeometry;
use crate::features::sheet::{Allowance, Relief, ReliefKind};
use crate::features::sheet_convert::SheetConvertDef;
use crate::features::{FeatureDef, SheetRulesDef, ValueInput};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::kernel::{Curve3, Kernel};
use crate::parameters::ParamId;
use crate::recompute::FeatureStatus;
use crate::sheet::SheetReferenceSide;
use crate::topo::{FaceName, TopoName};
use mitcad_vec3::{Vec3, cross, dot, norm, scale, sub};

/// What counts as a plate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlateLimits {
    /// The thinnest and the thickest plate, mm.
    pub min_thickness: f64,
    pub max_thickness: f64,
    /// The least shorter side, in thicknesses.
    pub min_width_ratio: f64,
}

impl Default for PlateLimits {
    fn default() -> Self {
        Self {
            min_thickness: 1.0,
            max_thickness: 50.0,
            min_width_ratio: 3.0,
        }
    }
}

/// What a solid is to the conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlateState {
    Plate,
    /// A plate by its measures, with something the check does not know.
    Uncertain,
    NotPlate,
    /// A sheet part already.
    SheetPart,
}

impl PlateState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Plate => "plate",
            Self::Uncertain => "uncertain",
            Self::NotPlate => "not_plate",
            Self::SheetPart => "sheet_part",
        }
    }
}

/// A solid of the design as the detection sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct PlateCandidate {
    pub body: BodyUid,
    pub name: String,
    pub component: ComponentUid,
    pub component_name: String,
    /// How many times the design places its component.
    pub quantity: usize,
    pub material: String,
    pub state: PlateState,
    /// Why it is uncertain or no plate, in words.
    pub reason: Option<String>,
    /// Why it cannot be converted here although it is a plate: its
    /// component is another design's.
    pub locked: Option<String>,
    /// From an imported file, without history.
    pub imported: bool,
    pub thickness: Option<f64>,
    /// The plate's longer and shorter side, mm.
    pub size: Option<[f64; 2]>,
    /// The face the conversion makes the sheet's front.
    pub face: Option<FaceName>,
}

impl PlateCandidate {
    /// Whether the conversion can take it.
    pub fn convertible(&self) -> bool {
        matches!(self.state, PlateState::Plate | PlateState::Uncertain) && self.locked.is_none()
    }

    /// Whether it is chosen before the user says anything.
    pub fn proposed(&self) -> bool {
        self.state == PlateState::Plate && self.convertible() && !self.imported
    }
}

/// What a conversion did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SheetPartsConverted {
    /// The converted bodies, each with its feature and its rules.
    pub converted: Vec<(BodyUid, FeatureUid, FeatureUid)>,
    /// The bodies left as they were, each with why, in words.
    pub failed: Vec<(BodyUid, String)>,
    /// The bodies that were sheet parts already.
    pub already: Vec<BodyUid>,
    /// The Sheet Rules made for them.
    pub rules: Vec<FeatureUid>,
}

/// Lengths this close, relative to their size (at least 1 mm), are the same:
/// what the conversion itself allows.
const SAME: f64 = 1e-6;

/// The flat faces looked through for those opposite the largest one.
const OPPOSITE_FACES: usize = 200;

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= SAME * a.abs().max(b.abs()).max(1.0)
}

/// What a solid's shape says.
struct Shape {
    state: PlateState,
    reason: Option<String>,
    thickness: Option<f64>,
    size: Option<[f64; 2]>,
    face: Option<FaceName>,
}

impl Shape {
    fn no_plate(reason: impl Into<String>) -> Self {
        Self {
            state: PlateState::NotPlate,
            reason: Some(reason.into()),
            thickness: None,
            size: None,
            face: None,
        }
    }
}

/// Points on a curve that its extents are read from.
fn points(curve: &Curve3) -> Vec<Vec3> {
    match curve {
        Curve3::Point(p) => vec![*p],
        Curve3::Line { start, end } => vec![*start, *end],
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            closed,
        } => {
            let y_axis = cross(*normal, *x_axis);
            let (from, to) = if *closed {
                (0.0, std::f64::consts::TAU)
            } else {
                (*start, *end)
            };
            const STEPS: usize = 72;
            (0..=STEPS)
                .map(|i| {
                    let t = from + (to - from) * i as f64 / STEPS as f64;
                    let (s, c) = t.sin_cos();
                    std::array::from_fn(|k| {
                        center[k] + major * c * x_axis[k] + minor * s * y_axis[k]
                    })
                })
                .collect()
        }
        Curve3::BSpline { poles, .. } => poles.clone(),
        Curve3::Helix { .. } => Vec::new(),
    }
}

/// The longer and the shorter side of the smallest rectangle around a flat
/// face's outline that lies along one of its straight edges.
fn face_size(curves: &[Curve3], normal: Vec3) -> Option<[f64; 2]> {
    let outline: Vec<Vec3> = curves.iter().flat_map(points).collect();
    let mut along: Vec<Vec3> = Vec::new();
    for curve in curves {
        let Curve3::Line { start, end } = curve else {
            continue;
        };
        let d = sub(*end, *start);
        let length = norm(d);
        if length <= 1e-9 {
            continue;
        }
        let d = scale(d, 1.0 / length);
        if along
            .iter()
            .all(|a| dot(*a, d).abs() < 1.0 - 1e-12 && dot(*a, d).abs() > 1e-9)
        {
            along.push(d);
        }
        if along.len() >= 64 {
            break;
        }
    }
    if along.is_empty() {
        let hint = if normal[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let d = cross(normal, hint);
        along.push(scale(d, 1.0 / norm(d)));
    }
    let extent = |axis: Vec3| {
        let (lo, hi) = outline
            .iter()
            .map(|p| dot(*p, axis))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            });
        hi - lo
    };
    along
        .into_iter()
        .map(|d| [extent(d), extent(cross(normal, d))])
        .filter(|s| s[0].is_finite() && s[1].is_finite())
        .min_by(|a, b| (a[0] * a[1]).total_cmp(&(b[0] * b[1])))
        .map(|[a, b]| [a.max(b), a.min(b)])
}

/// A length for a reason's text: 0.01 mm is enough there.
fn mm(value: f64) -> String {
    let text = format!("{value:.2}");
    format!(
        "{} mm",
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    )
}

/// Whether a solid is a plate (see the module docs).
fn read_shape<K: Kernel>(kernel: &K, shape: &K::Shape, limits: &PlateLimits) -> Shape {
    let (Ok(faces), Ok(mass)) = (kernel.faces(shape), kernel.mass_properties(shape)) else {
        return Shape::no_plate("Its shape cannot be measured");
    };
    let volume = mass.volume.abs();
    if volume <= 1e-9 {
        return Shape::no_plate("Not a solid");
    }
    let plane = |face: &FaceName| match kernel.face_geometry(shape, face) {
        Ok(SurfaceGeometry::Plane { origin, normal }) if norm(normal) > 1e-12 => {
            Some((origin, scale(normal, 1.0 / norm(normal))))
        }
        _ => None,
    };
    let mut flat: Vec<(FaceName, f64)> = faces
        .iter()
        .filter(|f| f.surface == "plane")
        .filter_map(|f| Some((f.names.first()?.parse().ok()?, f.area)))
        .collect();
    flat.sort_by(|a, b| {
        b.1.total_cmp(&a.1)
            .then_with(|| a.0.to_string().cmp(&b.0.to_string()))
    });
    let Some((front, area)) = flat.first().cloned().filter(|(_, area)| *area > 1e-9) else {
        return Shape::no_plate("No flat face");
    };
    let Some((origin, normal)) = plane(&front) else {
        return Shape::no_plate("Its largest flat face cannot be measured");
    };
    let size = kernel
        .curves_of(shape, &TopoName::Face(front.clone()))
        .ok()
        .and_then(|curves| face_size(&curves, normal));
    // The depth an even plate behind the face would have.
    let depth = volume / area;
    let mut opposite = 0.0;
    let mut elsewhere = false;
    for (face, piece) in flat.iter().skip(1).take(OPPOSITE_FACES) {
        if opposite >= area * (1.0 - SAME) {
            break;
        }
        let Some((at, n)) = plane(face) else {
            continue;
        };
        if dot(n, normal) > -1.0 + 1e-9 {
            continue;
        }
        if same(dot(sub(origin, at), normal), depth) {
            opposite += piece;
        } else {
            elsewhere = true;
        }
    }
    let centre = dot(sub(origin, mass.center), normal);
    if !same(opposite, area) || !same(centre, depth / 2.0) {
        return Shape::no_plate(if opposite > 0.0 || elsewhere {
            "Not of even thickness: it has a groove, a pocket, a step or a bevel"
        } else {
            "No parallel flat face opposite its largest one"
        });
    }
    // A whole number of nanometres: the measured distance without its noise.
    let thickness = (depth * 1e6).round() / 1e6;
    let found = |state, reason: Option<String>| Shape {
        state,
        reason,
        thickness: Some(thickness),
        size,
        face: Some(front.clone()),
    };
    if thickness < limits.min_thickness - SAME || thickness > limits.max_thickness + SAME {
        return found(
            PlateState::NotPlate,
            Some(format!(
                "Its thickness {} is outside the range {} to {}",
                mm(thickness),
                mm(limits.min_thickness),
                mm(limits.max_thickness)
            )),
        );
    }
    let Some([_, shorter]) = size else {
        return found(
            PlateState::Uncertain,
            Some("The outline of its flat face cannot be measured".into()),
        );
    };
    if shorter < limits.min_width_ratio * thickness - SAME {
        return found(
            PlateState::NotPlate,
            Some(format!(
                "A bar, not a plate: {} wide and {} thick",
                mm(shorter),
                mm(thickness)
            )),
        );
    }
    // The walls around it and in its openings.
    let mut unknown = false;
    for face in &faces {
        let Some(name) = face
            .names
            .first()
            .and_then(|name| name.parse::<FaceName>().ok())
        else {
            unknown = true;
            continue;
        };
        let across = match (face.surface.as_str(), kernel.face_geometry(shape, &name)) {
            ("plane", Ok(SurfaceGeometry::Plane { normal: n, .. })) => {
                let along = dot(n, normal).abs() / norm(n).max(1e-12);
                Some(along > 1.0 - 1e-9 || along < 1e-6)
            }
            ("cylinder", Ok(SurfaceGeometry::Cylinder { axis, .. })) => {
                Some(dot(axis, normal).abs() / norm(axis).max(1e-12) > 1.0 - 1e-9)
            }
            _ => None,
        };
        match across {
            Some(true) => {}
            Some(false) => {
                return found(
                    PlateState::NotPlate,
                    Some("Its edges or openings are not square to its flat face".into()),
                );
            }
            None => unknown = true,
        }
    }
    if unknown {
        return found(
            PlateState::Uncertain,
            Some("Its edges have curved faces that are not checked".into()),
        );
    }
    found(PlateState::Plate, None)
}

impl<K: Kernel> Document<K> {
    /// Every solid the design places, with whether it is a plate (see the
    /// module docs), in the order of the bodies' ids. Changes nothing.
    pub fn detect_sheet_parts(&self, limits: &PlateLimits) -> Vec<PlateCandidate> {
        let mut quantities: BTreeMap<ComponentUid, usize> = self
            .parts_list()
            .into_iter()
            .map(|row| (row.component, row.quantity))
            .collect();
        quantities.insert(ComponentUid::ROOT, 1);
        let result = self.last_result();
        let mut rows = Vec::new();
        for (body, shape) in result.bodies.iter() {
            let Some(component) = result.owners.get(body).copied() else {
                continue;
            };
            let quantity = quantities.get(&component).copied().unwrap_or(0);
            if quantity == 0 {
                continue;
            }
            let read = if self.is_sheet_metal_body(*body) {
                let thickness = result
                    .sheets
                    .get(body)
                    .and_then(|state| result.sheet_rules.get(&state.value.rules))
                    .map(|rules| rules.value.thickness);
                Shape {
                    state: PlateState::SheetPart,
                    reason: None,
                    thickness,
                    size: read_shape(self.kernel(), &shape.value, limits).size,
                    face: None,
                }
            } else {
                read_shape(self.kernel(), &shape.value, limits)
            };
            let (material, source) = self.body_material(*body, None);
            let material = if source == MaterialSource::Default {
                NO_MATERIAL.to_owned()
            } else {
                material.name.clone()
            };
            rows.push(PlateCandidate {
                body: *body,
                name: self.body_name(*body),
                component,
                component_name: self.assembly().name(component),
                quantity,
                material,
                state: read.state,
                reason: read.reason,
                locked: self
                    .state
                    .editable(component)
                    .err()
                    .map(|e| crate::notice::user_message(&e.to_string())),
                imported: self
                    .feature(body.feature)
                    .is_some_and(|f| matches!(f.def, FeatureDef::Base(_))),
                thickness: read.thickness,
                size: read.size,
                face: read.face,
            });
        }
        rows
    }

    /// The `detect_sheet_parts` query: `rows`, each `body`, `name`,
    /// `component`, `component_name`, `quantity`, `material`, `state`
    /// (`plate`, `uncertain`, `not_plate`, `sheet_part`), `convertible`,
    /// `proposed`, `imported`, `thickness`, `width` and `height` (the longer
    /// and the shorter side, mm) and, where there is one, `reason` and
    /// `locked`; `to_convert`, how many are proposed.
    pub fn detect_sheet_parts_json(&self, limits: &PlateLimits) -> Value {
        let found = self.detect_sheet_parts(limits);
        let rows: Vec<Value> = found
            .iter()
            .map(|row| {
                let mut value = json!({
                    "body": row.body,
                    "name": row.name,
                    "component": row.component,
                    "component_name": row.component_name,
                    "quantity": row.quantity,
                    "material": row.material,
                    "state": row.state.as_str(),
                    "convertible": row.convertible(),
                    "proposed": row.proposed(),
                    "imported": row.imported,
                    "thickness": row.thickness,
                    "width": row.size.map(|s| s[0]),
                    "height": row.size.map(|s| s[1]),
                });
                if let Some(reason) = &row.reason {
                    value["reason"] = json!(reason);
                }
                if let Some(locked) = &row.locked {
                    value["locked"] = json!(locked);
                }
                value
            })
            .collect();
        json!({
            "rows": rows,
            "to_convert": found.iter().filter(|row| row.proposed()).count(),
        })
    }

    /// The expression a plate's thickness was made with, when it follows a
    /// parameter: of the feature that made the body, else of the sketches
    /// that feature is made from. With `own`, a plain number's own dimension
    /// parameter of the making feature will do.
    fn thickness_source(&self, body: BodyUid, thickness: f64, own: bool) -> Option<String> {
        let parameters = self.parameters();
        let maker = self.feature(body.feature)?;
        let matching = |params: Vec<ParamId>| -> BTreeSet<ParamId> {
            params
                .into_iter()
                .filter(|p| {
                    parameters
                        .get(*p)
                        .is_some_and(|p| !p.is_text() && same(p.value().abs(), thickness))
                })
                .collect()
        };
        // Expressions that follow other parameters; one that is negative
        // (an extrusion the other way) is no thickness as it stands.
        let following = |params: &BTreeSet<ParamId>| -> BTreeSet<String> {
            params
                .iter()
                .filter_map(|p| parameters.get(*p))
                .filter(|p| p.value() > 0.0)
                .filter_map(|p| {
                    if parameters.owner(p.id()).is_none() {
                        // A user parameter the feature uses as it is.
                        Some(p.name().to_owned())
                    } else if p.dependencies().is_empty() {
                        None
                    } else {
                        Some(p.expression().to_owned())
                    }
                })
                .collect()
        };
        let made_with = matching(maker.def.params());
        let mut found = following(&made_with);
        if found.is_empty() {
            for used in maker.def.info().references().features {
                if let Some(entry) = self.feature(used)
                    && matches!(entry.def, FeatureDef::Sketch(_))
                {
                    found.extend(following(&matching(entry.def.params())));
                }
            }
        }
        if found.len() == 1 {
            return found.pop_first();
        }
        if own && found.is_empty() && made_with.len() == 1 {
            let only = parameters.get(*made_with.first()?)?;
            return (only.value() > 0.0).then(|| only.name().to_owned());
        }
        None
    }

    /// The component's Sheet Rules of a thickness before the marker, those
    /// that follow `source` first.
    fn rules_of_thickness(
        &self,
        component: ComponentUid,
        thickness: f64,
        source: Option<&str>,
    ) -> Option<FeatureUid> {
        let result = self.last_result();
        let mut found: Vec<(bool, FeatureUid)> = Vec::new();
        for entry in &self.state.features[..self.state.marker] {
            let FeatureDef::SheetRules(def) = &entry.def else {
                continue;
            };
            // A standard box's rules are the box's own.
            if entry.component != component || def.standard_box.is_some() {
                continue;
            }
            let Some(rules) = result.sheet_rules.get(&entry.uid) else {
                continue;
            };
            if !same(rules.value.thickness, thickness) {
                continue;
            }
            let bound = source.is_some_and(|source| {
                self.parameters()
                    .get(def.thickness)
                    .is_some_and(|p| p.name() == source || p.expression() == source)
            });
            found.push((!bound, entry.uid));
        }
        found.into_iter().min().map(|(_, uid)| uid)
    }

    /// Makes the bodies sheet parts (see the module docs), one undo step.
    /// A body named twice is converted once. An error only when a body does
    /// not exist; a body that cannot be
    /// converted is in the answer's `failed`.
    pub fn convert_sheet_parts(
        &mut self,
        bodies: &[BodyUid],
        limits: &PlateLimits,
    ) -> Result<SheetPartsConverted, ModelError> {
        if bodies.is_empty() {
            return Err(invalid("select at least one solid to convert"));
        }
        let mut done = SheetPartsConverted::default();
        let mut seen = BTreeSet::new();
        let mut plates: Vec<PlateCandidate> = Vec::new();
        let candidates: BTreeMap<BodyUid, PlateCandidate> = self
            .detect_sheet_parts(limits)
            .into_iter()
            .map(|row| (row.body, row))
            .collect();
        for body in bodies {
            if !seen.insert(*body) {
                continue;
            }
            let Some(row) = candidates.get(body) else {
                return Err(invalid(format!("the design places no solid {body}")));
            };
            if row.state == PlateState::SheetPart {
                done.already.push(*body);
            } else if let Some(locked) = &row.locked {
                done.failed.push((*body, locked.clone()));
            } else if !row.convertible() {
                let reason = row.reason.clone().unwrap_or_else(|| "Not a plate".into());
                done.failed.push((*body, reason));
            } else {
                plates.push(row.clone());
            }
        }
        if plates.is_empty() {
            return Ok(done);
        }
        // The plates of one component and thickness that follow the same
        // parameter share their rules.
        type Key = (ComponentUid, i64, Option<String>);
        let mut groups: BTreeMap<Key, Vec<PlateCandidate>> = BTreeMap::new();
        for plate in plates {
            let thickness = plate.thickness.unwrap_or_default();
            let source = self.thickness_source(plate.body, thickness, false);
            groups
                .entry((plate.component, (thickness * 1e6).round() as i64, source))
                .or_default()
                .push(plate);
        }
        struct Work {
            component: ComponentUid,
            rules: Result<FeatureUid, FeatureDef<ValueInput>>,
            plates: Vec<PlateCandidate>,
        }
        let work: Vec<Work> = groups
            .into_iter()
            .map(|((component, _, source), plates)| {
                let thickness = plates[0].thickness.unwrap_or_default();
                let rules = match self.rules_of_thickness(component, thickness, source.as_deref()) {
                    Some(uid) => Ok(uid),
                    None => {
                        let source = source.or_else(|| match plates.as_slice() {
                            [only] => self.thickness_source(only.body, thickness, true),
                            _ => None,
                        });
                        Err(plate_rules(
                            source.map_or(ValueInput::Number(thickness), ValueInput::Name),
                        ))
                    }
                };
                Work {
                    component,
                    rules,
                    plates,
                }
            })
            .collect();
        let label = "Convert Solids to Sheet Parts";
        let depth = self.undo_depth();
        // Nothing was converted: the design goes back, `failed` says why.
        let mut none = false;
        let kept = self.all_or_nothing(|doc| {
            let (made, converted) = doc.add_features_with(label, |batch| {
                let mut made = Vec::new();
                let mut converted = Vec::new();
                for group in &work {
                    let rules = match &group.rules {
                        Ok(uid) => *uid,
                        Err(def) => {
                            let uid = batch.add(def, None, group.component)?.uid;
                            made.push(uid);
                            uid
                        }
                    };
                    for plate in &group.plates {
                        let Some(face) = plate.face.clone() else {
                            continue;
                        };
                        let def = FeatureDef::<ValueInput>::SheetConvert(SheetConvertDef {
                            rules,
                            body: plate.body,
                            face,
                            bends: Vec::new(),
                            radius: None,
                            rips: Vec::new(),
                            corner_gap: None,
                            miter: None,
                            development: None,
                            triangles: None,
                            faces: Vec::new(),
                            countersinks: None,
                        });
                        let uid = batch.add(&def, None, group.component)?.uid;
                        converted.push((plate.body, uid, rules));
                    }
                }
                Ok((made, converted))
            })?;
            // What the conversion itself refuses goes, and rules nothing
            // follows any more.
            let mut going = BTreeSet::new();
            for (body, uid, rules) in converted {
                match doc.status(uid) {
                    Some(FeatureStatus::Failed(error)) => {
                        done.failed.push((body, error.message.clone()));
                        going.insert(uid);
                    }
                    _ => done.converted.push((body, uid, rules)),
                }
            }
            for uid in made {
                if done.converted.iter().any(|(_, _, rules)| *rules == uid) {
                    done.rules.push(uid);
                } else {
                    going.insert(uid);
                }
            }
            if done.converted.is_empty() {
                none = true;
                return Err(invalid("nothing was converted"));
            }
            if !going.is_empty() {
                doc.apply(|state| {
                    state.remove_features(&going);
                    Ok((label.to_owned(), ()))
                })?;
            }
            doc.merge_undo(depth, label);
            Ok::<_, ModelError>(())
        });
        match kept {
            Err(_) if none => Ok(done),
            kept => kept.map(|()| done),
        }
    }
}

/// The rules of a plate that is cut and not bent: the defaults of new
/// rules, the process left to the material.
fn plate_rules(thickness: ValueInput) -> FeatureDef<ValueInput> {
    let number = ValueInput::Number;
    let relief = || Relief {
        kind: ReliefKind::Round,
        width: number(1.0),
        depth: number(2.0),
    };
    FeatureDef::SheetRules(SheetRulesDef {
        thickness,
        bend_radius: number(1.0),
        allowance: Allowance::KFactor { k: number(0.44) },
        reference_side: SheetReferenceSide::Front,
        bend_relief: relief(),
        corner_relief: relief(),
        process: None,
        kerf: None,
        flute: None,
        standard_box: None,
        flange_corner_relief: None,
        origin: None,
        manufacturing: None,
    })
}
