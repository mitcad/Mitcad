// SPDX-License-Identifier: MIT
//! Propeller studies (mitcad#6074): thrust, torque and shaft power of a
//! modelled open propeller in air, standing still and in flight, by blade
//! element momentum theory (`mitcad_propeller`).
//!
//! Here: the study's operating point and what its user may set right about
//! the blades found ([`StudyPropeller`]), the keys of the blades and of the
//! results, the results as their file keeps them ([`PropellerResults`]),
//! the calculation ([`solve_propeller`]), and the propeller's load on a
//! strength study's bodies ([`AppliedPropeller`]).

use std::f64::consts::PI;
use std::sync::Arc;

use mitcad_airfoil::Air;
use mitcad_fea::{LineStrip, LoadLine};
use mitcad_propeller::{
    Axis, BladeLoad, BladeReading, Control, Operation, Performance, ReadOptions, RotorUse, Sweep,
    blade_loads, read_blades, rotor, sweep,
};
use mitcad_vec3::{self as v3, Vec3};
use serde::{Deserialize, Serialize};

use super::blades::BladeSurface;
use super::cache::SOURCE;
use super::light_results::LightResults;
use super::rotor_study::RotorStudy;
use super::{AxisSpec, SimulationStudy, StudyKind};
use crate::fingerprint::Fingerprint;
use crate::transform::Transform;

/// The ending of the results files.
pub const RESULTS_SUFFIX: &str = "propeller.json";
/// The form of the results file; part of every key.
const FORMAT: u32 = 1;
/// The fastest rotation taken, rpm.
pub const MOST_ROTATION: f64 = 200_000.0;
/// The fastest flight taken, m/s: the blade tips reach the method's limit
/// before it.
pub const MOST_FLIGHT: f64 = 240.0;

/// What the method leaves out and how near it comes, in words: with the
/// results, in the report and in the user guide.
pub const LIMITS: &[&str] = &[
    "This is an estimate for an open propeller in air, the wind straight along its axis. Against twelve measured model propellers of 9 in, thrust and shaft power came mostly within 30 %, at some points about 35 % off, too high or too low: leave a margin when you choose a motor.",
    "Blades swept back in their plane are calculated as straight ones. With tips swept by 45 degrees the real thrust is about 5 % lower than told, by 60 degrees about 10 %.",
    "The blades are taken as rigid: they do not bend or twist under their load.",
    "Nothing stands behind or in front of the propeller: no fuselage, wing or mount.",
    "Left out: ducts, propellers behind each other, wind from the side, descent into the propeller's own wake, noise, and water.",
];

/// A propeller study's own values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyPropeller {
    /// The axis it turns about, in the design's coordinates; none: found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<AxisSpec>,
    /// Turns the other way than the blades' edges tell.
    #[serde(default, skip_serializing_if = "is_no")]
    pub reverse: bool,
    /// Where the blades begin, mm from the axis; none: found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blade_start: Option<f64>,
    /// Revolutions per minute; 0: not set yet.
    #[serde(default)]
    pub rotation_speed: f64,
    /// m/s; 0: standing still.
    #[serde(default)]
    pub flight_speed: f64,
    /// The height above the sea, m.
    #[serde(default)]
    pub height: f64,
    /// The air's temperature there, °C.
    #[serde(default = "mild")]
    pub temperature: f64,
}

pub(super) fn is_no(value: &bool) -> bool {
    !*value
}

pub(super) fn mild() -> f64 {
    15.0
}

impl Default for StudyPropeller {
    fn default() -> Self {
        Self {
            axis: None,
            reverse: false,
            blade_start: None,
            rotation_speed: 0.0,
            flight_speed: 0.0,
            height: 0.0,
            temperature: mild(),
        }
    }
}

