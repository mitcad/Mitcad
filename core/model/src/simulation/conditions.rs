// SPDX-License-Identifier: MIT
//! Conditions a part has round it (mitcad#6151): an elastic support, a mass
//! at a point, a liquid's pressure and a load on a part of a face.
//!
//! What the study keeps of them, their checks and what the solver is given.
//! An area is a sketch's profile, or the outline of one, and a liquid's surface may be a face or a
//! plane of the design; the document finds both when the study is keyed,
//! solved and drawn (`document/simulation_conditions.rs`) and leaves them in
//! the study's `applied` values, which are never saved.

use mitcad_fea::{Liquid, LoadArea, LoadKind, PartLoad};
use mitcad_vec3 as v3;
use serde::{Deserialize, Serialize};

use super::{
    Entities, GLOBAL_AXES, LoadSpec, STANDARD_GRAVITY, SimulationStudy, StudyKind, StudyLoad,
    StudySupport, SupportSpec,
};
use crate::features::{GeomRef, OccurrencePath};
use crate::fingerprint::Fingerprint;
use crate::ids::FeatureUid;
use crate::profile::SegmentGeometry;
use crate::topo::RegionKey;
use crate::transform::Transform;

/// The way an elastic support gives.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ElasticDirection {
    /// Along the faces' normal; they slide freely.
    #[default]
    Normal,
    /// Alike in every direction.
    All,
}

impl ElasticDirection {
    pub(super) fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// The part of a face a force or a pressure acts on: profiles of a sketch
/// that lies on it, or an outline of its own where the sketch went
/// (mitcad#6653).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudyArea {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sketch: Option<FeatureUid>,
    /// The sketch's profiles, one or more.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regions: Vec<RegionKey>,
    /// In place of a sketch: the profiles as they were when it went with
    /// its component's features.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<AreaOutline>,
    /// The occurrence whose placement of the sketch is meant; needed when
    /// its component is placed more than once. An outline is in the
    /// coordinates of the component it places, the design's without one.
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub occurrence: OccurrencePath,
    /// Where it is in the design, found for the solve and the view.
    #[serde(skip)]
    pub applied: Option<LoadArea>,
}

/// The outline of an area that has no sketch: the curves its sketch's
/// profiles had, on their plane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AreaOutline {
    pub origin: [f64; 3],
    /// The plane's axes, the curves' x and y.
    pub x_axis: [f64; 3],
    pub y_axis: [f64; 3],
    /// Closed boundaries, the holes' among them, each its curves in order
    /// round it.
    pub loops: Vec<Vec<SegmentGeometry>>,
}

impl AreaOutline {
    /// Moved by `place`, into the coordinates of the component above.
    pub(crate) fn placed(&self, place: &Transform) -> Self {
        Self {
            origin: place.apply_point(self.origin),
            x_axis: place.apply_vector(self.x_axis),
            y_axis: place.apply_vector(self.y_axis),
            loops: self.loops.clone(),
        }
    }

    /// Why it cannot be kept, if it cannot.
    pub(crate) fn check(&self) -> Result<(), String> {
        let finite = |values: &[f64]| values.iter().all(|v| v.is_finite());
        if !(finite(&self.origin) && finite(&self.x_axis) && finite(&self.y_axis)) {
            return Err("its area's plane is not finite".to_owned());
        }
        if v3::unit(v3::cross(self.x_axis, self.y_axis)).is_none() {
            return Err("its area's plane has no two axes".to_owned());
        }
        if self.loops.is_empty() || self.loops.iter().any(Vec::is_empty) {
            return Err("its area's outline has no curves".to_owned());
        }
        if !self.loops.iter().flatten().all(is_curve) {
            return Err("its area's outline has a curve that cannot be drawn".to_owned());
        }
        Ok(())
    }
}

/// Whether the numbers of an outline's curve make one.
fn is_curve(curve: &SegmentGeometry) -> bool {
    let finite = |values: &[f64]| values.iter().all(|v| v.is_finite());
    let round = |center: &[f64; 2], radii: &[f64], angles: &[f64]| {
        finite(center) && finite(angles) && radii.iter().all(|r| r.is_finite() && *r > 0.0)
    };
    match curve {
        SegmentGeometry::Line { start, end } => finite(start) && finite(end),
        SegmentGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => round(center, &[*radius], &[*start_angle, *end_angle]),
        SegmentGeometry::Circle {
            center,
            radius,
            start,
        } => round(center, &[*radius], &[*start]),
        SegmentGeometry::Ellipse {
            center,
            major_radius,
            minor_radius,
            rotation,
        } => round(center, &[*major_radius, *minor_radius], &[*rotation]),
        SegmentGeometry::EllipseArc {
            center,
            major_radius,
            minor_radius,
            rotation,
            start_angle,
            end_angle,
        } => round(
            center,
            &[*major_radius, *minor_radius],
            &[*rotation, *start_angle, *end_angle],
        ),
        SegmentGeometry::BSpline {
            degree,
            poles,
            weights,
            knots,
            multiplicities,
            periodic,
        } => {
            let degree = *degree as usize;
            let repeated: usize = multiplicities.iter().map(|m| *m as usize).sum();
            !periodic
                && degree >= 1
                && poles.len() > degree
                && poles.iter().all(|pole| finite(pole))
                && (weights.is_empty() || weights.len() == poles.len())
                && weights.iter().all(|w| w.is_finite() && *w > 0.0)
                && finite(knots)
                && knots.windows(2).all(|pair| pair[0] < pair[1])
                && multiplicities.len() == knots.len()
                && repeated == poles.len() + degree + 1
        }
    }
}

