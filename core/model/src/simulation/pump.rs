// SPDX-License-Identifier: MIT
//! Pump studies (mitcad#6075): what a modelled centrifugal pump impeller
//! does, by a mean-line calculation (`mitcad_pump`).
//!
//! Here: the study's operating point ([`StudyPump`]), the keys of the
//! impeller read and of the results, the impeller's numbers as the design
//! gives them ([`ImpellerNumbers`]), the results as their file keeps them
//! ([`PumpResults`]) and the calculation ([`solve_pump`]).

use std::f64::consts::PI;

use mitcad_pump::{
    BladeEdge, Body, Casing, Control, ImpellerReading, Liquid, Performance, Pump, PumpError,
    SpinFrame, read_impeller, reader::BladeEnd, solve,
};
use mitcad_vec3::{self as v3, Vec3};
use serde::{Deserialize, Serialize};

use super::blades::BladeSurface;
use super::light_results::LightResults;
use super::propeller::key_of;
use super::{AxisSpec, SimulationStudy, StudyKind};
use crate::transform::Transform;

/// The ending of the results files.
pub const RESULTS_SUFFIX: &str = "pump.json";
/// The fastest rotation taken, rpm.
pub const MOST_ROTATION: f64 = 100_000.0;
/// Without a ring to read, its diameter over the inlet's.
const RING_OVER_INLET: f64 = 1.2;
/// Liquids thicker than this (mm²/s) are told as checked on one pump only.
const NEARLY_WATER: f64 = 10.0;
/// A given throat outside these shares of a suiting one is told: the
/// measured pumps' own lie from 0.32 to 2.2.
const LEAST_THROAT: f64 = 0.5;
const MOST_THROAT: f64 = 3.0;

/// The liquid a pump study pumps.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum StudyLiquid {
    /// Water at a temperature, °C.
    Water {
        #[serde(default = "cool")]
        temperature: f64,
    },
    /// Another one: its density (g/cm³) and kinematic viscosity (mm²/s).
    Other { density: f64, viscosity: f64 },
}

fn cool() -> f64 {
    20.0
}

impl Default for StudyLiquid {
    fn default() -> Self {
        Self::Water {
            temperature: cool(),
        }
    }
}

/// A pump study's own values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyPump {
    /// The axis the impeller turns about, in the design's coordinates;
    /// none: found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<AxisSpec>,
    /// Revolutions per minute; 0: not set yet.
    #[serde(default)]
    pub rotation_speed: f64,
    #[serde(default)]
    pub liquid: StudyLiquid,
    /// The gap of the wear ring at the suction opening, mm.
    #[serde(default = "usual_gap")]
    pub ring_gap: f64,
    /// The equivalent sand roughness of the walls, mm. The usual 0.05 is a
    /// smooth wall's; a painted casting's is about 0.1 (Zhang and Li), raw cast
    /// iron's 0.25 (Schlichting and Gersten).
    #[serde(default = "usual_roughness")]
    pub roughness: f64,
    /// The smallest section of the casing's volute, mm²; none: a casing
    /// that suits the impeller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub throat_area: Option<f64>,
}

fn usual_gap() -> f64 {
    0.25
}

fn usual_roughness() -> f64 {
    0.05
}

impl Default for StudyPump {
    fn default() -> Self {
        Self {
            axis: None,
            rotation_speed: 0.0,
            liquid: StudyLiquid::default(),
            ring_gap: usual_gap(),
            roughness: usual_roughness(),
            throat_area: None,
        }
    }
}

impl StudyPump {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Why a study cannot keep the values, if it cannot.
    pub fn check(&self, study: &SimulationStudy) -> Result<(), String> {
        let name = &study.name;
        if study.kind != StudyKind::Pump {
            return if self.is_default() {
                Ok(())
            } else {
                Err(format!(
                    "{name}: only a pump study takes a pump's operating point"
                ))
            };
        }
        if let Some(axis) = &self.axis {
            axis.check().map_err(|e| format!("{name}: {e}"))?;
        }
        if !(self.rotation_speed.is_finite()
            && (0.0..=MOST_ROTATION).contains(&self.rotation_speed))
        {
            return Err(format!(
                "{name}: the rotation speed must be from 0 to {MOST_ROTATION} rpm"
            ));
        }
        self.liquid().map_err(|e| format!("{name}: {e}"))?;
        if !(self.ring_gap.is_finite() && self.ring_gap > 0.0) {
            return Err(format!("{name}: the ring gap must be positive"));
        }
        if !(self.roughness.is_finite() && self.roughness >= 0.0) {
            return Err(format!("{name}: the roughness must not be negative"));
        }
        if self
            .throat_area
            .is_some_and(|area| !(area.is_finite() && area > 0.0))
        {
            return Err(format!("{name}: the throat area must be positive"));
        }
        Ok(())
    }