/// Why a study cannot keep what its user set about the blades, if it cannot;
/// a wind turbine study's too (mitcad#8139).
pub(super) fn check_blades(
    name: &str,
    axis: Option<&AxisSpec>,
    blade_start: Option<f64>,
) -> Result<(), String> {
    if let Some(axis) = axis {
        axis.check().map_err(|e| format!("{name}: {e}"))?;
    }
    if blade_start.is_some_and(|start| !(start.is_finite() && start > 0.0)) {
        return Err(format!(
            "{name}: the blades must begin at a distance above 0"
        ));
    }
    Ok(())
}

impl StudyPropeller {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Why a study cannot keep the values, if it cannot.
    pub fn check(&self, study: &SimulationStudy) -> Result<(), String> {
        let name = &study.name;
        if study.kind != StudyKind::Propeller {
            return if self.is_default() {
                Ok(())
            } else {
                Err(format!(
                    "{name}: only a propeller study takes a propeller's operating point"
                ))
            };
        }
        check_blades(name, self.axis.as_ref(), self.blade_start)?;
        let within = |value: f64, most: f64| value.is_finite() && (0.0..=most).contains(&value);
        if !within(self.rotation_speed, MOST_ROTATION) {
            return Err(format!(
                "{name}: the rotation speed must be from 0 to {MOST_ROTATION} rpm"
            ));
        }
        if !within(self.flight_speed, MOST_FLIGHT) {
            return Err(format!(
                "{name}: the flight speed must be from 0 to {MOST_FLIGHT} m/s"
            ));
        }
        self.air().map_err(|e| format!("{name}: {e}"))?;
        Ok(())
    }

    /// What keeps the study from being solved besides its bodies.
    pub fn problems(&self) -> Vec<String> {
        if self.rotation_speed > 0.0 {
            Vec::new()
        } else {
            vec!["the rotation speed is not set".to_owned()]
        }
    }

    pub fn air(&self) -> Result<Air, String> {
        Air::at(self.height, self.temperature)
    }

    /// The operating point in the calculation's units.
    pub fn operation(&self) -> Result<Operation, String> {
        Ok(Operation {
            speed: self.flight_speed,
            rotation: self.rotation_speed * PI / 30.0,
            air: self.air()?,
        })
    }

    /// The values the blades are read with.
    fn reading(&self) -> Self {
        Self {
            axis: self.axis,
            reverse: self.reverse,
            blade_start: self.blade_start,
            ..Self::default()
        }
    }
}

/// The key of a study's own values and its bodies' shapes and places; a pump
/// study's too (mitcad#6075).
pub(super) fn key_of(tag: &str, values: &impl Serialize, bodies: &[(u128, Transform)]) -> String {
    let mut fingerprint = Fingerprint::new(tag);
    fingerprint.u32(FORMAT);
    fingerprint.str(SOURCE);
    fingerprint.str(&serde_json::to_string(values).expect("the values always serialize"));
    fingerprint.u64(bodies.len() as u64);
    for (version, placement) in bodies {
        fingerprint.u128(*version);
        for value in placement
            .linear
            .iter()
            .flatten()
            .chain(&placement.translation)
        {
            fingerprint.bytes(&value.to_bits().to_le_bytes());
        }
    }
    format!("{:032x}", fingerprint.finish())
}

/// The key of a study's results: its values, its bodies' shapes and where
/// they are, and the code. Not its name nor its bodies' materials: they
/// change nothing.
pub fn propeller_key(values: &StudyPropeller, bodies: &[(u128, Transform)]) -> String {
    key_of("propeller-study-v2", values, bodies)
}

/// The key of the blades read: the operating point is left out.
pub fn blade_key(values: &StudyPropeller, bodies: &[(u128, Transform)]) -> String {
    key_of("propeller-blades-v1", &values.reading(), bodies)
}

/// The key of a strength study whose loads name propeller studies:
/// `sources` the key of each one's results.
pub fn propeller_loads_key(base: &str, sources: &[String]) -> String {
    if sources.is_empty() {
        return base.to_owned();
    }
    let mut fingerprint = Fingerprint::new("simulation-propeller-loads-v1");
    fingerprint.str(base);
    fingerprint.u64(sources.len() as u64);
    for source in sources {
        fingerprint.str(source);
    }
    format!("{:032x}", fingerprint.finish())
}

