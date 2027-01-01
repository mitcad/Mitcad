// SPDX-License-Identifier: MIT
//! Aircraft Load (mitcad#8144): what the air does to the wings, tailplanes
//! and fins of an aircraft study, as a load of a strength study.
//!
//! The load names the aircraft study and is worked out from its solved
//! aircraft for the solve and the view, never saved. Its flight is the one
//! the study was solved in, or an own one with a speed and an angle of attack
//! in its place. Each strip's whole force and moment ([`StripRow::force`])
//! act on the study's bodies of the strip's surface, on the strip's side of
//! the plane of symmetry ([`sides`]); a surface without a body in the study
//! gives none.

use std::sync::Arc;

use mitcad_aero::reader::Frame;
use mitcad_aero::results::StripRow;
use mitcad_aero::surface::Strip;
use mitcad_aero::{AirForces, Condition, Control, Live};
use mitcad_fea::store::StoredResults;
use mitcad_fea::{LineStrip, LoadLine};
use mitcad_vec3::{self as v3, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::aerodynamics::AerodynamicsResults;
use super::{LoadSpec, SimulationStudy, StudyLoad};
use crate::fingerprint::Fingerprint;

/// Millimeters in a meter, and N·mm in a N·m.
const MM: f64 = 1e3;
/// The bodies carry the strips of a side when they reach on it at least this
/// share of the way they reach on the other: a joiner's stub in the other half
/// does not take that half's load, a part of the middle takes both.
const REACHES: f64 = 0.5;
/// The key in the mesh's information.
const KEY: &str = "air_loads";

/// The bodies of a strength study that are a surface of the aircraft.
#[derive(Debug, Clone, PartialEq)]
pub struct SharedSurface {
    /// The surface's place among the aircraft study's.
    pub surface: usize,
    /// The bodies' places in the strength study's order.
    pub bodies: Vec<usize>,
    /// Only one half is modeled: the other half's strips have no body.
    pub half: bool,
    /// The corners of the bodies' boxes in the design (mm).
    pub corners: Vec<Vec3>,
}

/// A surface's strips on the bodies that carry them.
#[derive(Debug, Clone, PartialEq)]
pub struct AppliedSurface {
    pub bodies: Vec<usize>,
    pub lines: Vec<LoadLine>,
}

/// An Aircraft Load worked out.
#[derive(Debug, Clone, PartialEq)]
pub struct AppliedAircraft {
    pub surfaces: Vec<AppliedSurface>,
    pub air: AirLoad,
}

/// The flight of an Aircraft Load as a study's results keep it. The lift and
/// the drag are the whole aircraft's.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AirLoad {
    /// The load's name.
    pub load: String,
    /// m/s.
    pub speed: f64,
    /// Degrees.
    pub angle: f64,
    /// N.
    pub lift: f64,
    pub drag: f64,
    pub lift_coefficient: f64,
    pub drag_coefficient: f64,
    /// The lift in weights; none without a mass.
    pub load_factor: Option<f64>,
    /// The surfaces whose strips act on the study's bodies.
    pub surfaces: Vec<String>,
    /// What acts on the study's bodies: the force (N) and the moment about the
    /// design's origin (N·mm).
    pub force: Vec3,
    pub moment: Vec3,
    /// What the aircraft study says about this flight and these surfaces.
    pub warnings: Vec<String>,
}

impl AirLoad {
    /// Those the results keep, in the loads' order.
    pub fn all_of(results: &StoredResults) -> Vec<Self> {
        let info = serde_json::from_str::<Value>(&results.mesh_info).ok();
        info.and_then(|mut info| serde_json::from_value(info.get_mut(KEY)?.take()).ok())
            .unwrap_or_default()
    }

    /// Its warnings with the load's name before each.
    pub fn told(&self) -> impl Iterator<Item = String> + '_ {
        self.warnings
            .iter()
            .map(|text| format!("{}: {text}", self.load))
    }

    /// Keeps them with the results, as [`super::study_bodies::StudyBodies`].
    pub fn write(loads: &[Self], results: &mut StoredResults) {
        if loads.is_empty() {
            return;
        }
        let mut info: Value =
            serde_json::from_str(&results.mesh_info).unwrap_or_else(|_| json!({}));
        info[KEY] = json!(loads);
        results.mesh_info = info.to_string();
    }
}

/// A value of an Aircraft Load's own flight that a range varies and a kept
/// result has, named `<load>.angle` or `<load>.speed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlightValue {
    /// The angle of attack, degrees.
    Angle,
    /// m/s.
    Speed,
}

impl FlightValue {
    pub const ALL: [Self; 2] = [Self::Angle, Self::Speed];