    /// What keeps the study from being solved besides its impeller.
    pub fn problems(&self) -> Vec<String> {
        if self.rotation_speed > 0.0 {
            Vec::new()
        } else {
            vec!["the rotation speed is not set".to_owned()]
        }
    }

    /// The liquid in the calculation's units.
    pub fn liquid(&self) -> Result<Liquid, String> {
        let liquid = match self.liquid {
            StudyLiquid::Water { temperature } => {
                Liquid::water(temperature).map_err(|e| e.to_string())?
            }
            StudyLiquid::Other { density, viscosity } => Liquid {
                density: density * 1e3,
                viscosity: viscosity * 1e-6,
            },
        };
        liquid.check().map_err(|e| e.to_string())?;
        Ok(liquid)
    }

    /// The pump with an impeller read (mm), in the calculation's units.
    pub fn pump(&self, reading: &ImpellerReading) -> Result<Pump, String> {
        let impeller = reading.impeller.scaled(1e-3);
        let mut pump = Pump::of_impeller(
            impeller,
            self.rotation_speed * PI / 30.0,
            self.liquid()?,
            ring_diameter(reading).0 * 1e-3,
            self.ring_gap * 1e-3,
            self.roughness * 1e-3,
        );
        pump.casing = self
            .throat_area
            .map(|area| Casing::around(&impeller, area * 1e-6));
        Ok(pump)
    }
}

/// The wear ring's diameter (mm) and whether it was read off the shroud.
fn ring_diameter(reading: &ImpellerReading) -> (f64, bool) {
    let outlet = reading.impeller.outlet.diameter;
    match reading.ring_diameter {
        Some(ring) if ring < 0.95 * outlet => (ring, true),
        _ => (
            (RING_OVER_INLET * reading.impeller.inlet.diameter).min(0.95 * outlet),
            false,
        ),
    }
}

/// The key of a study's results: its values, its bodies' shapes and where
/// they are, and the code. Not its name nor its bodies' materials: they
/// change nothing.
pub fn pump_key(values: &StudyPump, bodies: &[(u128, Transform)]) -> String {
    key_of("pump-study-v4", values, bodies)
}

/// The key of the impeller read: of the values only the axis counts.
pub fn impeller_key(values: &StudyPump, bodies: &[(u128, Transform)]) -> String {
    let axis = StudyPump {
        axis: values.axis,
        ..StudyPump::default()
    };
    key_of("pump-impeller-v3", &axis, bodies)
}

/// An impeller read off a study's bodies, with the axis it turns about.
#[derive(Debug, Clone, PartialEq)]
pub struct StudyImpeller {
    pub axis: AxisSpec,
    /// Lengths in mm.
    pub reading: ImpellerReading,
}

/// Reads the impeller off a study's bodies about its axis, or about the
/// first of the lines they may turn about that has blades. Refused in words
/// with what is wrong about the study's or the likeliest axis.
pub fn read_study_impeller(
    values: &StudyPump,
    surface: &BladeSurface,
    control: &Control,
) -> Result<StudyImpeller, String> {
    let bodies = [Body {
        points: surface.points.clone(),
        triangles: surface.triangles.clone(),
    }];
    let axes: Vec<AxisSpec> = match values.axis {
        Some(axis) => vec![axis],
        None => surface
            .axes
            .iter()
            .map(|axis| AxisSpec {
                origin: axis.origin,
                direction: axis.direction,
            })
            .collect(),
    };
    let mut why = None;
    for axis in axes {
        let Some(frame) = SpinFrame::new(axis.origin, axis.direction) else {
            continue;
        };
        match read_impeller(&bodies, &frame, control) {
            Ok(reading) => {
                let direction = v3::unit(axis.direction).unwrap_or(axis.direction);
                return Ok(StudyImpeller {
                    axis: AxisSpec { direction, ..axis },
                    reading,
                });
            }
            Err(PumpError::Cancelled) => return Err(PumpError::Cancelled.to_string()),
            Err(e) => {
                why.get_or_insert_with(|| e.to_string());
            }
        }
    }
    Err(why.unwrap_or_else(|| "no axis was found: pick the impeller's axis".to_owned()))
}