/// The propeller as the results keep it: its blades' sections are read
/// again when they are asked for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PropellerShape {
    pub axis: Axis,
    pub blades: usize,
    /// mm.
    pub radius: f64,
    /// mm.
    pub blade_start: f64,
    /// Seen from behind, looking the way it pulls.
    pub clockwise: bool,
    /// Where the thrust points (unit).
    pub thrust_direction: Vec3,
    /// What the user should check about the blades, in words.
    pub notes: Vec<String>,
}

/// A propeller study's results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PropellerResults {
    pub key: String,
    pub shape: PropellerShape,
    /// At the study's operating point.
    pub performance: Performance,
    /// From standing to the speed where the thrust ends.
    pub sweep: Sweep,
    /// What each blade carries, for a strength study (mm, N, N·mm).
    pub loads: Vec<BladeLoad>,
    /// What makes these numbers less sure than the method's limits say, in
    /// words.
    pub warnings: Vec<String>,
}

impl LightResults for PropellerResults {
    const SUFFIX: &'static str = RESULTS_SUFFIX;

    fn key(&self) -> &str {
        &self.key
    }
}

/// The share of the blades from which something about them is told.
const TOLD: f64 = 1.0 / 3.0;

fn warnings(performance: &Performance) -> Vec<String> {
    let mut out = Vec::new();
    let percent = |share: f64| (100.0 * share).round();
    if performance.thrust < 0.0 {
        out.push(
            "The propeller brakes: it flies faster than its pitch carries it at this rotation speed."
                .to_owned(),
        );
    }
    if performance.stalled > TOLD {
        out.push(format!(
            "The air has separated from {} % of the blades' length (stall): the thrust is less sure there.",
            percent(performance.stalled)
        ));
    }
    if performance.slow > TOLD {
        out.push(format!(
            "The Reynolds number is below {} on {} % of the blades' length: the drag is less sure there.",
            rotor::LOW_REYNOLDS,
            percent(performance.slow)
        ));
    }
    if performance.outside > 0.0 {
        out.push(format!(
            "The air is braked beyond what the method holds for on {} % of the blades' length.",
            percent(performance.outside)
        ));
    }
    if !performance.trusted {
        out.push(format!(
            "The Reynolds number at 75 % of the radius, {:.0}, is outside the range the sections' lift and drag were compared with measurements in.",
            performance.reynolds
        ));
    }
    out
}

/// The blades of a study's bodies.
pub fn read_study_blades(
    values: &StudyPropeller,
    surface: &BladeSurface,
    control: &Control,
) -> Result<BladeReading, String> {
    read_blades_as(RotorUse::Propeller, values, surface, control)
}

/// The same for a study that has its words for them.
pub(super) fn read_blades_as(
    used_as: RotorUse,
    values: &StudyPropeller,
    surface: &BladeSurface,
    control: &Control,
) -> Result<BladeReading, String> {
    let options = ReadOptions {
        axis: values.axis.map(|axis| Axis {
            origin: axis.origin,
            direction: axis.direction,
        }),
        candidates: surface.axes.clone(),
        reverse: values.reverse,
        blade_start: values.blade_start,
        used_as,
    };
    read_blades(&surface.points, &surface.triangles, &options, control).map_err(|e| e.to_string())
}

