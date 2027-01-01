// SPDX-License-Identifier: MIT
//! Aerodynamics studies (mitcad#6073): how a modelled fixed-wing aircraft
//! flies, by a vortex lattice whose strips follow their sections
//! (`mitcad_aero`).
//!
//! Here: what a study is set up with ([`StudyAerodynamics`]: which bodies
//! are the wing, the tail, the fin and the fuselage, the control surfaces,
//! the flight, the mass), the aircraft read off the bodies
//! ([`read_aircraft`]), its mass, center of gravity and inertia
//! ([`balance`]), the calculation ([`solve_aerodynamics`]), the results
//! as their file keeps them ([`AerodynamicsResults`]) and which added mass
//! to move for the wanted stability ([`balance_advice`]).

use mitcad_aero::aircraft::LARGEST_MACH;
use mitcad_aero::reader::{
    Frame, ReadSurface, Solid, SurfaceInput, find_directions, read_fuselage, read_surface,
    symmetry_plane,
};
use mitcad_aero::results::{StripStates, USUAL_MARGIN};
use mitcad_aero::{
    AeroResults, Aircraft, Control, ControlKind, ControlSurface, Fuselage, Live, Mass, Model,
    PointMass, Role, Station, Step, Surface, advise,
};
pub use mitcad_airfoil::section::Source;
use mitcad_airfoil::section::{Section, SectionData};
use mitcad_airfoil::table::{self, Row};
use mitcad_airfoil::{Air, Outline, Polar, trained};
use mitcad_vec3::{self as v3, Vec3};
use serde::{Deserialize, Serialize};

use super::cache::SOURCE;
use super::light_results::LightResults;
use super::linked_wing::{LinkedPart, LinkedWing};
use super::{BodyNames, SimulationStudy, StudyBody, StudyKind};
use crate::analysis::PhysicalProperties;
use crate::features::OccurrencePath;
use crate::fingerprint::Fingerprint;
use crate::ids::FeatureUid;
use crate::transform::Transform;

/// The ending of the results files.
pub const RESULTS_SUFFIX: &str = "aero.json";
/// The form of the results file; part of every key.
const FORMAT: u32 = 2;
/// The fastest flight taken, m/s: the method's limit in the air at the
/// ground.
pub const MOST_SPEED: f64 = 100.0;
/// A typed station within this share of the span of a read one takes its
/// place.
const SAME_PLACE: f64 = 0.005;
/// How far a center of gravity may lie beside the plane of symmetry, by the
/// span, before it is told.
const BESIDE: f64 = 0.005;

/// The thickest section, by its chord, the highest lift holds for
/// (`core/aero/README.md`, the wings of NACA TN 1270).
const THICKEST: f64 = 0.18;

/// What a rough skin takes from the highest lift is not calculated: the seven
/// wings of NACA TN 1270 with a rough leading edge lost 18 to 30 % of it.
const ROUGH_STALL: &str = "The stall speed is that of a smooth wing. With a rough surface the real one can be 10 to 20 % higher: fly faster than that.";
/// Sections stretched for their sweep within this share are one.
const SAME_STRETCH: f64 = 1e-3;
/// The sweep of a wing alone (its tangent, 15°) from which its balance is
/// told to be less sure.
const SWEPT_TOLD: f64 = 0.268;

/// The stability margin a study wants unless it says otherwise, by the
/// mean chord.
pub const USUAL_TARGET: f64 = 0.1;
/// The largest margin a study can want.
pub const LARGEST_TARGET: f64 = 0.5;

/// Millimeters in a meter.
const MM: f64 = 1000.0;

/// A wing, tailplane or fin of a study.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudySurface {
    pub name: String,
    pub role: Role,
    /// Its bodies, all of them the study's.
    #[serde(default)]
    pub bodies: Vec<StudyBody>,
    /// The wing whose evaluated shape it has instead of the one read off
    /// its bodies (mitcad#7785).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wing: Option<StudyWing>,
    /// Only one half is modelled: the other one is its mirror image.
    #[serde(default, skip_serializing_if = "is_no")]
    pub mirror: bool,
    /// Values typed over the ones read off the bodies.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stations: Vec<StudyStation>,
    /// Its section's lift, drag and moment as a table of the user's; none:
    /// from the outlines read by `section_source`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub section: Vec<StudySectionRow>,
    /// What gives the sections' data from the outlines; none: the usual
    /// source of its role ([`usual_source`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section_source: Option<Source>,
}

/// The Wing a surface is linked to (mitcad#7785): its stations, twist,
/// dihedral and sections are the evaluated wing's. The bodies that are the
/// wing now, the parts of its structure when a Wing Structure is named,
/// are the surface's beside its own ([`StudySurface::bodies`]), whichever
/// they are after an edit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyWing {
    /// A Wing or a Wing Structure of the timeline.
    pub feature: FeatureUid,
    /// The occurrence that places its component; empty: the first one.
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub occurrence: OccurrencePath,
    /// Whether the control surfaces of the Wing Structure are the
    /// aircraft's; one of the study's with the same name takes its place
    /// value by value.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub controls: bool,
}

fn yes() -> bool {
    true
}

fn is_yes(value: &bool) -> bool {
    *value
}

/// The source of the sections' data unless a surface names one: for each
/// role the one nearer to measurements (`core/airfoil/README.md`). The
/// trained model for a wing; the estimate for a tailplane and a fin, whose
/// thin symmetric sections work about the angle without lift.
pub fn usual_source(role: Role) -> Source {
    match role {
        Role::Wing => Source::Model,
        Role::Tailplane | Role::Fin => Source::Estimate,
    }
}

/// Where a surface's section data come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SectionsBy {
    /// The user's table.
    Table,
    /// The trained model.
    Model,
    Estimate,
}

impl StudySurface {
    /// What gives its sections' data from the outlines, without a table.
    pub fn source(&self) -> Source {
        self.section_source.unwrap_or(usual_source(self.role))
    }

    /// Where its section data come from.
    pub fn sections_by(&self) -> SectionsBy {
        if !self.section.is_empty() {
            return SectionsBy::Table;
        }
        match self.source() {
            Source::Model => SectionsBy::Model,
            Source::Estimate => SectionsBy::Estimate,
        }
    }
}

/// Values typed at a place along a surface.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyStation {
    /// From the root (0) to the tip (1).
    pub at: f64,
    /// mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chord: Option<f64>,
    /// Degrees, nose up positive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twist: Option<f64>,
}

/// A row of a section's table.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudySectionRow {
    pub reynolds: f64,
    /// Degrees.
    pub angle: f64,
    pub lift: f64,
    pub drag: f64,
    /// About the quarter chord, nose up positive.
    #[serde(default)]
    pub moment: f64,
}