/// The blades' inlet or outlet edge: mm and degrees from the
/// circumference.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EdgeNumbers {
    pub diameter: f64,
    pub width: f64,
    pub angle: f64,
    pub thickness: f64,
}

impl EdgeNumbers {
    pub(super) fn of(edge: &BladeEdge) -> Self {
        Self {
            diameter: edge.diameter,
            width: edge.width,
            angle: edge.angle.to_degrees(),
            thickness: edge.thickness,
        }
    }
}

/// An impeller's shroud.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shroud {
    /// A shroud covers the blades.
    Closed,
    /// None does.
    Open,
}

/// Which way an impeller turns, seen from its suction side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rotation {
    Clockwise,
    Counterclockwise,
}

/// An impeller's numbers as the `simulation_impeller` query and the results
/// give them (mm, degrees).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImpellerNumbers {
    pub axis: AxisSpec,
    /// Out of the suction opening (unit).
    pub suction: Vec3,
    pub blades: u32,
    /// Seen from the suction side; none when the blades stand so straight
    /// that they tell no direction.
    pub rotation: Option<Rotation>,
    pub shroud: Shroud,
    pub inlet: EdgeNumbers,
    pub outlet: EdgeNumbers,
    /// The least and the largest diameter of the blades' inlet edge.
    pub inlet_edge: [f64; 2],
    pub blade_length: Option<f64>,
    pub eye_diameter: f64,
    pub hub_diameter: f64,
    pub ring_diameter: f64,
    /// What the user should know about the numbers, in words.
    pub notes: Vec<String>,
}

impl ImpellerNumbers {
    pub fn of(impeller: &StudyImpeller) -> Self {
        let reading = &impeller.reading;
        let i = &reading.impeller;
        let (ring_diameter, ring_read) = ring_diameter(reading);
        let mut notes = Vec::new();
        if !ring_read {
            notes.push(format!(
                "No wear ring was found at the suction opening; its diameter is taken as {ring_diameter:.1} mm."
            ));
        }
        if reading.clockwise.is_none() {
            notes.push(
                "The blades stand straight out at the inlet and tell no direction of rotation."
                    .to_owned(),
            );
        }
        let [least, largest] = reading.inlet_edge;
        if largest > 1.1 * least {
            notes.push(format!(
                "The blades' inlet edge runs from {least:.1} to {largest:.1} mm in diameter; its mean is used."
            ));
        }
        Self {
            axis: impeller.axis,
            suction: reading.suction,
            blades: i.blades,
            rotation: reading.clockwise.map(|clockwise| {
                if clockwise {
                    Rotation::Clockwise
                } else {
                    Rotation::Counterclockwise
                }
            }),
            shroud: if reading.closed {
                Shroud::Closed
            } else {
                Shroud::Open
            },
            inlet: EdgeNumbers::of(&i.inlet),
            outlet: EdgeNumbers::of(&i.outlet),
            inlet_edge: reading.inlet_edge,
            blade_length: i.blade_length,
            eye_diameter: i.eye_diameter,
            hub_diameter: i.hub_diameter,
            ring_diameter,
            notes,
        }
    }
}

/// The best point: m³/h, m, bar, W, %, N·m.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BestPoint {
    pub flow: f64,
    /// Its range: where the liquid meets the blades 4° flatter than they
    /// stand, and straight.
    pub flow_low: f64,
    pub flow_high: f64,
    pub head: f64,
    pub pressure_rise: f64,
    pub shaft_power: f64,
    pub efficiency: f64,
    pub torque: f64,
    /// rpm, m³/s, m.
    pub specific_speed: f64,
}

/// The suction head needed for the 3 % head drop, m.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SuctionRange {
    pub low: f64,
    pub high: f64,
}