/// The results of a propeller read at a study's operating point.
pub fn solve_propeller(
    values: &StudyPropeller,
    key: String,
    blades: &BladeReading,
    control: &Control,
) -> Result<PropellerResults, String> {
    let operation = values.operation()?;
    let words = |e: mitcad_propeller::PropellerError| e.to_string();
    let rotor = blades.rotor().map_err(words)?;
    let performance = rotor.performance(&operation, control).map_err(words)?;
    let curves = sweep(&rotor, operation.rotation, operation.air, control).map_err(words)?;
    Ok(PropellerResults {
        key,
        shape: PropellerShape {
            axis: blades.axis,
            blades: rotor.blades(),
            radius: blades.radius,
            blade_start: blades.blade_start,
            clockwise: blades.clockwise(),
            thrust_direction: blades.thrust_direction,
            notes: blades.notes.clone(),
        },
        loads: blade_loads(blades, &performance),
        warnings: warnings(&performance),
        performance,
        sweep: curves,
    })
}

/// The ring of the blades about `axis` a place of the design lies in: none
/// in the hub, the last one beyond the tip. `ends` gives a ring's inner and
/// outer radius in meters.
pub(super) fn ring_at<'a, R>(
    axis: &Axis,
    place: Vec3,
    rings: &'a [R],
    ends: impl Fn(&R) -> (f64, f64),
) -> Option<&'a R> {
    let from = v3::sub(place, axis.origin);
    let radius = v3::norm(v3::cross(from, axis.direction)) / 1000.0;
    if radius < ends(rings.first()?).0 {
        return None;
    }
    let beyond = rings.partition_point(|ring| ends(ring).1 <= radius);
    rings.get(beyond.min(rings.len() - 1))
}

impl PropellerResults {
    /// The ring of the blades a place of the design lies in.
    pub fn ring_at(&self, place: Vec3) -> Option<&mitcad_propeller::RingLoad> {
        ring_at(&self.shape.axis, place, &self.performance.rings, |ring| {
            (ring.from, ring.to)
        })
    }
}

impl RotorStudy for StudyPropeller {
    type Reading = BladeReading;
    type Results = PropellerResults;

    fn of(study: &SimulationStudy) -> Option<&Self> {
        (study.kind == StudyKind::Propeller).then_some(&study.propeller)
    }

    fn other_kind(name: &str) -> String {
        format!("{name} is not a propeller study")
    }

    fn problems(&self) -> Vec<String> {
        self.problems()
    }

    fn key(&self, bodies: &[(u128, Transform)]) -> String {
        propeller_key(self, bodies)
    }

    fn blade_key(&self, bodies: &[(u128, Transform)]) -> String {
        blade_key(self, bodies)
    }

    fn read(&self, surface: &BladeSurface, control: &Control) -> Result<BladeReading, String> {
        read_study_blades(self, surface, control)
    }

    fn solve(
        &self,
        key: String,
        blades: &BladeReading,
        control: &Control,
    ) -> Result<PropellerResults, String> {
        solve_propeller(self, key, blades, control)
    }
}

/// A propeller's load on a strength study's bodies: worked out for the
/// solve and never saved.
#[derive(Debug, Clone, PartialEq)]
pub struct AppliedPropeller {
    /// The study's bodies the propeller has (indices in its order).
    pub bodies: Vec<usize>,
    /// The blades' strips.
    pub lines: Vec<LoadLine>,
}

impl AppliedPropeller {
    pub fn of(results: &PropellerResults, bodies: Vec<usize>) -> Arc<Self> {
        let about = Some(results.shape.axis.direction);
        let lines = results
            .loads
            .iter()
            .map(|blade| LoadLine {
                origin: blade.origin,
                direction: blade.direction,
                about,
                strips: blade
                    .strips
                    .iter()
                    .map(|strip| LineStrip {
                        from: strip.from,
                        to: strip.to,
                        point: strip.point,
                        force: strip.force,
                        moment: strip.moment,
                    })
                    .collect(),
            })
            .collect();
        Arc::new(Self { bodies, lines })
    }

    /// The whole force: the thrust (the blades' drags cancel).
    pub fn force(&self) -> Vec3 {
        self.lines
            .iter()
            .flat_map(|line| &line.strips)
            .fold([0.0; 3], |sum, strip| v3::add(sum, strip.force))
    }
}