    fn word(self) -> &'static str {
        match self {
            Self::Angle => "angle",
            Self::Speed => "speed",
        }
    }

    /// The value's name for a load.
    pub fn of_load(self, load: &str) -> String {
        format!("{load}.{}", self.word())
    }

    /// The load and the value a name stands for, whether there is such a load
    /// or not.
    pub fn split(name: &str) -> Option<(&str, Self)> {
        let (load, word) = name.rsplit_once('.')?;
        let value = Self::ALL.into_iter().find(|v| v.word() == word)?;
        Some((load, value))
    }

    /// With its unit, `5°` or `12.5 m/s`.
    pub fn text(self, value: f64) -> String {
        let shown = (value * 1e4).round() / 1e4;
        match self {
            Self::Angle => format!("{shown}°"),
            Self::Speed => format!("{shown} m/s"),
        }
    }

    /// Gives the load this value in place of its own or the solved flight's.
    pub fn put(self, load: &mut StudyLoad, value: Option<f64>) {
        if let LoadSpec::Aircraft { speed, angle, .. } = &mut load.kind {
            match self {
                Self::Angle => *angle = value,
                Self::Speed => *speed = value,
            }
        }
    }
}

/// The key of a strength study whose loads name aircraft studies: `sources`
/// the key of each one's results and the surfaces it shares.
pub fn aircraft_loads_key(base: &str, sources: &[String]) -> String {
    if sources.is_empty() {
        return base.to_owned();
    }
    let mut key = Fingerprint::new("simulation-aircraft-loads-v1");
    key.str(base);
    key.u64(sources.len() as u64);
    for source in sources {
        key.str(source);
    }
    format!("{:032x}", key.finish())
}

/// Why a load cannot be kept, if it cannot.
pub(super) fn check(load: &StudyLoad) -> Result<(), &'static str> {
    let LoadSpec::Aircraft {
        study,
        speed,
        angle,
        ..
    } = &load.kind
    else {
        return Ok(());
    };
    if !load.at.is_empty() {
        return Err(
            "an aircraft's load acts on its wings, tailplanes and fins and names no entity",
        );
    }
    if load.frame.is_some() {
        return Err("an aircraft's load has no direction to give in a coordinate system");
    }
    if study.trim().is_empty() {
        return Err("it names no aircraft study");
    }
    if speed.is_some_and(|v| !(v.is_finite() && v > 0.0)) {
        return Err("its speed must be above 0");
    }
    if angle.is_some_and(|v| !v.is_finite()) {
        return Err("its angle of attack is not finite");
    }
    Ok(())
}

impl SimulationStudy {
    /// The aircraft studies its loads name, in the loads' order.
    pub fn aircraft_studies(&self) -> impl Iterator<Item = (&StudyLoad, &str)> {
        self.loads.iter().filter_map(|load| match &load.kind {
            LoadSpec::Aircraft { study, .. } => Some((load, study.as_str())),
            _ => None,
        })
    }

    /// The Aircraft Load (its place) and the value of its flight a name
    /// stands for.
    pub fn flight_value(&self, name: &str) -> Option<(usize, FlightValue)> {
        let (load, value) = FlightValue::split(name)?;
        let place = self
            .loads
            .iter()
            .position(|own| own.name == load && matches!(own.kind, LoadSpec::Aircraft { .. }))?;
        Some((place, value))
    }

    /// Its loads name another study by its new name; whether one did.
    pub fn follow_study_name(&mut self, old: &str, new: &str) -> bool {
        let mut found = false;
        for load in &mut self.loads {
            if let LoadSpec::Propeller { study, .. } | LoadSpec::Aircraft { study, .. } =
                &mut load.kind
                && study == old
            {
                new.clone_into(study);
                found = true;
            }
        }
        found
    }
}

/// A load's flight: the solved one with the load's own speed and angle of
/// attack in its place.
pub fn flight(live: &Live, load: &StudyLoad) -> Condition {
    let mut at = live.solved().clone();
    if let LoadSpec::Aircraft { speed, angle, .. } = &load.kind {
        at.speed = speed.unwrap_or(at.speed);
        at.angle = angle.unwrap_or(at.angle);
    }
    at
}

/// How far the corners reach to the right and to the left of the plane of
/// symmetry, and which sides' strips act on their bodies.
fn sides(shared: &SharedSurface, frame: &Frame) -> [bool; 2] {
    let reach = |way: f64| {
        shared
            .corners
            .iter()
            .map(|corner| way * v3::dot(v3::sub(*corner, frame.origin), frame.right))
            .fold(0.0, f64::max)
    };
    let (right, left) = (reach(1.0), reach(-1.0));
    if shared.half {
        [right >= left, left > right]
    } else {
        [right > REACHES * left, left > REACHES * right]
    }
}