/// A control surface of a study: bodies of its own, or a part of its
/// surface given by its ends and its hinge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyControl {
    pub name: String,
    pub kind: ControlKind,
    /// The name of the surface it is on.
    pub surface: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<StudyBody>,
    /// Its ends from the root (0) to the tip (1), and its hinge's place
    /// along the chord (0 at the leading edge); none: read off its bodies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hinge: Option<f64>,
}

/// A mass that is not modelled: a battery, a motor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddedMass {
    pub name: String,
    /// kg.
    pub mass: f64,
    /// In the design's coordinates (mm).
    pub at: [f64; 3],
}

/// An aerodynamics study's own values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyAerodynamics {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub surfaces: Vec<StudySurface>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<StudyControl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fuselage: Vec<StudyBody>,
    /// The direction of flight and the one up, in the design's
    /// coordinates; none: found from the bodies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forward: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up: Option<[f64; 3]>,
    /// m/s; none: the flight with the highest lift-to-drag ratio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    /// The height above the sea, m.
    #[serde(default)]
    pub height: f64,
    /// The air's temperature there, °C.
    #[serde(default = "mild")]
    pub temperature: f64,
    /// The whole flying aircraft's mass, kg; none: the bodies' and the
    /// added masses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass: Option<f64>,
    /// In the design's coordinates (mm); none: from the masses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center_of_gravity: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub added_masses: Vec<AddedMass>,
    /// The skin is rough from the nose on, as a 3D printed one.
    #[serde(default, skip_serializing_if = "is_no")]
    pub rough_surface: bool,
    /// The drag of what is not modelled as an area (mm²): a landing
    /// gear, wires.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub extra_drag_area: f64,
    /// The stability margin the advice on the masses aims at, by the mean
    /// chord. It changes no result.
    #[serde(default = "usual_target", skip_serializing_if = "is_usual_target")]
    pub target_margin: f64,
}

fn usual_target() -> f64 {
    USUAL_TARGET
}

fn is_usual_target(value: &f64) -> bool {
    *value == USUAL_TARGET
}

fn is_no(value: &bool) -> bool {
    !*value
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

fn mild() -> f64 {
    15.0
}

impl Default for StudyAerodynamics {
    fn default() -> Self {
        Self {
            surfaces: Vec::new(),
            controls: Vec::new(),
            fuselage: Vec::new(),
            forward: None,
            up: None,
            speed: None,
            height: 0.0,
            temperature: mild(),
            mass: None,
            center_of_gravity: None,
            added_masses: Vec::new(),
            rough_surface: false,
            extra_drag_area: 0.0,
            target_margin: USUAL_TARGET,
        }
    }
}

impl StudyAerodynamics {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Whether a surface is linked to a Wing, whose bodies the study then
    /// has without naming them.
    pub fn is_linked(&self) -> bool {
        self.surfaces.iter().any(|s| s.wing.is_some())
    }

    /// Why a study cannot keep the values, if it cannot.
    pub fn check(&self, study: &SimulationStudy, names: &BodyNames<'_>) -> Result<(), String> {
        let name = &study.name;
        if study.kind != StudyKind::Aerodynamics {
            return if self.is_default() {
                Ok(())
            } else {
                Err(format!(
                    "{name}: only an aircraft study takes an aircraft's surfaces, flight and mass"
                ))
            };
        }
        self.check_values(study, names)
            .map_err(|e| format!("{name}: {e}"))
    }

    fn check_values(&self, study: &SimulationStudy, called: &BodyNames<'_>) -> Result<(), String> {
        // Each body has one part in the aircraft.
        let mut taken = vec![false; study.bodies.len()];
        let mut take = |owner: &str, named: &[StudyBody]| {
            for body in named {
                let i = study
                    .body_index(body.body, &body.occurrence)
                    .map_err(|e| format!("{owner}: body {}: {e}", called.placed(body)))?;
                if std::mem::replace(&mut taken[i], true) {
                    return Err(format!(
                        "{owner}: body {} is already another part of the aircraft",
                        called.placed(body)
                    ));
                }
            }
            Ok(())
        };
        let share = |v: f64| v.is_finite() && (0.0..=1.0).contains(&v);
        let mut names: Vec<&str> = Vec::new();
        for surface in &self.surfaces {
            let label = surface.name.as_str();
            if label.trim().is_empty() {
                return Err("a surface needs a name".to_owned());
            }
            if names.contains(&label) {
                return Err(format!("{label} is listed more than once"));
            }
            names.push(label);
            take(label, &surface.bodies)?;
            for station in &surface.stations {
                if !share(station.at) {
                    return Err(format!(
                        "{label}: a place along it must be from 0 at the root to 1 at the tip"
                    ));
                }
                if station.chord.is_some_and(|c| !(c.is_finite() && c > 0.0)) {
                    return Err(format!("{label}: a chord must be above 0"));
                }
                if station
                    .twist
                    .is_some_and(|t| !(t.is_finite() && t.abs() <= 45.0))
                {
                    return Err(format!("{label}: a twist must be from -45 to 45°"));
                }
            }
            section_polar(&surface.section, 1.0)
                .map_err(|e| format!("{label}: its section's table: {e}"))?;
        }
        let mut controls: Vec<&str> = Vec::new();
        for control in &self.controls {
            let label = control.name.as_str();
            if label.trim().is_empty() {
                return Err("a control surface needs a name".to_owned());
            }
            if controls.contains(&label) {
                return Err(format!("{label} is listed more than once"));
            }
            controls.push(label);
            let Some(surface) = self.surfaces.iter().find(|s| s.name == control.surface) else {
                return Err(format!("{label}: there is no surface {}", control.surface));
            };
            if surface.role == Role::Fin && control.kind != ControlKind::Rudder {
                return Err(format!("{label}: a fin takes a rudder only"));
            }
            if surface.role != Role::Fin && control.kind == ControlKind::Rudder {
                return Err(format!("{label}: a rudder is on a fin"));
            }
            take(label, &control.bodies)?;
            let given = [control.from, control.to, control.hinge];
            // (What is left out of one on a linked wing is the wing's.)
            if surface.wing.is_none()
                && control.bodies.is_empty()
                && given.iter().any(Option::is_none)
            {
                return Err(format!(
                    "{label}: it needs a body, or its two ends and its hinge"
                ));
            }
            if given.iter().flatten().any(|&v| !share(v)) {
                return Err(format!(
                    "{label}: its ends and its hinge must be from 0 to 1"
                ));
            }
            if let (Some(from), Some(to)) = (control.from, control.to)
                && from >= to
            {
                return Err(format!("{label}: it must end farther out than it begins"));
            }
            if control
                .hinge
                .is_some_and(|h| h != 0.0 && !(0.3..=0.98).contains(&h))
            {
                return Err(format!(
                    "{label}: its hinge must be from 0.3 to 0.98 of the chord, or 0 when the whole section turns"
                ));
            }
        }
        take("the fuselage", &self.fuselage)?;
        for (word, direction) in [("forward", self.forward), ("up", self.up)] {
            if direction.is_some_and(|d| v3::unit(d).is_none()) {
                return Err(format!("the direction {word} must not be zero"));
            }
        }
        if self
            .speed
            .is_some_and(|v| !(v.is_finite() && v > 0.0 && v <= MOST_SPEED))
        {
            return Err(format!(
                "the speed must be above 0 and at most {MOST_SPEED} m/s"
            ));
        }
        self.air()?;
        if self.mass.is_some_and(|m| !(m.is_finite() && m > 0.0)) {
            return Err("the mass must be above 0".to_owned());
        }
        if self
            .center_of_gravity
            .is_some_and(|c| c.iter().any(|v| !v.is_finite()))
        {
            return Err("the center of gravity must be a finite point".to_owned());
        }
        for added in &self.added_masses {
            let label = &added.name;
            if label.trim().is_empty() {
                return Err("an added mass needs a name".to_owned());
            }
            if !(added.mass.is_finite() && added.mass > 0.0)
                || added.at.iter().any(|v| !v.is_finite())
            {
                return Err(format!(
                    "{label}: it needs a mass above 0 and a finite point"
                ));
            }
        }
        if let Some(mass) = self.mass {
            let added: f64 = self.added_masses.iter().map(|a| a.mass).sum();
            if added > mass {
                return Err(format!(
                    "the added masses weigh {} kg, more than the whole aircraft's {mass} kg",
                    rounded(added)
                ));
            }
        }
        if !(self.extra_drag_area.is_finite() && self.extra_drag_area >= 0.0) {
            return Err("the extra drag area must be 0 or above".to_owned());
        }
        if !(self.target_margin.is_finite() && (0.0..=LARGEST_TARGET).contains(&self.target_margin))
        {
            return Err(format!(
                "the wanted stability margin must be from 0 to {LARGEST_TARGET} of the mean chord"
            ));
        }
        Ok(())
    }

    /// What keeps the study from being solved besides its bodies.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if !self.surfaces.iter().any(|s| s.role == Role::Wing) {
            problems.push("no wing is chosen".to_owned());
        }
        for surface in &self.surfaces {
            let own = |c: &StudyControl| c.surface == surface.name && !c.bodies.is_empty();
            if surface.wing.is_none() && surface.bodies.is_empty() && !self.controls.iter().any(own)
            {
                problems.push(format!("{} has no body", surface.name));
            }
        }
        problems
    }

    pub fn air(&self) -> Result<Air, String> {
        Air::at(self.height, self.temperature)
    }

    /// The values the aircraft is read with.
    fn reading(&self) -> Self {
        Self {
            surfaces: self.surfaces.clone(),
            controls: self.controls.clone(),
            fuselage: self.fuselage.clone(),
            forward: self.forward,
            up: self.up,
            rough_surface: self.rough_surface,
            ..Self::default()
        }
    }

    /// The parts a study's bodies are: the index of a surface for each body
    /// of a surface or of a control surface on it.
    pub fn surface_of_bodies(&self, study: &SimulationStudy) -> Vec<Option<usize>> {
        let mut found = vec![None; study.bodies.len()];
        for (k, surface) in self.surfaces.iter().enumerate() {
            let controls = self
                .controls
                .iter()
                .filter(|c| c.surface == surface.name)
                .flat_map(|c| &c.bodies);
            for body in surface.bodies.iter().chain(controls) {
                if let Ok(i) = study.body_index(body.body, &body.occurrence) {
                    found[i] = Some(k);
                }
            }
        }
        found
    }

    /// The bodies of the surfaces modelled by one half, their control
    /// surfaces' among them: the aircraft has their mirror images too.
    pub fn mirrored_bodies<'a>(&self, study: &'a SimulationStudy) -> Vec<&'a StudyBody> {
        study
            .bodies
            .iter()
            .zip(self.surface_of_bodies(study))
            .filter(|(_, surface)| surface.is_some_and(|k| self.surfaces[k].mirror))
            .map(|(body, _)| body)
            .collect()
    }
}