/// Water, g/cm³.
pub const WATER_DENSITY: f64 = 1.0;

fn water() -> f64 {
    WATER_DENSITY
}

/// The liquid whose pressure grows with the depth: its density and its
/// surface, a planar face or a plane of the design, or a height.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiquidSpec {
    /// g/cm³.
    #[serde(default = "water")]
    pub density: f64,
    /// The face or plane its surface lies in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<GeomRef>,
    /// The occurrence `surface` is in; needed when its component is placed
    /// more than once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<OccurrencePath>,
    /// Or its height above the design's origin, against gravity (mm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    /// The liquid in the design, found for the solve and the view.
    #[serde(skip)]
    pub applied: Option<Liquid>,
}

pub(super) fn is_false(value: &bool) -> bool {
    !value
}

pub(super) fn no_inertia(inertia: &[f64; 3]) -> bool {
    *inertia == [0.0; 3]
}

pub(super) fn no_axes() -> [[f64; 3]; 3] {
    GLOBAL_AXES
}

/// Why an elastic support cannot be kept, if it cannot.
pub(super) fn check_elastic(at: &Entities, stiffness: f64) -> Result<(), String> {
    if !at.faces_only() {
        return Err("an elastic support takes faces only".to_owned());
    }
    if !(stiffness.is_finite() && stiffness > 0.0) {
        return Err("its stiffness must be positive".to_owned());
    }
    Ok(())
}

/// Why a point mass cannot be kept, if it cannot.
pub(super) fn check_point_mass(
    point: &[f64; 3],
    mass: f64,
    inertia: &[f64; 3],
) -> Result<(), String> {
    if !point.iter().all(|v| v.is_finite()) {
        return Err("its point is not finite".to_owned());
    }
    if !(mass.is_finite() && mass > 0.0) {
        return Err("its mass must be positive".to_owned());
    }
    if !inertia.iter().all(|v| v.is_finite() && *v >= 0.0) {
        return Err("its moments of inertia must not be negative".to_owned());
    }
    Ok(())
}

/// Why a liquid cannot be kept, if it cannot.
pub(super) fn check_liquid(liquid: &LiquidSpec) -> Result<(), String> {
    if !(liquid.density.is_finite() && liquid.density > 0.0) {
        return Err("the liquid's density must be positive".to_owned());
    }
    match (&liquid.surface, liquid.height) {
        (None, None) => {
            Err("pick the liquid's surface, a flat face or a plane, or give its height".to_owned())
        }
        (Some(_), Some(_)) => {
            Err("the liquid's surface is picked or given by its height, not both".to_owned())
        }
        (None, Some(height)) if !height.is_finite() => {
            Err("the liquid's height is not finite".to_owned())
        }
        _ => Ok(()),
    }
}

/// Why a load's area cannot be kept, if it cannot.
pub(super) fn check_area(load: &StudyLoad) -> Result<(), String> {
    let Some(area) = &load.area else {
        return Ok(());
    };
    if !matches!(
        load.kind,
        LoadSpec::Force { .. } | LoadSpec::Pressure { .. }
    ) {
        return Err("only a force or a pressure acts on an area".to_owned());
    }
    match (&area.sketch, &area.outline) {
        (Some(_), Some(_)) => {
            return Err("its area is a sketch's or an outline of its own, not both".to_owned());
        }
        (None, None) => return Err("its area names no sketch".to_owned()),
        (Some(_), None) if area.regions.is_empty() => {
            return Err("its area names no profile".to_owned());
        }
        (None, Some(_)) if !area.regions.is_empty() => {
            return Err("its area names profiles without their sketch".to_owned());
        }
        (None, Some(outline)) => outline.check()?,
        (Some(_), None) => {}
    }
    if !load.at.faces_only() {
        return Err("an area lies on faces; pick no edges or vertices with it".to_owned());
    }
    Ok(())
}