/// Where the blades' head and the shaft's power go at the best point: heads
/// in m, the flow in m³/h, powers in W.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Losses {
    /// The head the blades give.
    pub blade_head: f64,
    pub impeller_friction: f64,
    pub incidence: f64,
    pub mixing: f64,
    pub volute: f64,
    pub nozzle: f64,
    /// The flow that runs back through the wear ring.
    pub leakage: f64,
    /// The impeller's outer faces, seals and bearings.
    pub disk_friction: f64,
}

/// The liquid at one end of a blade, for its arrow in the view: speeds in
/// m/s, angles in degrees from the circumference, vectors in the design's
/// axes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BladeFlow {
    /// The blade's end at the channel's middle, mm.
    pub at: Vec3,
    pub blade_speed: f64,
    pub blade_angle: f64,
    /// Relative to the blade: the way it meets or leaves it.
    pub relative_speed: f64,
    pub relative_angle: f64,
    pub relative: Vec3,
    /// Seen from the casing.
    pub absolute_speed: f64,
    pub absolute_angle: f64,
    pub absolute: Vec3,
}

impl BladeFlow {
    /// From the speed through the channel, the one around the axis and the
    /// blade's own.
    fn of(end: &BladeEnd, angle: f64, through: f64, around: f64, blade: f64) -> Self {
        let absolute = v3::combine(end.along, through, end.around, around);
        let relative = v3::combine(end.along, through, end.around, around - blade);
        Self {
            at: end.at,
            blade_speed: blade,
            blade_angle: angle.to_degrees(),
            relative_speed: v3::norm(relative),
            relative_angle: through.atan2(blade - around).to_degrees(),
            relative,
            absolute_speed: v3::norm(absolute),
            absolute_angle: through.atan2(around).to_degrees(),
            absolute,
        }
    }
}

/// Whether the casing was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CasingSource {
    /// One that suits the impeller.
    Assumed,
    /// The study's throat area.
    Given,
}

/// The casing used.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CasingUsed {
    pub from: CasingSource,
    /// mm².
    pub throat_area: f64,
}

/// One flow of the curves: m³/h, m, W, %, m.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CurveRow {
    pub flow: f64,
    pub head: f64,
    pub shaft_power: f64,
    pub efficiency: f64,
    pub npsh_low: f64,
    pub npsh_high: f64,
}

/// A pump study's results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PumpResults {
    pub key: String,
    pub impeller: ImpellerNumbers,
    /// rpm.
    pub rotation_speed: f64,
    /// g/cm³ and mm²/s.
    pub density: f64,
    pub viscosity: f64,
    pub best: BestPoint,
    pub npsh: SuctionRange,
    pub losses: Losses,
    pub inlet: BladeFlow,
    pub outlet: BladeFlow,
    pub slip_factor: f64,
    pub casing: CasingUsed,
    pub curve: Vec<CurveRow>,
    /// What makes these numbers less sure than the limits say, in words.
    pub warnings: Vec<String>,
}

impl LightResults for PumpResults {
    const SUFFIX: &'static str = RESULTS_SUFFIX;

    fn key(&self) -> &str {
        &self.key
    }
}

/// What the method leaves out and how near it comes, in words: with the
/// results, in the report and in the user guide.
pub const LIMITS: &[&str] = &[
    "This is an estimate for one radial impeller at steady speed. On ten measured impellers with a shroud the head at the best flow came out between 3 % too low and 21 % too high, and the efficiency between 13 points too low and 9 points too high. The method was adjusted once with these measurements known, so another pump can lie farther off. In a casing with a very small throat whose area is not given, the efficiency came out 26 points too high.",
    "The shaft power at the best flow came out between a third too low and a quarter too high, and it still grows at larger flows. Choose a motor with room for both.",
    "The best flow is the least sure number: in ordinary casings it came out between half and 1.3 times the measured one.",
    "The curves end at half and at 1.25 times the best flow; beyond that the method does not hold. Toward half the best flow the measured head was up to 20 % lower than the curve on three of the pumps.",
    "NPSH is the suction head at which the head has dropped by 3 %. Bubbles form at a higher one.",
    "One wear ring is counted, at the suction opening. An impeller with balance holes has another behind it and leaks more: its efficiency is 2 to 12 % lower and its flow up to 17 % smaller.",
    "Left out: liquid that turns before the impeller, backflow at low flow, gas or solids in the liquid, several stages, splitter blades, vaned diffusers, the forces on the shaft, and the motor.",
];