impl StudyAerodynamics {
    /// Which of a study's bodies are the fuselage.
    pub fn is_fuselage(&self, study: &SimulationStudy) -> Vec<bool> {
        let mut found = vec![false; study.bodies.len()];
        for body in &self.fuselage {
            if let Ok(i) = study.body_index(body.body, &body.occurrence) {
                found[i] = true;
            }
        }
        found
    }
}

fn rounded(value: f64) -> f64 {
    (value * 1e4).round() / 1e4
}

/// The polar of a section's table; none without a table.
fn section_polar(rows: &[StudySectionRow], aspect: f64) -> Result<Option<Polar>, String> {
    if rows.is_empty() {
        return Ok(None);
    }
    let mut table: Vec<(f64, Vec<Row>)> = Vec::new();
    let mut sorted = rows.to_vec();
    sorted.sort_by(|a, b| a.reynolds.total_cmp(&b.reynolds));
    for row in sorted {
        let values = [row.reynolds, row.angle, row.lift, row.drag, row.moment];
        if values.iter().any(|v| !v.is_finite()) || row.reynolds <= 0.0 || row.drag < 0.0 {
            return Err(
                "each row needs a Reynolds number above 0, an angle, a lift and a drag".to_owned(),
            );
        }
        let read = Row {
            degrees: row.angle,
            cl: row.lift,
            cd: row.drag,
            cm: row.moment,
        };
        match table.last_mut() {
            Some((reynolds, list)) if *reynolds == row.reynolds => list.push(read),
            _ => table.push((row.reynolds, vec![read])),
        }
    }
    table::polar(&table, aspect).map(Some)
}

/// What a results key follows of a body besides the study's values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyedBody {
    pub version: u128,
    pub placement: Transform,
    /// g/cm³.
    pub density: f64,
    /// Whether anything sets its material.
    pub has_material: bool,
}

fn key_of(tag: &str, values: &StudyAerodynamics, bodies: &[KeyedBody], masses: bool) -> String {
    let mut fingerprint = Fingerprint::new(tag);
    fingerprint.u32(FORMAT);
    fingerprint.str(SOURCE);
    fingerprint.str(&serde_json::to_string(values).expect("the values always serialize"));
    fingerprint.u64(bodies.len() as u64);
    let number = |fingerprint: &mut Fingerprint, value: f64| {
        fingerprint.bytes(&value.to_bits().to_le_bytes());
    };
    for body in bodies {
        fingerprint.u128(body.version);
        for value in body
            .placement
            .linear
            .iter()
            .flatten()
            .chain(&body.placement.translation)
        {
            number(&mut fingerprint, *value);
        }
        if masses {
            number(&mut fingerprint, body.density);
            fingerprint.u32(u32::from(body.has_material));
        }
    }
    format!("{:032x}", fingerprint.finish())
}