/// Why the load cases cannot be kept with the study's point masses, if they
/// cannot: a mass is there whatever else loads the body.
pub(super) fn check_cases(study: &SimulationStudy) -> Result<(), String> {
    for case in &study.load_cases {
        for (name, _) in &case.loads {
            if study
                .loads
                .iter()
                .any(|l| l.name == *name && matches!(l.kind, LoadSpec::PointMass { .. }))
            {
                return Err(format!(
                    "load case {}: point mass {name} is in every load case, where gravity or rotation pulls it; do not list it",
                    case.name
                ));
            }
        }
    }
    Ok(())
}

/// What the design does not decide about a study's conditions, in words:
/// point masses with nothing that pulls them as the study's only loads.
pub fn problems(study: &SimulationStudy) -> Vec<String> {
    let mut out = Vec::new();
    let needs_loads = matches!(
        study.kind,
        StudyKind::Static | StudyKind::Nonlinear | StudyKind::Buckling | StudyKind::PrintStrength
    );
    if needs_loads
        && !study.loads.is_empty()
        && study
            .loads
            .iter()
            .all(|l| matches!(l.kind, LoadSpec::PointMass { .. }))
        && study.bolts.iter().all(|b| b.suppressed)
    {
        out.push(
            "the study's only loads are point masses, which gravity or rotation must pull; add one of them"
                .to_owned(),
        );
    }
    out
}

/// What a topology study (`"a topology optimization"`) or an infill optimization
/// does not take of them, in words.
pub fn refused_by_optimization(study: &SimulationStudy, what: &str) -> Vec<String> {
    let supports = study
        .supports
        .iter()
        .filter(|support| matches!(support.kind, SupportSpec::Elastic { .. }))
        .map(|support| {
            format!(
                "support {}: {what} takes no elastic support; hold the faces instead",
                support.name
            )
        });
    let loads = study
        .loads
        .iter()
        .filter(|load| matches!(load.kind, LoadSpec::PointMass { .. }))
        .map(|load| {
            format!(
                "load {}: {what} takes no point mass, as it takes no gravity and no rotation",
                load.name
            )
        });
    supports.chain(loads).collect()
}

/// What the study's check says besides its problems: a point mass that
/// nothing pulls, a liquid that does not follow all of the gravity.
pub fn notes(study: &SimulationStudy) -> Vec<String> {
    let mut notes = liquid_notes(study);
    notes.extend(idle_masses(study));
    notes
}

/// A liquid presses by the study's first gravity load at its full size: said
/// when another gravity load or a load case's factor asks for more.
fn liquid_notes(study: &SimulationStudy) -> Vec<String> {
    let gravities: Vec<&str> = study
        .loads
        .iter()
        .filter(|l| matches!(l.kind, LoadSpec::Gravity { .. }))
        .map(|l| l.name.as_str())
        .collect();
    let scaled = study.load_cases.iter().any(|case| {
        case.loads
            .iter()
            .any(|(load, factor)| *factor != 1.0 && gravities.contains(&load.as_str()))
    });
    if gravities.len() < 2 && !scaled {
        return Vec::new();
    }
    study
        .loads
        .iter()
        .filter(|l| {
            matches!(
                l.kind,
                LoadSpec::Pressure {
                    liquid: Some(_),
                    ..
                }
            )
        })
        .map(|l| {
            format!(
                "load {}: the liquid presses by the first gravity load alone, at its full size; other gravity loads and the load cases' factors for gravity do not change it",
                l.name
            )
        })
        .collect()
}

fn idle_masses(study: &SimulationStudy) -> Vec<String> {
    // They vibrate with the bodies (mitcad#6433).
    let vibrates = matches!(study.kind, StudyKind::Modal | StudyKind::Vibration);
    if vibrates || study.loads_the_mass() {
        return Vec::new();
    }
    study
        .loads
        .iter()
        .filter(|l| matches!(l.kind, LoadSpec::PointMass { .. }))
        .map(|l| {
            format!(
                "load {}: the study has no gravity and no rotation, so the point mass pulls nothing",
                l.name
            )
        })
        .collect()
}

/// Gravity in the study: its first gravity load's acceleration, else
/// standard gravity along −Z.
pub fn gravity_of(study: &SimulationStudy) -> [f64; 3] {
    study
        .loads
        .iter()
        .find_map(|load| match load.kind {
            LoadSpec::Gravity { acceleration } => Some(acceleration),
            _ => None,
        })
        .unwrap_or([0.0, 0.0, -STANDARD_GRAVITY])
}

/// The largest angle between gravity and the normal of a liquid's surface,
/// as its sine: a surface picked by eye would lean more.
const LEVEL: f64 = 1e-4;