/// One half's strips as a line from its root to its tip, along the span seen
/// from the front.
fn line(frame: &Frame, strips: &[(&Strip, &StripRow)]) -> Option<LoadLine> {
    let (first, last) = (strips.first()?.0, strips.last()?.0);
    // The mirrored half's strips run from the tip to the root.
    let [inner, outer] = if first.mirrored { [1, 0] } else { [0, 1] };
    let root = first.untwisted_end(inner);
    let across = v3::sub(last.untwisted_end(outer), root);
    let along = v3::unit([0.0, across[1], across[2]])?;
    let distance = |p: Vec3| MM * v3::dot(v3::sub(p, root), along);
    let mut from = 0.0;
    let mut list = Vec::with_capacity(strips.len());
    for (strip, row) in strips {
        let to = distance(strip.untwisted_end(outer));
        // A strip square to the line has no room on it.
        if to <= from {
            return None;
        }
        list.push(LineStrip {
            from,
            to,
            point: frame.design_point(strip.middle()),
            force: frame.design_direction(row.force),
            moment: v3::scale(frame.design_direction(row.turning), MM),
        });
        from = to;
    }
    Some(LoadLine {
        origin: frame.design_point(root),
        direction: frame.design_direction(along),
        about: None,
        strips: list,
    })
}

impl AppliedAircraft {
    /// The load of a solved aircraft in the load's flight on the bodies the
    /// two studies share. Refused in the aircraft study's words where its
    /// method does not hold.
    pub fn of(
        load: &StudyLoad,
        results: &AerodynamicsResults,
        live: &Live,
        shared: &[SharedSurface],
    ) -> Result<Arc<Self>, String> {
        let found = live
            .at(&flight(live, load), &Control::none())
            .map_err(|e| e.to_string())?;
        let mut surfaces = Vec::with_capacity(shared.len());
        for own in shared {
            let mirrored = results
                .aero
                .surfaces
                .get(own.surface)
                .is_some_and(|surface| surface.mirrored);
            let loaded = if mirrored {
                sides(own, &results.frame)
            } else {
                [true, false]
            };
            let mut lines = Vec::new();
            for (other, _) in loaded.iter().enumerate().filter(|(_, on)| **on) {
                let mut strips: Vec<(&Strip, &StripRow)> = results
                    .aero
                    .strips
                    .iter()
                    .zip(&found.strips.rows)
                    .filter(|(s, _)| s.surface == own.surface && s.mirrored == (other == 1))
                    .collect();
                strips.sort_by(|a, b| a.0.place.total_cmp(&b.0.place));
                lines.push(line(&results.frame, &strips).ok_or_else(|| {
                    format!(
                        "the span of {} turns back on itself, so its strips cannot be laid on the bodies",
                        results.aero.surfaces[own.surface].name
                    )
                })?);
            }
            surfaces.push(AppliedSurface {
                bodies: own.bodies.clone(),
                lines,
            });
        }
        let air = air_load(load, results, &found, shared, &surfaces);
        Ok(Arc::new(Self { surfaces, air }))
    }
}

/// The flight's numbers and what is said about it.
fn air_load(
    load: &StudyLoad,
    results: &AerodynamicsResults,
    found: &AirForces,
    shared: &[SharedSurface],
    surfaces: &[AppliedSurface],
) -> AirLoad {
    let strips = || {
        surfaces
            .iter()
            .flat_map(|s| &s.lines)
            .flat_map(|l| &l.strips)
    };
    let name = |k: usize| results.aero.surfaces[k].name.as_str();
    // What begins with a surface's name is about that surface.
    let concerns = |text: &&String| {
        let of = (0..results.aero.surfaces.len()).find(|k| {
            text.strip_prefix(name(*k))
                .is_some_and(|t| t.starts_with(':'))
        });
        of.is_none_or(|k| shared.iter().any(|own| own.surface == k))
    };
    let named = |text: &&String| {
        shared.iter().any(|own| {
            text.strip_prefix(name(own.surface))
                .is_some_and(|t| t.starts_with(':'))
        })
    };
    let mut warnings: Vec<String> = found.warnings.iter().filter(concerns).cloned().collect();
    for text in results.notes.iter().filter(named) {
        if !warnings.contains(text) {
            warnings.push(text.clone());
        }
    }
    AirLoad {
        load: load.name.clone(),
        speed: found.condition.speed,
        angle: found.condition.angle,
        lift: found.forces.lift,
        drag: found.forces.drag,
        lift_coefficient: found.coefficients.lift,
        drag_coefficient: found.coefficients.drag,
        load_factor: found.load_factor,
        surfaces: shared
            .iter()
            .map(|own| name(own.surface).to_owned())
            .collect(),
        force: strips().fold([0.0; 3], |sum, s| v3::add(sum, s.force)),
        moment: strips().fold([0.0; 3], |sum, s| {
            v3::add(sum, v3::add(s.moment, v3::cross(s.point, s.force)))
        }),
        warnings,
    }
}

/// What an Aircraft Load leaves out of a study's numbers, in words.
pub fn notes(study: &SimulationStudy) -> Vec<String> {
    let names: Vec<&str> = study
        .aircraft_studies()
        .map(|(load, _)| load.name.as_str())
        .collect();
    if names.is_empty() {
        return Vec::new();
    }
    vec![format!(
        "the air acts on the wings, tailplanes and fins only: the fuselage's own air load is left out, and the lift stays the same while the wing bends: {}",
        names.join(", ")
    )]
}