/// The key of a study's results: its values, its bodies' shapes, places and
/// densities, and the code. Not its name, nor the wanted margin, which the
/// results are only read with.
pub fn aerodynamics_key(values: &StudyAerodynamics, bodies: &[KeyedBody]) -> String {
    let solved = StudyAerodynamics {
        target_margin: USUAL_TARGET,
        ..values.clone()
    };
    key_of("simulation-aerodynamics-v6", &solved, bodies, true)
}

/// The key of the aircraft read: the flight and the masses are left out.
pub fn surfaces_key(values: &StudyAerodynamics, bodies: &[KeyedBody]) -> String {
    key_of(
        "simulation-aerodynamics-surfaces-v4",
        &values.reading(),
        bodies,
        false,
    )
}

/// A body of the study where the design places it.
#[derive(Debug, Clone, Default)]
pub struct AircraftBody {
    /// Its name in words.
    pub name: String,
    /// Empty for a body that is no part of the aircraft's outside.
    pub solid: Solid,
    /// With its material's density; none when it has no volume.
    pub properties: Option<PhysicalProperties>,
    pub has_material: bool,
    /// It only shows where a wing's structure is, which stands in its place
    /// (mitcad#7196): its shape may be a surface's, its mass is not counted.
    pub reference: bool,
}

/// The aircraft as read off the bodies, with the values typed over them.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadAircraft {
    pub frame: Frame,
    /// Each with its outlines and what to check about it.
    pub surfaces: Vec<ReadSurface>,
    /// For each surface's stations, whether the chord and the twist are
    /// typed.
    pub typed: Vec<Vec<[bool; 2]>>,
    pub controls: Vec<ControlSurface>,
    pub fuselage: Option<Fuselage>,
}

impl ReadAircraft {
    /// What the user should check, in words.
    pub fn notes(&self) -> Vec<String> {
        self.surfaces
            .iter()
            .flat_map(|s| s.notes.iter().cloned())
            .collect()
    }
}

/// The share of the way along a surface at each of its stations.
fn places(stations: &[Station]) -> Vec<f64> {
    let mut way = vec![0.0];
    for w in stations.windows(2) {
        let (a, b) = (w[0].leading, w[1].leading);
        way.push(way[way.len() - 1] + (b[1] - a[1]).hypot(b[2] - a[2]));
    }
    let whole = way[way.len() - 1];
    way.iter().map(|v| v / whole).collect()
}

/// The index of the station at a place, put in between its neighbors when
/// there is none.
fn station_at(surface: &mut Surface, typed: &mut Vec<[bool; 2]>, at: f64) -> usize {
    let places = places(&surface.stations);
    if let Some(i) = places.iter().position(|p| (p - at).abs() <= SAME_PLACE) {
        return i;
    }
    let i = places
        .iter()
        .position(|&p| p > at)
        .unwrap_or(places.len() - 1)
        .max(1);
    let (a, b) = (surface.stations[i - 1], surface.stations[i]);
    let t = (at - places[i - 1]) / (places[i] - places[i - 1]);
    let between = Station {
        section: if t < 0.5 { a.section } else { b.section },
        ..a.toward(&b, t)
    };
    surface.stations.insert(i, between);
    typed.insert(i, [false; 2]);
    i
}

/// The place along `right` (mm) of the plane of symmetry of an aircraft
/// with linked surfaces: the root of a wing with both its halves; for half
/// a wing the middle of what is there whole, else its root.
fn linked_middle(
    values: &StudyAerodynamics,
    inputs: &[SurfaceInput],
    links: &[Option<LinkedWing>],
    right: Vec3,
) -> f64 {
    let linked = |wing: bool| {
        links
            .iter()
            .zip(&values.surfaces)
            .filter(move |(_, s)| (s.role == Role::Wing) == wing)
            .filter_map(|(link, _)| link.as_ref())
    };
    if let Some(whole) = linked(true).find(|link| link.is_whole()) {
        return whole.root(right);
    }
    let Some(half) = linked(true).next() else {
        return symmetry_plane(inputs, right);
    };
    if let Some(tail) = linked(false).find(|link| link.is_whole()) {
        return tail.root(right);
    }
    // The middle of the surfaces read off whole bodies.
    let whole: Vec<SurfaceInput> = inputs
        .iter()
        .filter(|input| !input.half && !input.solids.is_empty())
        .map(|input| SurfaceInput {
            name: input.name,
            role: Role::Wing,
            solids: input.solids.clone(),
            half: false,
            controls: Vec::new(),
        })
        .collect();
    if whole.is_empty() {
        half.root(right)
    } else {
        symmetry_plane(&whole, right)
    }
}

/// The control surfaces of a linked surface, the `k`th: the wing's own with
/// what the study types over them, then the study's others, which need
/// their place.
fn linked_controls(
    k: usize,
    given: &StudySurface,
    parts: Vec<LinkedPart>,
    typed: &[&StudyControl],
) -> Result<Vec<ControlSurface>, String> {
    let mut found: Vec<ControlSurface> = parts
        .into_iter()
        .map(|part| {
            let own = typed.iter().find(|c| c.name == part.name);
            ControlSurface {
                kind: own.map_or(part.kind, |c| c.kind),
                surface: k,
                from: own.and_then(|c| c.from).unwrap_or(part.from),
                to: own.and_then(|c| c.to).unwrap_or(part.to),
                hinge: own.and_then(|c| c.hinge).unwrap_or(part.hinge),
                name: part.name,
            }
        })
        .collect();
    for control in typed {
        if found.iter().any(|c| c.name == control.name) {
            continue;
        }
        let place = control.from.zip(control.to).zip(control.hinge);
        let Some(((from, to), hinge)) = place else {
            return Err(format!(
                "{}: the wing {} is linked to has no control surface of this name: it needs its two ends and its hinge",
                control.name, given.name
            ));
        };
        found.push(ControlSurface {
            name: control.name.clone(),
            kind: control.kind,
            surface: k,
            from,
            to,
            hinge,
        });
    }
    if let Some(turned) = found.iter().find(|c| c.from >= c.to) {
        return Err(format!(
            "{}: it must end farther out than it begins",
            turned.name
        ));
    }
    Ok(found)
}

/// Reads the aircraft off the bodies (in the study's order).
pub fn read_aircraft(
    study: &SimulationStudy,
    bodies: &[AircraftBody],
    control: &Control,
) -> Result<ReadAircraft, String> {
    read_linked_aircraft(study, bodies, &[], control)
}