/// The liquid in the design: `surface` a point and the normal of the plane
/// picked for its surface (none: its height).
pub fn liquid_in_design(
    liquid: &LiquidSpec,
    surface: Option<([f64; 3], [f64; 3])>,
    gravity: [f64; 3],
) -> Result<Liquid, String> {
    let Some(down) = v3::unit(gravity) else {
        return Err("the study's gravity is 0, so the liquid does not press".to_owned());
    };
    let point = match (surface, liquid.height) {
        (Some((point, normal)), _) => {
            let level =
                v3::unit(normal).is_some_and(|normal| v3::norm(v3::cross(normal, down)) <= LEVEL);
            if !level {
                return Err(
                    "the liquid's surface is not level: pick a face or a plane square to gravity"
                        .to_owned(),
                );
            }
            point
        }
        (None, Some(height)) => v3::scale(down, -height),
        (None, None) => return Err("the liquid has no surface".to_owned()),
    };
    Ok(Liquid {
        surface: point,
        down,
        // g/cm³ to t/mm³.
        per_depth: liquid.density * 1e-9 * v3::norm(gravity),
    })
}

/// The solver's load of a force or a pressure on an area or by a liquid;
/// none for one that has neither.
pub(super) fn part_load(load: &StudyLoad, faces: &[u32]) -> Result<Option<LoadKind>, String> {
    let owner = format!("load {}", load.name);
    let area = match &load.area {
        Some(area) => Some(
            area.applied
                .clone()
                .ok_or_else(|| format!("{owner}: its area is not in the design"))?,
        ),
        None => None,
    };
    let part = match &load.kind {
        LoadSpec::Force { force } if area.is_some() => PartLoad::Force(*force),
        LoadSpec::Pressure { pressure, liquid } if area.is_some() || liquid.is_some() => {
            let liquid = match liquid {
                Some(liquid) => Some(
                    liquid
                        .applied
                        .ok_or_else(|| format!("{owner}: its liquid has no surface"))?,
                ),
                None => None,
            };
            PartLoad::Pressure {
                pressure: *pressure,
                liquid,
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(LoadKind::OnPart {
        faces: faces.to_vec(),
        area,
        load: part,
    }))
}

/// Moments of inertia about `axes` as the solver's matrix (kg·mm² to
/// t·mm²).
pub(super) fn inertia_matrix(inertia: &[f64; 3], axes: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            inertia
                .iter()
                .zip(axes)
                .map(|(value, axis)| value * 1e-3 * axis[i] * axis[j])
                .sum()
        })
    })
}

/// Why a support or a load cannot act on a body made a beam or a shell, if
/// it cannot: those have no face for the solver to press on.
pub(super) fn refused_on_member(
    support: Option<&StudySupport>,
    load: Option<&StudyLoad>,
) -> Option<String> {
    if let Some(support) = support
        && matches!(support.kind, SupportSpec::Elastic { .. })
    {
        return Some(format!(
            "support {}: an elastic support holds solid bodies only; pick faces of a solid body",
            support.name
        ));
    }
    let load = load?;
    if load.area.is_some() {
        return Some(format!(
            "load {}: a load on a part of a face acts on solid bodies only; pick a face of a solid body",
            load.name
        ));
    }
    if matches!(
        load.kind,
        LoadSpec::Pressure {
            liquid: Some(_),
            ..
        }
    ) {
        return Some(format!(
            "load {}: a liquid presses on solid bodies only; pick faces of a solid body",
            load.name
        ));
    }
    None
}

/// The key of a study's results with its areas and liquids where the design
/// has them: `base` when it has none.
pub fn conditions_key(base: &str, study: &SimulationStudy) -> String {
    let mut fingerprint = Fingerprint::new("simulation-conditions-v1");
    fingerprint.str(base);
    let mut any = false;
    for load in &study.loads {
        if let Some(area) = &load.area {
            any = true;
            fingerprint.str(&format!("{:?}", area.applied));
        }
        if let LoadSpec::Pressure {
            liquid: Some(liquid),
            ..
        } = &load.kind
        {
            any = true;
            fingerprint.str(&format!("{:?}", liquid.applied));
        }
    }
    if any {
        format!("{:032x}", fingerprint.finish())
    } else {
        base.to_owned()
    }
}

/// How many elements lie across an area of a load, by its size.
const ACROSS_AREA: f64 = 8.0;

/// The most places of an area the mesh is made finer at.
const MOST_PLACES: usize = 2000;

/// The size of the elements on an area and the places the mesh has it at.
pub fn area_mesh_size(area: &LoadArea) -> (f64, Vec<[f64; 3]>) {
    let size = area.area().sqrt() / ACROSS_AREA;
    // A long thin area has many places: they stand further apart.
    let mut step = size;
    let mut places = area.places(step);
    while places.len() > MOST_PLACES {
        step *= 1.5;
        places = area.places(step);
    }
    (size, places)
}