fn warnings(values: &StudyPump, impeller: &ImpellerNumbers, solved: &Performance) -> Vec<String> {
    let mut out = Vec::new();
    if solved.casing_assumed {
        out.push(
            "The casing is assumed to suit the impeller. A real one moves the best flow: give its throat area when it is known."
                .to_owned(),
        );
    }
    let throat = solved.casing.throat_area / solved.flow.suiting_throat;
    if !(LEAST_THROAT..=MOST_THROAT).contains(&throat) {
        out.push(format!(
            "The throat area is far from the {:.0} mm² that suits this impeller. Check that it is the volute's smallest section.",
            solved.flow.suiting_throat * 1e6
        ));
    }
    if impeller.shroud == Shroud::Open {
        out.push(
            "The impeller has no shroud. The liquid that slips over the blades is not counted, so the efficiency comes out far too high: 30 points on the one measured."
                .to_owned(),
        );
    }
    if values
        .liquid()
        .is_ok_and(|liquid| liquid.viscosity * 1e6 > NEARLY_WATER)
    {
        out.push(
            "Liquids thicker than water were compared with measurements on one pump only."
                .to_owned(),
        );
    }
    if solved.grows_past_the_curve() {
        out.push(
            "The efficiency still grows where the curve ends: the best flow may be larger."
                .to_owned(),
        );
    }
    out
}

/// The results of an impeller at a study's operating point.
pub fn solve_pump(
    values: &StudyPump,
    key: String,
    impeller: &StudyImpeller,
    control: &Control,
) -> Result<PumpResults, String> {
    const HOUR: f64 = 3600.0;
    let pump = values.pump(&impeller.reading)?;
    let solved = solve(&pump, control).map_err(|e| e.to_string())?;
    let best = &solved.best;
    let v = &best.velocities;
    let numbers = ImpellerNumbers::of(impeller);
    let ends = &impeller.reading;
    Ok(PumpResults {
        key,
        rotation_speed: values.rotation_speed,
        density: pump.liquid.density * 1e-3,
        viscosity: pump.liquid.viscosity * 1e6,
        best: BestPoint {
            flow: best.flow * HOUR,
            flow_low: solved.flow.low * HOUR,
            flow_high: solved.flow.high * HOUR,
            head: best.head,
            pressure_rise: pump.liquid.density * mitcad_pump::GRAVITY * best.head * 1e-5,
            shaft_power: best.shaft_power,
            efficiency: best.efficiency * 100.0,
            torque: best.shaft_power / pump.omega,
            specific_speed: solved.specific_speed,
        },
        npsh: SuctionRange {
            low: solved.suction.low,
            high: solved.suction.high,
        },
        losses: Losses {
            blade_head: best.blade_head,
            impeller_friction: best.friction,
            incidence: best.incidence,
            mixing: best.mixing,
            volute: best.volute,
            nozzle: best.nozzle,
            leakage: best.leakage * HOUR,
            disk_friction: best.disk_power,
        },
        inlet: BladeFlow::of(
            &ends.inlet_end,
            pump.impeller.inlet.angle,
            v.meridional_inlet,
            0.0,
            v.blade_inlet,
        ),
        outlet: BladeFlow::of(
            &ends.outlet_end,
            pump.impeller.outlet.angle,
            v.meridional_outlet,
            v.circumferential_outlet,
            v.blade_outlet,
        ),
        slip_factor: best.slip_factor,
        casing: CasingUsed {
            from: if solved.casing_assumed {
                CasingSource::Assumed
            } else {
                CasingSource::Given
            },
            throat_area: solved.casing.throat_area * 1e6,
        },
        curve: solved
            .curve
            .iter()
            .map(|point| CurveRow {
                flow: point.flow * HOUR,
                head: point.head,
                shaft_power: point.shaft_power,
                efficiency: point.efficiency * 100.0,
                npsh_low: point.suction.low,
                npsh_high: point.suction.high,
            })
            .collect(),
        warnings: warnings(values, &numbers, &solved),
        impeller: numbers,
    })
}