/// [`read_aircraft`] with the wings its surfaces are linked to, in the
/// surfaces' order (mitcad#7785); a surface without one is read off its
/// bodies.
pub fn read_linked_aircraft(
    study: &SimulationStudy,
    bodies: &[AircraftBody],
    links: &[Option<LinkedWing>],
    control: &Control,
) -> Result<ReadAircraft, String> {
    let values = &study.aerodynamics;
    let link = |k: usize| links.get(k).and_then(Option::as_ref);
    let solids = |named: &[StudyBody]| -> Vec<&Solid> {
        named
            .iter()
            .filter_map(|b| study.body_index(b.body, &b.occurrence).ok())
            .filter_map(|i| bodies.get(i))
            .map(|b| &b.solid)
            .collect()
    };
    let on = |surface: &StudySurface| {
        let name = surface.name.clone();
        values
            .controls
            .iter()
            .enumerate()
            .filter(move |(_, c)| c.surface == name)
    };
    let inputs: Vec<SurfaceInput> = values
        .surfaces
        .iter()
        .enumerate()
        .map(|(k, surface)| {
            let read = link(k).is_none();
            SurfaceInput {
                name: &surface.name,
                role: surface.role,
                solids: if read {
                    solids(&surface.bodies)
                } else {
                    Vec::new()
                },
                half: surface.mirror,
                controls: on(surface)
                    .filter(|_| read)
                    .flat_map(|(_, c)| solids(&c.bodies))
                    .collect(),
            }
        })
        .collect();
    let words = |e: mitcad_aero::AeroError| e.to_string();
    let (forward, up) = match (values.forward, values.up) {
        (Some(forward), Some(up)) => (forward, up),
        (forward, up) => {
            // A linked wing says which way its nose and its upper side are.
            let known = values
                .surfaces
                .iter()
                .enumerate()
                .filter(|(_, s)| s.role == Role::Wing)
                .find_map(|(k, _)| link(k)?.directions());
            let found = match known {
                Some(found) => found,
                None => find_directions(&inputs).map_err(words)?,
            };
            (forward.unwrap_or(found.0), up.unwrap_or(found.1))
        }
    };
    let turned = Frame::new([0.0; 3], forward, up).map_err(words)?;
    let beside = linked_middle(values, &inputs, links, turned.right);
    let frame = Frame {
        origin: v3::scale(turned.right, beside),
        ..turned
    };
    let mut surfaces = Vec::with_capacity(inputs.len());
    let mut all_typed = Vec::with_capacity(inputs.len());
    let mut controls = Vec::with_capacity(values.controls.len());
    for (k, (input, given)) in inputs.iter().zip(&values.surfaces).enumerate() {
        let (mut read, parts) = match link(k) {
            Some(link) => {
                let found = link.read(&given.name, given.role, given.mirror, &frame)?;
                (found.read, Some(found.controls))
            }
            None => (read_surface(input, &frame, control).map_err(words)?, None),
        };
        let mut typed = vec![[false; 2]; read.surface.stations.len()];
        for station in &given.stations {
            let i = station_at(&mut read.surface, &mut typed, station.at);
            let own = &mut read.surface.stations[i];
            if let Some(chord) = station.chord {
                // About the quarter chord, where the lift acts.
                own.leading[0] += 0.25 * (own.chord - chord / MM);
                own.chord = chord / MM;
                typed[i][0] = true;
            }
            if let Some(twist) = station.twist {
                own.twist = twist.to_radians();
                typed[i][1] = true;
            }
        }
        let thickness = read
            .outlines
            .iter()
            .map(Outline::thickness)
            .fold(0.0, f64::max);
        if given.section.is_empty() && thickness > THICKEST + 0.005 {
            let name = &given.name;
            read.notes.push(format!(
                "{name}: its section is {:.0} % thick. Above 18 % the highest lift comes out too high, so the real stall speed is higher.",
                100.0 * thickness
            ));
        }
        if given.sections_by() == SectionsBy::Model {
            let name = &given.name;
            let mut least = f64::INFINITY;
            for outline in &read.outlines {
                let known = trained::confidence(outline).map_err(|e| format!("{name}: {e}"))?;
                least = least.min(known);
            }
            if least < trained::SOUND {
                read.notes.push(format!(
                    "{name}: the trained section model does not know an outline like this one. Check that the bodies have a clean airfoil section, or give the section's own table."
                ));
            }
        }
        let is_read = parts.is_none();
        if let Some(parts) = parts {
            let typed: Vec<&StudyControl> = on(given).map(|(_, c)| c).collect();
            controls.extend(linked_controls(k, given, parts, &typed)?);
        }
        let mut next = 0;
        for (_, control) in on(given).filter(|_| is_read) {
            // Several bodies of one control are its left and right one.
            let own = &read.controls[next..next + control.bodies.len()];
            next += control.bodies.len();
            let over = |k: usize, start: f64, pick: fn(f64, f64) -> f64| {
                own.iter().map(|c| c[k]).fold(start, pick)
            };
            let hinges: f64 = own.iter().map(|c| c[2]).sum();
            controls.push(ControlSurface {
                name: control.name.clone(),
                kind: control.kind,
                surface: k,
                from: control.from.unwrap_or_else(|| over(0, 1.0, f64::min)),
                to: control.to.unwrap_or_else(|| over(1, 0.0, f64::max)),
                hinge: control.hinge.unwrap_or(hinges / own.len().max(1) as f64),
            });
        }
        // Each control's sections are its own when there are several.
        let ends: Vec<f64> = controls
            .iter()
            .filter(|c| c.surface == k)
            .flat_map(|c| [c.from, c.to])
            .collect();
        if ends.len() > 2 {
            for end in ends {
                station_at(&mut read.surface, &mut typed, end);
            }
        }
        surfaces.push(read);
        all_typed.push(typed);
    }
    // In the study's order, as the user sees them; a linked wing's after
    // them.
    controls.sort_by_key(|c| {
        let place = values.controls.iter().position(|own| own.name == c.name);
        place.unwrap_or(usize::MAX)
    });
    let fuselage = if values.fuselage.is_empty() {
        None
    } else {
        let own = solids(&values.fuselage);
        Some(read_fuselage(&own, &frame, values.rough_surface, control).map_err(words)?)
    };
    Ok(ReadAircraft {
        frame,
        surfaces,
        typed: all_typed,
        controls,
        fuselage,
    })
}

/// The aircraft's mass, center of gravity and inertia, in its axes, with
/// what to know about them in words.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Balance {
    /// None when neither the bodies nor the study give a mass.
    pub mass: Option<Mass>,
    pub notes: Vec<String>,
}

/// Masses put together: the inertia about the common center of gravity.
fn together(parts: &[Mass]) -> Option<Mass> {
    let mass: f64 = parts.iter().map(|p| p.mass).sum();
    if mass <= 0.0 {
        return None;
    }
    let center = v3::scale(
        parts
            .iter()
            .fold([0.0; 3], |sum, p| v3::add_scaled(sum, p.center, p.mass)),
        1.0 / mass,
    );
    let mut inertia = [[0.0; 3]; 3];
    for part in parts {
        let r = v3::sub(part.center, center);
        let r2 = v3::dot(r, r);
        for i in 0..3 {
            for j in 0..3 {
                let shift = if i == j { r2 } else { 0.0 } - r[i] * r[j];
                inertia[i][j] += part.inertia[i][j] + part.mass * shift;
            }
        }
    }
    Some(Mass {
        mass,
        center,
        inertia,
    })
}

/// Works the masses out: the bodies' by their materials (a half that is
/// modelled once counts twice), the added ones, and the typed mass and
/// center of gravity in their place. With a typed mass the bodies are
/// counted heavier or lighter so that the whole weighs it.
pub fn balance(
    study: &SimulationStudy,
    bodies: &[AircraftBody],
    frame: &Frame,
    span: f64,
) -> Balance {
    let values = &study.aerodynamics;
    let mut notes = Vec::new();
    let mut own = Vec::new();
    let surfaces = values.surface_of_bodies(study);
    for (body, surface) in bodies.iter().zip(surfaces) {
        if body.reference {
            notes.push(format!(
                "Body {} is the wing that a wing structure is made in: only the structure's parts are counted.",
                body.name
            ));
            continue;
        }
        let Some(properties) = body.properties.filter(|p| p.mass > 0.0) else {
            notes.push(format!(
                "Body {} has no volume or no density: its mass is not counted.",
                body.name
            ));
            continue;
        };
        if !body.has_material {
            notes.push(format!(
                "Body {} has no material of its own: it is counted as the default material.",
                body.name
            ));
        }
        let part = Mass {
            mass: properties.mass,
            center: frame.point(properties.center_of_mass),
            inertia: frame.inertia(properties.inertia),
        };
        own.push(part);
        if surface.is_some_and(|k| values.surfaces[k].mirror) {
            let mut image = part;
            image.center[1] = -image.center[1];
            for (i, j) in [(0, 1), (1, 0), (1, 2), (2, 1)] {
                image.inertia[i][j] = -image.inertia[i][j];
            }
            own.push(image);
        }
    }
    let added: f64 = values.added_masses.iter().map(|a| a.mass).sum();
    let modelled: f64 = own.iter().map(|p| p.mass).sum();
    if let Some(mass) = values.mass
        && modelled > 0.0
    {
        let times = (mass - added) / modelled;
        for part in &mut own {
            part.mass *= times;
            part.inertia = part.inertia.map(|row| row.map(|v| v * times));
        }
        if (times - 1.0).abs() > 0.01 {
            notes.push(format!(
                    "The bodies weigh {} kg by their materials. They are counted {:.2} times as heavy, so that the aircraft weighs {mass} kg.",
                    rounded(modelled),
                    times
                ));
        }
    }
    own.extend(values.added_masses.iter().map(|a| Mass {
        mass: a.mass,
        center: frame.point(a.at),
        inertia: [[0.0; 3]; 3],
    }));
    let typed_center = values.center_of_gravity.map(|c| frame.point(c));
    let mass = match (values.mass, typed_center) {
        // Nothing to spread the typed mass over: with its center it is
        // enough for level flight.
        (Some(mass), Some(center)) if modelled <= 0.0 => {
            notes.push("No body has a mass: the inertia is not known.".to_owned());
            Some(Mass {
                mass,
                center,
                inertia: [[0.0; 3]; 3],
            })
        }
        (Some(_), None) if modelled <= 0.0 => {
            notes.push("No body has a mass: give the center of gravity too.".to_owned());
            None
        }
        (_, center) => together(&own).map(|found| Mass {
            center: center.unwrap_or(found.center),
            ..found
        }),
    };
    if let Some(found) = &mass
        && found.center[1].abs() > BESIDE * span
    {
        let away = MM * found.center[1].abs();
        notes.push(if found.center[1] > 0.0 {
            format!("The center of gravity lies {away:.0} mm to the right of the middle: the aircraft rolls that way.")
        } else {
            format!("The center of gravity lies {away:.0} mm to the left of the middle: the aircraft rolls that way.")
        });
    }
    Balance { mass, notes }
}

/// The data of each station's section, surface by surface; `source` in place
/// of the surfaces' own ones. The outlines are cut along the flight, and a
/// swept strip's section works in the air across the sweep, by whose shorter
/// chord it is thicker and more bent ([`Surface::stretches`]). A table stays:
/// it is one of the section across the sweep.
fn sections(
    values: &StudyAerodynamics,
    read: &ReadAircraft,
    source: Option<Source>,
    control: &Control,
) -> Result<Vec<Box<dyn SectionData>>, String> {
    let mut sections: Vec<Box<dyn SectionData>> = Vec::new();
    for (k, (found, given)) in read.surfaces.iter().zip(&values.surfaces).enumerate() {
        let surface = &found.surface;
        let aspect = surface.span().powi(2) / surface.area();
        let in_words = |e: String| format!("{}: {e}", surface.name);
        let polar = section_polar(&given.section, aspect).map_err(in_words)?;
        // Stations with the same outline share its curves.
        let mut by_outline: Vec<Vec<(f64, Polar)>> = vec![Vec::new(); found.outlines.len()];
        let stations = surface.stations.iter().zip(places(&surface.stations));
        for ((station, place), stretch) in stations.zip(surface.stretches()) {
            // The hinge of the control surface at the station, else of the
            // nearest one.
            let away = |c: &ControlSurface| (c.from - place).max(place - c.to).max(0.0);
            let hinge = read
                .controls
                .iter()
                .filter(|c| c.surface == k)
                .min_by(|a, b| away(a).total_cmp(&away(b)))
                .map(|c| c.hinge);
            let section = match &polar {
                Some(polar) => Section::new(polar.clone(), hinge),
                None => {
                    let outline = found.outlines[station.section].stretched(stretch);
                    let kept = &mut by_outline[station.section];
                    let same = |(by, _): &&(f64, Polar)| (by - stretch).abs() < SAME_STRETCH;
                    let known = kept.iter().find(same).map(|(_, own)| own.clone());
                    let own = match known {
                        Some(own) => own,
                        None => {
                            control.check().map_err(|e| e.to_string())?;
                            let own = source
                                .unwrap_or(given.source())
                                .polar(&outline, aspect)
                                .map_err(in_words)?;
                            kept.push((stretch, own.clone()));
                            own
                        }
                    };
                    let section = Section::new(own, hinge);
                    if values.rough_surface {
                        section.roughened(outline.thickness())
                    } else {
                        section
                    }
                }
            };
            sections.push(Box::new(section));
        }
    }
    Ok(sections)
}

/// The aircraft for the calculation.
fn aircraft(
    values: &StudyAerodynamics,
    read: &ReadAircraft,
    mass: Option<Mass>,
    control: &Control,
) -> Result<Aircraft, String> {
    // Each station has a section of its own, in the order of `sections`.
    let mut count = 0;
    let surfaces = read
        .surfaces
        .iter()
        .map(|found| {
            let mut surface = found.surface.clone();
            for station in &mut surface.stations {
                station.section = count;
                count += 1;
            }
            surface
        })
        .collect();
    Ok(Aircraft {
        surfaces,
        controls: read.controls.clone(),
        sections: sections(values, read, None, control)?,
        fuselage: read.fuselage.clone(),
        mass,
        extra_drag_area: values.extra_drag_area * 1e-6,
        air: values.air()?,
    })
}

/// The model of an aircraft read, which gives every state of it: the
/// study's results, and the test flight's forces (mitcad#6077).
pub fn aircraft_model(
    values: &StudyAerodynamics,
    read: &ReadAircraft,
    mass: Option<Mass>,
    control: &Control,
) -> Result<Model, String> {
    let aircraft = aircraft(values, read, mass, control)?;
    if let Some(speed) = values.speed
        && speed > LARGEST_MACH * aircraft.air.sound
    {
        return Err(format!(
            "{speed} m/s is above {LARGEST_MACH} times the speed of sound: the method does not hold there"
        ));
    }
    Model::new(aircraft, control).map_err(|e| e.to_string())
}

/// What is said of a swept wing without a tailplane: near its middle the
/// camber carries less than any rule of strips gives, which turns the nose
/// further down (`core/aero/README.md`).
pub(super) fn swept_alone(read: &ReadAircraft) -> Option<String> {
    let surfaces = || read.surfaces.iter().map(|found| &found.surface);
    let alone = !surfaces().any(|s| s.role == Role::Tailplane);
    let swept = surfaces().any(|s| s.role == Role::Wing && s.swept() > SWEPT_TOLD);
    (alone && swept).then(|| {
        "The wing is swept and has no tailplane. A real one balances at less lift than told here, so it flies up to about 30 % faster or needs its elevator turned up: test it with elevator travel to spare."
            .to_owned()
    })
}

/// Two neutral points farther apart than this, by the mean chord, are told.
pub const LARGEST_SPREAD: f64 = 0.03;

/// The neutral points when the sources of the section data disagree on it,
/// each its x (m).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NeutralSpread {
    /// With every section read off an outline by the trained model.
    pub by_model: f64,
    /// With every one by the estimate.
    pub by_estimate: f64,
    /// The foremost and the rearmost of these two and of the results' own.
    pub front: f64,
    pub rear: f64,
}

/// Where a surface's section data came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurfaceSections {
    pub surface: String,
    pub source: SectionsBy,
}

/// An aerodynamics study's results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AerodynamicsResults {
    pub key: String,
    /// The aircraft's axes in the design; what follows is in them.
    pub frame: Frame,
    pub aero: AeroResults,
    /// For each surface.
    pub section_data: Vec<SurfaceSections>,
    /// None when both sources agree on the neutral point, and when no
    /// section is read off an outline.
    pub neutral_spread: Option<NeutralSpread>,
    /// What the user should check about what was read and about the
    /// masses, in words.
    pub notes: Vec<String>,
}

impl LightResults for AerodynamicsResults {
    const SUFFIX: &'static str = RESULTS_SUFFIX;

    fn key(&self) -> &str {
        &self.key
    }
}

/// The neutral point of the results' flight by each source of section data;
/// none without a section read off an outline. The surfaces' tables stay.
fn neutral_points(
    values: &StudyAerodynamics,
    read: &ReadAircraft,
    model: &mut Model,
    aero: &AeroResults,
    control: &Control,
) -> Result<Option<NeutralSpread>, String> {
    let used: Vec<Source> = values
        .surfaces
        .iter()
        .filter(|s| s.section.is_empty())
        .map(StudySurface::source)
        .collect();
    let Some(own) = aero.neutral_point.filter(|_| !used.is_empty()) else {
        return Ok(None);
    };
    let alpha = aero.level.map_or(0.0, |level| level.angle.to_radians());
    let mut by = |source: Source| -> Result<f64, String> {
        if used.iter().all(|&s| s == source) {
            return Ok(own);
        }
        let data = sections(values, read, Some(source), control)?;
        model
            .neutral_point_with(data, aero.speed, alpha, control)
            .map_err(|e| e.to_string())
    };
    let (by_model, by_estimate) = (by(Source::Model)?, by(Source::Estimate)?);
    Ok(Some(NeutralSpread {
        by_model,
        by_estimate,
        front: own.min(by_model).min(by_estimate),
        rear: own.max(by_model).max(by_estimate),
    }))
}

/// Puts a spread of the neutral point into the results: the usual centers
/// of gravity are then counted from the foremost one, and the warnings say
/// so.
fn tell_spread(spread: &NeutralSpread, aero: &mut AeroResults) {
    let chord = aero.reference.chord;
    let apart = spread.rear - spread.front;
    aero.warnings.push(format!(
        "The trained section model and the estimate put the neutral point {:.0} mm apart, {:.0} % of the mean chord. The advice on the center of gravity takes the foremost one, which is the safe side.",
        MM * apart,
        100.0 * apart / chord
    ));
    let behind = aero.mass.map_or(0.0, |m| m.center[0] - spread.front);
    if behind > 0.0 && aero.stability_margin.is_some_and(|m| m > 0.0) {
        aero.warnings.push(format!(
            "By the foremost neutral point the aircraft is not stable: its center of gravity lies {:.0} mm behind it.",
            MM * behind
        ));
    }
    let (least, most) = USUAL_MARGIN;
    aero.usual_center = aero
        .usual_center
        .map(|_| [spread.front - most * chord, spread.front - least * chord]);
}

/// The results of an aircraft read, and the model they came from: with its
/// matrix it answers for any other flight ([`Live`]).
pub fn solve_aerodynamics(
    values: &StudyAerodynamics,
    key: String,
    read: &ReadAircraft,
    balance: &Balance,
    control: &Control,
) -> Result<(AerodynamicsResults, Model), String> {
    let mut model = aircraft_model(values, read, balance.mass, control)?;
    let mut aero = model
        .results(values.speed, control)
        .map_err(|e| e.to_string())?;
    let mut notes = read.notes();
    notes.extend(balance.notes.iter().cloned());
    aero.warnings.extend(swept_alone(read));
    let points = neutral_points(values, read, &mut model, &aero, control);
    // Cancelled on the way is no result.
    control.check().map_err(|e| e.to_string())?;
    let neutral_spread = match points {
        Ok(points) => points.filter(|s| s.rear - s.front > LARGEST_SPREAD * aero.reference.chord),
        Err(why) => {
            notes.push(format!(
                "The neutral point could not be compared between the trained section model and the estimate: {why}."
            ));
            None
        }
    };
    if let Some(spread) = &neutral_spread {
        tell_spread(spread, &mut aero);
    }
    let from_outlines = |s: &StudySurface| s.role == Role::Wing && s.section.is_empty();
    if values.rough_surface && aero.stall.is_some() && values.surfaces.iter().any(from_outlines) {
        aero.warnings.push(ROUGH_STALL.to_owned());
    }
    let section_data = values
        .surfaces
        .iter()
        .map(|s| SurfaceSections {
            surface: s.name.clone(),
            source: s.sections_by(),
        })
        .collect();
    let results = AerodynamicsResults {
        key,
        frame: read.frame,
        aero,
        section_data,
        neutral_spread,
        notes,
    };
    Ok((results, model))
}

/// The solved aircraft for any flight, from the model its results came
/// from.
pub fn live_aircraft(model: Model, results: &AerodynamicsResults) -> Result<Live, String> {
    Live::new(model, &results.aero, &Control::none()).map_err(|e| e.to_string())
}

/// An added mass to move, in the design.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MovedMass {
    pub name: String,
    /// kg.
    pub mass: f64,
    /// How far toward the tail (mm); toward the nose negative.
    pub aft: f64,
    /// Its place then (mm).
    pub to: Vec3,
}

/// What gives the wanted stability margin.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BalanceAdvice {
    /// By the mean chord.
    pub target_margin: f64,
    /// Where the center of gravity must be, in the design (mm), and how far
    /// toward the tail that is (mm).
    pub center_of_gravity: Vec3,
    pub aft: f64,
    /// The mass to move; none when none needs to, none is enough or there
    /// is none.
    pub move_mass: Option<MovedMass>,
    /// Whether the center of gravity is there or `move_mass` brings it
    /// there; none when that is not known: no mass to move, or no fuselage
    /// that tells whether it fits.
    pub enough: Option<bool>,
    pub text: String,
    /// What the advice is counted from, in words, when the sources of the
    /// section data disagree on the neutral point.
    pub note: Option<String>,
}

/// Which added mass to move for the study's wanted margin; `values` are the
/// ones the results were solved with. Counted from the foremost neutral
/// point when the sources of the section data disagree on it. None without
/// a mass or a neutral point.
pub fn balance_advice(
    values: &StudyAerodynamics,
    results: &AerodynamicsResults,
) -> Option<BalanceAdvice> {
    let aero = &results.aero;
    let (mass, neutral) = aero.mass.as_ref().zip(aero.neutral_point)?;
    let neutral = results.neutral_spread.map_or(neutral, |s| s.front);
    let frame = &results.frame;
    let masses: Vec<PointMass> = values
        .added_masses
        .iter()
        .map(|a| PointMass {
            name: a.name.clone(),
            mass: a.mass,
            aft: frame.point(a.at)[0],
        })
        .collect();
    let target = values.target_margin;
    let chord = aero.reference.chord;
    let advice = advise(target, neutral, chord, mass, &masses, aero.fuselage_ends);
    let (move_mass, enough) = match advice.step {
        Step::Nothing => (None, Some(true)),
        Step::NotEnough => (None, Some(false)),
        Step::NoMasses => (None, None),
        Step::Move { index, by, inside } => {
            let own = &values.added_masses[index];
            let moved = MovedMass {
                name: own.name.clone(),
                mass: own.mass,
                aft: MM * by,
                to: v3::add_scaled(own.at, frame.aft, MM * by),
            };
            (Some(moved), inside.then_some(true))
        }
    };
    let [_, right, up] = mass.center;
    Some(BalanceAdvice {
        target_margin: target,
        center_of_gravity: frame.design_point([advice.center, right, up]),
        aft: MM * advice.shift,
        move_mass,
        enough,
        text: advice.words(&masses),
        note: results.neutral_spread.map(|s| {
            format!(
                "Counted from the foremost neutral point, the safe one: the trained section model and the estimate put it {:.0} mm apart.",
                MM * (s.rear - s.front)
            )
        }),
    })
}

/// What the view colors the wing and the tail by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlongSpan {
    /// The section's lift coefficient.
    Lift,
    /// The part of its highest lift a section has left: 0 at its stall.
    StallMargin,
    /// N/m.
    LiftPerSpan,
}

impl AlongSpan {
    /// By its name in the API.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "section_lift" => Self::Lift,
            "stall_margin" => Self::StallMargin,
            "lift_per_span" => Self::LiftPerSpan,
            _ => return None,
        })
    }
}

impl AerodynamicsResults {
    /// A point of the plane of symmetry in the design (mm), given by its
    /// distance aft (m), at the height of the center of gravity.
    pub fn design_place(&self, aft: f64) -> Vec3 {
        let height = self.aero.mass.map_or(0.0, |m| m.center[2]);
        self.frame.design_point([aft, 0.0, height])
    }

    /// Where points of the design lie along a surface's span: between the
    /// middles of its two nearest strips, each named by its place in the
    /// results' strips, and the share of the way from the first to the
    /// second. None when the results have no such surface or no strip of it.
    pub fn between_strips(
        &self,
        surface: &str,
        points: &[Vec3],
    ) -> Option<Vec<(usize, usize, f64)>> {
        let index = self.aero.surfaces.iter().position(|s| s.name == surface)?;
        let strips: Vec<([f64; 2], usize)> = self
            .aero
            .strips
            .iter()
            .enumerate()
            .filter(|(_, strip)| strip.surface == index)
            .map(|(k, strip)| {
                let middle = strip.middle();
                ([middle[1], middle[2]], k)
            })
            .collect();
        if strips.is_empty() {
            return None;
        }
        let away = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let place = |point: &Vec3| {
            let p = self.frame.point(*point);
            let p = [p[1], p[2]];
            let mut near: [Option<&([f64; 2], usize)>; 2] = [None, None];
            for strip in &strips {
                let d = away(strip.0, p);
                if near[0].is_none_or(|n| d < away(n.0, p)) {
                    near = [Some(strip), near[0]];
                } else if near[1].is_none_or(|n| d < away(n.0, p)) {
                    near[1] = Some(strip);
                }
            }
            let Some(first) = near[0] else {
                return (0, 0, 0.0);
            };
            let Some(second) = near[1] else {
                return (first.1, first.1, 0.0);
            };
            let to = [second.0[0] - first.0[0], second.0[1] - first.0[1]];
            let from = [p[0] - first.0[0], p[1] - first.0[1]];
            let length = to[0] * to[0] + to[1] * to[1];
            let t = ((from[0] * to[0] + from[1] * to[1]) / length).clamp(0.0, 1.0);
            (first.1, second.1, t)
        };
        Some(points.iter().map(place).collect())
    }

    /// The values along a surface's span at the places `between_strips`
    /// gives: between the middles of the two nearest strips evenly.
    pub fn along_span(
        &self,
        states: &StripStates,
        shown: AlongSpan,
        places: &[(usize, usize, f64)],
    ) -> Vec<f64> {
        let value = |k: usize| {
            states.rows.get(k).map_or(0.0, |row| match shown {
                AlongSpan::Lift => row.lift,
                AlongSpan::StallMargin => 1.0 - row.used,
                AlongSpan::LiftPerSpan => row.lift_per_span,
            })
        };
        places
            .iter()
            .map(|&(first, second, t)| value(first) + t * (value(second) - value(first)))
            .collect()
    }
}
