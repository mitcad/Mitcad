// SPDX-License-Identifier: MIT
//! Fan studies (mitcad#8138): the pressure a modelled fan gives over its flow
//! at a rotation speed, its shaft power and efficiency, and the thrust with
//! which a rotor in a duct stands. An axial rotor in its duct goes by
//! `mitcad_propeller::ducted`, a blower's wheel in its spiral by
//! `mitcad_pump::blower`.
//!
//! Here: the study's operating point ([`StudyFan`]), the fan read off the
//! study's bodies ([`read_fan`]: which of them turns, whether it is an axial
//! rotor or a wheel, and what the others make round it), the results as their
//! file keeps them ([`FanResults`]), the calculation ([`solve_fan`]) and the
//! curve a cooling study takes ([`FanResults::cooling_curve`]).

use std::f64::consts::PI;

use mitcad_airfoil::Air;
use mitcad_propeller::{
    Axis, BladeReading, Control, Duct, DuctReading, DuctedRotor, PropellerError, RotorUse, TipRing,
    Vanes, read_duct, rotor::MOST_TIP_MACH,
};
use mitcad_pump::{
    Blower, Body, ImpellerReading, Liquid, SpinFrame, SpiralReading, read_spiral, read_wheel,
};
use mitcad_vec3::{self as v3, Vec3};
use serde::{Deserialize, Serialize};

use super::blades::BladeSurface;
use super::cooling::M3_H;
use super::light_results::LightResults;
use super::propeller::{
    MOST_ROTATION, StudyPropeller, check_blades, is_no, key_of, mild, read_blades_as,
};
use super::pump::{EdgeNumbers, Shroud};
use super::rotor_study::RotorStudy;
use super::{AxisSpec, SimulationStudy, StudyKind};
use crate::transform::Transform;

/// The ending of the results files.
pub const RESULTS_SUFFIX: &str = "fan.json";
/// The inlet's loss of a duct that is not modelled: a well rounded one's.
const ROUND_INLET: f64 = 0.03;
/// The gap of a wheel without a housing, by its inlet's diameter.
const FREE_GAP: f64 = 0.01;
/// The gap of a wheel without a shroud, m: nothing runs back through it that
/// the calculation knows.
const NO_LEAK: f64 = 1e-6;
/// The share of the blades from which something about them is told.
const TOLD: f64 = 1.0 / 3.0;

/// What the method leaves out and how near it comes, in words: with the
/// results, in the report and in the user guide. The numbers are those of
/// core/propeller/README.md, "In a duct", and core/pump/README.md, "A fan's
/// wheel in air".
pub const LIMITS: &[&str] = &[
    "This is an estimate for one fan with nothing in front of it: the air comes in evenly and without turning, and leaves into free air.",
    "Axial fans were compared with three measured rotors. On one, in its working range, the pressure came out between 3 % too low and 16 % too high and the torque between 2 % too low and 11 % too high; part of the method was chosen on it. The second came out with 16 % too much pressure and 2 % too little power, the third with 37 % too little pressure and 30 % too little power. Near free delivery the pressure can be nearly twice the measured one; that was calculated with the same equations, but not by this program.",
    "Ducted fans were compared with two measured ones, standing. On the large one the thrust came out 1 to 7 % too low with blades at 23 degrees and steeper, 19 % at 15 degrees and 30 % at 11 degrees, and the power 10 to 32 % too low. On the small one the duct raised the thrust by 0 to 12 %, where 20 to 37 % were measured.",
    "Blowers were compared with two measured wheels whose blades are curved backward. On one the pressure came out between 12 % too low and 10 % too high up to a little past the best flow and up to 38 % too high toward free delivery, and the efficiency up to 15 points too high. On the other the pressure came out 16 to 36 % too low at half to four fifths of the flow without pressure, and 38 % too low near a closed outlet.",
    "Blades curved forward, wheels without a spiral housing, rings at the blade tips and stators behind the rotor were compared with no measurement: none was found with all its dimensions.",
    "The power is the one at the shaft. The motor and its bearings take more.",
    "Left out: noise, grilles and filters, what stands close to the inlet, a second inlet of a blower, several rotors behind each other, and blades that bend.",
];

/// A fan study's own values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyFan {
    /// The axis the rotor turns about, in the design's coordinates; none:
    /// found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<AxisSpec>,
    /// Turns the other way than the blades and the housing tell.
    #[serde(default, skip_serializing_if = "is_no")]
    pub reverse: bool,
    /// Between the rotor and what it runs in, mm: round an axial rotor's
    /// tips, or at the inlet of a blower's wheel. None: read off the housing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
    /// Revolutions per minute; 0: not set yet.
    #[serde(default)]
    pub rotation_speed: f64,
    /// The height above the sea, m.
    #[serde(default)]
    pub height: f64,
    /// The air's temperature there, °C.
    #[serde(default = "mild")]
    pub temperature: f64,
}

impl Default for StudyFan {
    fn default() -> Self {
        Self {
            axis: None,
            reverse: false,
            gap: None,
            rotation_speed: 0.0,
            height: 0.0,
            temperature: mild(),
        }
    }
}

impl StudyFan {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Why a study cannot keep the values, if it cannot.
    pub fn check(&self, study: &SimulationStudy) -> Result<(), String> {
        let name = &study.name;
        if study.kind != StudyKind::Fan {
            return if self.is_default() {
                Ok(())
            } else {
                Err(format!(
                    "{name}: only a fan study takes a fan's operating point"
                ))
            };
        }
        check_blades(name, self.axis.as_ref(), None)?;
        if self.gap.is_some_and(|gap| !(gap.is_finite() && gap > 0.0)) {
            return Err(format!("{name}: the gap must be greater than 0"));
        }
        if !(self.rotation_speed.is_finite()
            && (0.0..=MOST_ROTATION).contains(&self.rotation_speed))
        {
            return Err(format!(
                "{name}: the rotation speed must be from 0 to {MOST_ROTATION} rpm"
            ));
        }
        self.air().map_err(|e| format!("{name}: {e}"))?;
        Ok(())
    }

    pub fn air(&self) -> Result<Air, String> {
        Air::at(self.height, self.temperature)
    }

    /// rad/s.
    fn omega(&self) -> f64 {
        self.rotation_speed * PI / 30.0
    }

    /// The values the fan is read with.
    fn reading(&self) -> Self {
        Self {
            axis: self.axis,
            reverse: self.reverse,
            gap: self.gap,
            ..Self::default()
        }
    }
}

/// An axial rotor in its duct (mm).
#[derive(Debug, Clone, PartialEq)]
pub struct AxialFan {
    pub blades: BladeReading,
    pub duct: DuctReading,
    /// The duct is one of the study's bodies.
    pub modelled: bool,
    /// Where the air enters ([`entry`]).
    pub entry: Vec3,
}

/// A blower's wheel (mm).
#[derive(Debug, Clone, PartialEq)]
pub struct RadialFan {
    pub axis: Axis,
    pub wheel: ImpellerReading,
    /// None: it blows into free air.
    pub spiral: Option<SpiralReading>,
    /// What it turns about by the right-hand rule (unit), and whether the
    /// housing or the blades tell it.
    pub turns: Vec3,
    pub told: bool,
    /// Between the wheel and the housing's inlet.
    pub gap: f64,
    /// Where the air enters ([`entry`]).
    pub entry: Vec3,
}

/// A fan read off a study's bodies.
#[derive(Debug, Clone, PartialEq)]
pub enum FanReading {
    Axial(Box<AxialFan>),
    Radial(Box<RadialFan>),
}

/// The point of the axis before all the bodies, as the air enters along `way`
/// (unit).
fn entry(surface: &BladeSurface, axis: &Axis, way: Vec3) -> Vec3 {
    let first = surface
        .points
        .iter()
        .map(|p| v3::dot(v3::sub(*p, axis.origin), way))
        .fold(f64::INFINITY, f64::min);
    let first = if first.is_finite() { first } else { 0.0 };
    v3::add(axis.origin, v3::scale(way, first))
}

/// Reads the fan off a study's bodies: the smallest body with blades turns,
/// the others stand round it.
pub fn read_fan(
    values: &StudyFan,
    surface: &BladeSurface,
    control: &Control,
) -> Result<FanReading, String> {
    let mut order: Vec<usize> = (0..surface.parts.len()).collect();
    order.sort_by(|&a, &b| surface.parts[a].size.total_cmp(&surface.parts[b].size));
    let mut why = None;
    for index in order {
        let (turning, standing) = surface.split(index);
        let axes: Vec<Axis> = match &values.axis {
            Some(axis) => vec![Axis {
                origin: axis.origin,
                direction: v3::unit(axis.direction).unwrap_or(axis.direction),
            }],
            None => turning.axes.clone(),
        };
        let mut not_a_wheel = None;
        for axis in axes {
            control.check().map_err(|e| e.to_string())?;
            let Some(frame) = SpinFrame::new(axis.origin, axis.direction) else {
                continue;
            };
            let body = [Body {
                points: turning.points.clone(),
                triangles: turning.triangles.clone(),
            }];
            match read_wheel(&body, &frame, &mitcad_pump::Control::none()) {
                Ok(wheel) => {
                    let way = v3::scale(wheel.suction, -1.0);
                    let entry = entry(surface, &axis, way);
                    return radial(values, axis, &frame, wheel, &turning, standing, entry);
                }
                Err(e) => {
                    not_a_wheel.get_or_insert_with(|| e.to_string());
                }
            }
        }
        let blades = StudyPropeller {
            axis: values.axis,
            reverse: values.reverse,
            ..StudyPropeller::default()
        };
        match read_blades_as(RotorUse::Fan, &blades, &turning, control) {
            Ok(blades) => {
                let way = v3::scale(blades.thrust_direction, -1.0);
                let entry = entry(surface, &blades.axis, way);
                return axial(values, blades, &standing, entry, control);
            }
            Err(e) => {
                control.check().map_err(|e| e.to_string())?;
                why.get_or_insert_with(|| match not_a_wheel {
                    Some(wheel) => format!(
                        "no fan was found on the bodies. As an axial rotor: {e}. As a blower's wheel: {wheel}"
                    ),
                    None => e,
                });
            }
        }
    }
    Err(why.unwrap_or_else(|| "the study has no body with a surface".to_owned()))
}

fn axial(
    values: &StudyFan,
    blades: BladeReading,
    standing: &BladeSurface,
    entry: Vec3,
    control: &Control,
) -> Result<FanReading, String> {
    let found = read_duct(&standing.points, &standing.triangles, &blades, control)
        .map_err(|e| e.to_string())?;
    let outside = blades.ring.map_or(blades.radius, |ring| ring.outer);
    let modelled = found.is_some();
    let duct = match (found, values.gap) {
        (Some(duct), None) => duct,
        // The gap set stands for the one drawn.
        (Some(duct), Some(gap)) => DuctReading {
            radius: outside + gap,
            ..duct
        },
        (None, Some(gap)) => {
            let radius = outside + gap;
            DuctReading {
                radius,
                outlet: PI * (radius * radius - blades.blade_start * blades.blade_start),
                inlet: ROUND_INLET,
                vanes: None,
            }
        }
        (None, None) => {
            return Err(
                "no duct was found round the blades' tips: add the housing's body to the study, or set the gap to one that is not modeled"
                    .to_owned(),
            );
        }
    };
    Ok(FanReading::Axial(Box::new(AxialFan {
        blades,
        duct,
        modelled,
        entry,
    })))
}

fn radial(
    values: &StudyFan,
    axis: Axis,
    frame: &SpinFrame,
    wheel: ImpellerReading,
    turning: &BladeSurface,
    standing: BladeSurface,
    entry: Vec3,
) -> Result<FanReading, String> {
    let outlet = wheel.impeller.outlet.diameter;
    let height = frame.local(wheel.outlet_end.at)[2];
    let housing = [Body {
        points: standing.points,
        triangles: standing.triangles,
    }];
    let spiral = read_spiral(
        &housing,
        frame,
        0.5 * outlet,
        height,
        &mitcad_pump::Control::none(),
    )
    .map_err(|e| e.to_string())?;
    let told = spiral
        .map(|spiral| spiral.rotation_axis)
        .or_else(|| wheel.leaning_back());
    let turns = v3::scale(
        told.unwrap_or(wheel.spin),
        if values.reverse { -1.0 } else { 1.0 },
    );
    let eye = wheel.impeller.eye_diameter;
    let gap = match (values.gap, &spiral) {
        (Some(gap), _) => gap,
        (None, None) => FREE_GAP * eye,
        (None, Some(spiral)) => {
            // Along the shaft, from the wheel's front outside the inlet to the
            // housing's wall there.
            let front = v3::dot(wheel.suction, frame.z);
            let reach = turning
                .points
                .iter()
                .map(|p| frame.local(*p))
                .filter(|p| 2.0 * p[0].hypot(p[1]) > 0.99 * eye)
                .map(|p| front * p[2])
                .fold(f64::NEG_INFINITY, f64::max);
            let wall = if front > 0.0 {
                spiral.walls[1]
            } else {
                -spiral.walls[0]
            };
            let gap = wall - reach;
            if gap.is_nan() || gap <= 0.0 {
                return Err("the wheel touches its housing".to_owned());
            }
            gap
        }
    };
    Ok(FanReading::Radial(Box::new(RadialFan {
        axis,
        wheel,
        spiral,
        turns,
        told: told.is_some(),
        gap,
        entry,
    })))
}

/// How a fan moves the air.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FanType {
    /// Along the shaft, in a duct.
    Axial,
    /// Outward, a blower.
    Radial,
}

/// An axial rotor's blade at one radius: mm and degrees.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FanStation {
    pub radius: f64,
    pub chord: f64,
    /// From the plane of rotation.
    pub angle: f64,
}

/// Vanes or struts in the duct.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FanVanes {
    pub count: usize,
    /// Behind the rotor, as the air goes, where they take its swirl out.
    pub behind: bool,
}

/// What an axial rotor runs in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AxialShape {
    pub stations: Vec<FanStation>,
    /// The width of a ring that joins the tips; none: free tips.
    pub ring_width: Option<f64>,
    pub duct_diameter: f64,
    /// The free area of the outlet, mm².
    pub outlet_area: f64,
    pub vanes: Option<FanVanes>,
    /// The duct is one of the study's bodies.
    pub duct_modelled: bool,
}

/// A blower's spiral housing.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpiralShape {
    /// Between the wheel and the tongue.
    pub tongue_gap: f64,
    /// Its smallest section, mm².
    pub throat_area: f64,
    pub outlet_area: f64,
    /// Inside, along the shaft.
    pub width: f64,
    /// The way the outlet blows (unit).
    pub outlet_direction: Vec3,
}

/// A blower's wheel. Its angles are from the circle about the shaft: under 90
/// degrees curved backward, over it forward.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RadialShape {
    pub inlet: EdgeNumbers,
    pub outlet: EdgeNumbers,
    pub shroud: Shroud,
    /// The diameter at which every second blade begins; none: all begin at
    /// the inlet.
    pub splitters_from: Option<f64>,
    pub spiral: Option<SpiralShape>,
}

/// A fan's numbers as the `simulation_fan` query and the results give them
/// (mm, degrees).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FanShape {
    pub fan_type: FanType,
    pub axis: Axis,
    /// Splitters included.
    pub blades: usize,
    /// The rotor's outermost circle, a ring at the tips included.
    pub diameter: f64,
    /// Where the blades begin.
    pub inner_diameter: f64,
    /// Round an axial rotor's tips, or at a wheel's inlet.
    pub gap: f64,
    /// Seen from behind, looking to where the air comes from.
    pub clockwise: bool,
    /// The way the air enters (unit).
    pub air_direction: Vec3,
    /// Where it enters: the point of the axis before the rotor and its
    /// housing.
    pub entry: Vec3,
    pub axial: Option<AxialShape>,
    pub radial: Option<RadialShape>,
    /// What the user should check about the numbers, in words.
    pub notes: Vec<String>,
}

impl FanShape {
    pub fn of(reading: &FanReading) -> Self {
        match reading {
            FanReading::Axial(fan) => Self::of_axial(fan),
            FanReading::Radial(fan) => Self::of_radial(fan),
        }
    }

    fn of_axial(fan: &AxialFan) -> Self {
        let AxialFan {
            blades,
            duct,
            modelled,
            entry,
        } = fan;
        let outside = blades.ring.map_or(blades.radius, |ring| ring.outer);
        let mut notes = blades.notes.clone();
        if !modelled {
            notes.push(
                "The duct is not one of the study's bodies: a plain one with a rounded inlet is taken."
                    .to_owned(),
            );
        }
        Self {
            fan_type: FanType::Axial,
            axis: blades.axis,
            blades: blades.azimuths.len(),
            diameter: 2.0 * outside,
            inner_diameter: 2.0 * blades.blade_start,
            gap: duct.radius - outside,
            clockwise: blades.clockwise(),
            air_direction: v3::scale(blades.thrust_direction, -1.0),
            entry: *entry,
            axial: Some(AxialShape {
                stations: blades
                    .stations
                    .iter()
                    .map(|station| FanStation {
                        radius: station.radius,
                        chord: station.chord,
                        angle: station.twist.to_degrees(),
                    })
                    .collect(),
                ring_width: blades.ring.map(|ring| ring.width),
                duct_diameter: 2.0 * duct.radius,
                outlet_area: duct.outlet,
                vanes: duct.vanes.map(|vanes| FanVanes {
                    count: vanes.count,
                    behind: vanes.behind,
                }),
                duct_modelled: *modelled,
            }),
            radial: None,
            notes,
        }
    }

    fn of_radial(fan: &RadialFan) -> Self {
        let turning = fan.wheel.turning(fan.turns);
        let outlet = fan.wheel.impeller.outlet.diameter;
        let mut notes = Vec::new();
        if !fan.told {
            notes.push(
                "The blades stand straight out and there is no spiral housing: nothing tells which way the wheel turns."
                    .to_owned(),
            );
        }
        if fan.spiral.is_none() {
            notes.push(
                "No housing stands round the wheel: it blows into free air, and the speed behind it is lost."
                    .to_owned(),
            );
        }
        if fan
            .spiral
            .is_some_and(|spiral| v3::dot(spiral.rotation_axis, fan.turns) < 0.0)
        {
            notes.push("The wheel turns against its spiral housing.".to_owned());
        }
        Self {
            fan_type: FanType::Radial,
            axis: fan.axis,
            blades: fan.wheel.impeller.blades as usize,
            diameter: outlet,
            inner_diameter: fan.wheel.impeller.inlet.diameter,
            gap: fan.gap,
            clockwise: v3::dot(fan.turns, fan.wheel.suction) > 0.0,
            air_direction: v3::scale(fan.wheel.suction, -1.0),
            entry: fan.entry,
            axial: None,
            radial: Some(RadialShape {
                inlet: EdgeNumbers::of(&turning.inlet),
                outlet: EdgeNumbers::of(&turning.outlet),
                shroud: if fan.wheel.closed {
                    Shroud::Closed
                } else {
                    Shroud::Open
                },
                splitters_from: fan.wheel.splitters,
                spiral: fan.spiral.map(|read| SpiralShape {
                    tongue_gap: 0.5 * (read.spiral.base_diameter - outlet),
                    throat_area: read.spiral.throat,
                    outlet_area: read.spiral.outlet,
                    width: read.spiral.width,
                    outlet_direction: read.outlet_direction,
                }),
            }),
            notes,
        }
    }
}

/// One flow of the curve: m³/h, Pa, W, N·m, %.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FanRow {
    pub flow: f64,
    /// The static pressure at the outlet over the air's own.
    pub pressure: f64,
    /// With the energy of the speed through the outlet.
    pub total_pressure: f64,
    pub shaft_power: f64,
    pub torque: f64,
    /// By the static pressure.
    pub efficiency: f64,
}

/// A rotor in its duct that blows into free air: N, m³/h, m/s, W, N·m.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StandingThrust {
    pub thrust: f64,
    pub flow: f64,
    /// Of the jet.
    pub speed: f64,
    pub shaft_power: f64,
    pub torque: f64,
    /// The least power for this thrust through this outlet by the shaft's.
    pub figure_of_merit: f64,
}

/// A fan study's results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FanResults {
    pub key: String,
    pub shape: FanShape,
    /// rpm.
    pub rotation_speed: f64,
    pub air: Air,
    /// Of the blades' tips by the speed of sound.
    pub tip_mach: f64,
    /// By rising flow, the last one without pressure.
    pub curve: Vec<FanRow>,
    /// The point with the highest efficiency.
    pub best: FanRow,
    /// Of an axial rotor.
    pub standing: Option<StandingThrust>,
    /// What makes these numbers less sure than the method's limits say, in
    /// words.
    pub warnings: Vec<String>,
}

impl LightResults for FanResults {
    const SUFFIX: &'static str = RESULTS_SUFFIX;

    fn key(&self) -> &str {
        &self.key
    }
}

impl FanResults {
    /// The curve as a cooling study takes one: rows of a flow (m³/h) and the
    /// pressure (Pa), which must not rise with the flow. Below the flow with
    /// the highest pressure, where the blades stall, that pressure stands.
    pub fn cooling_curve(&self) -> Vec<[f64; 2]> {
        let mut highest = 0.0;
        let mut rows: Vec<[f64; 2]> = self
            .curve
            .iter()
            .rev()
            .map(|row| {
                highest = f64::max(highest, row.pressure);
                [row.flow, highest]
            })
            .collect();
        // Free delivery.
        if let Some(last) = rows.first_mut() {
            last[1] = 0.0;
        }
        rows.reverse();
        rows
    }
}

/// The results of a fan read at a study's operating point.
pub fn solve_fan(
    values: &StudyFan,
    key: String,
    reading: &FanReading,
    control: &Control,
) -> Result<FanResults, String> {
    let air = values.air()?;
    let shape = FanShape::of(reading);
    let tip_mach = values.omega() * 0.5e-3 * shape.diameter / air.sound;
    let solved = match reading {
        FanReading::Axial(fan) => solve_axial(fan, values.omega(), &air, control)?,
        FanReading::Radial(fan) => {
            if tip_mach > MOST_TIP_MACH {
                return Err(format!(
                    "the wheel's outer edge moves at {tip_mach:.2} times the speed of sound; the method holds up to {MOST_TIP_MACH}: lower the rotation speed"
                ));
            }
            solve_radial(fan, values.omega(), &air, control)?
        }
    };
    let Solved {
        curve,
        best,
        standing,
        warnings,
    } = solved;
    Ok(FanResults {
        key,
        shape,
        rotation_speed: values.rotation_speed,
        air,
        tip_mach,
        curve,
        best,
        standing,
        warnings,
    })
}

struct Solved {
    curve: Vec<FanRow>,
    best: FanRow,
    standing: Option<StandingThrust>,
    warnings: Vec<String>,
}

fn solve_axial(fan: &AxialFan, omega: f64, air: &Air, control: &Control) -> Result<Solved, String> {
    const MM: f64 = 1e-3;
    let words = |e: PropellerError| e.to_string();
    let rotor = fan.blades.rotor().map_err(words)?;
    let read = &fan.duct;
    let duct = Duct {
        radius: MM * read.radius,
        ring: fan.blades.ring.map(|ring| TipRing {
            outer: MM * ring.outer,
            width: MM * ring.width,
        }),
        vanes: read.vanes.map(|vanes| Vanes {
            count: vanes.count,
            chord: MM * vanes.chord,
            thickness: vanes.thickness,
            behind: vanes.behind,
        }),
        inlet: read.inlet,
        outlet: MM * MM * read.outlet,
    };
    let ducted = DuctedRotor::new(&rotor, duct).map_err(words)?;
    let found = ducted.curve(omega, air, control).map_err(words)?;
    let standing = ducted.standing(omega, air, control).map_err(words)?;
    let at_best = ducted
        .rotor_at(found.best.flow, omega, air, control)
        .map_err(words)?;
    let row = |point: &mitcad_propeller::FanPoint| FanRow {
        flow: M3_H * point.flow,
        pressure: point.pressure,
        total_pressure: point.total_pressure,
        shaft_power: point.power,
        torque: point.torque,
        efficiency: 100.0 * point.efficiency,
    };
    let percent = |share: f64| (100.0 * share).round();
    let mut warnings = Vec::new();
    if at_best.stalled > TOLD {
        warnings.push(format!(
            "The air has separated from {} % of the blades' length (stall) even at the best flow: the pressure is less sure.",
            percent(at_best.stalled)
        ));
    } else if let Some(point) = found.points.iter().rfind(|point| point.stalled > TOLD) {
        warnings.push(format!(
            "Below {:.3} m³/h the air separates from the blades (stall): the pressure is less sure there, and a real fan can run unsteadily.",
            M3_H * point.flow
        ));
    }
    if at_best.slow > TOLD {
        warnings.push(format!(
            "The Reynolds number is below {} on {} % of the blades' length: the drag is less sure there.",
            mitcad_propeller::rotor::LOW_REYNOLDS,
            percent(at_best.slow)
        ));
    }
    if fan.blades.ring.is_some() {
        warnings.push(
            "The ring at the blade tips is calculated by laws for smooth gaps and was compared with no measured fan."
                .to_owned(),
        );
    }
    if read.vanes.is_some_and(|vanes| vanes.behind) {
        warnings.push(
            "What the vanes or struts behind the rotor win back was compared with no measured fan."
                .to_owned(),
        );
    }
    Ok(Solved {
        curve: found.points.iter().map(row).collect(),
        best: row(&found.best),
        standing: Some(StandingThrust {
            thrust: standing.thrust,
            flow: M3_H * standing.flow,
            speed: standing.speed,
            shaft_power: standing.power,
            torque: standing.torque,
            figure_of_merit: standing.figure_of_merit,
        }),
        warnings,
    })
}

fn solve_radial(
    fan: &RadialFan,
    omega: f64,
    air: &Air,
    control: &Control,
) -> Result<Solved, String> {
    control.check().map_err(|e| e.to_string())?;
    let impeller = fan.wheel.turning(fan.turns).scaled(1e-3);
    let gas = Liquid {
        density: air.density,
        viscosity: air.viscosity / air.density,
    };
    let gap = if fan.wheel.closed {
        1e-3 * fan.gap
    } else {
        NO_LEAK
    };
    let spiral = fan.spiral.map(|read| read.spiral.scaled(1e-3));
    let blower = Blower::new(impeller, omega, gas, gap, spiral).map_err(|e| e.to_string())?;
    let found = blower
        .curve(&mitcad_pump::Control::none())
        .map_err(|e| e.to_string())?;
    let row = |point: &mitcad_pump::BlowerPoint| FanRow {
        flow: M3_H * point.flow,
        pressure: point.pressure,
        total_pressure: point.total_pressure,
        shaft_power: point.power,
        torque: point.power / omega,
        efficiency: 100.0 * point.efficiency,
    };
    let mut warnings = Vec::new();
    if impeller.outlet.angle > 0.5 * PI + 1e-3 {
        warnings.push(
            "The blades are curved forward: such wheels were compared with no measured fan."
                .to_owned(),
        );
    }
    if spiral.is_none() {
        warnings
            .push("A wheel without a spiral housing was compared with no measured fan.".to_owned());
    }
    if !fan.wheel.closed {
        warnings.push(
            "The wheel has no shroud. The air that slips over the blades is not counted, so the pressure and the efficiency come out too high."
                .to_owned(),
        );
    }
    Ok(Solved {
        curve: found.points.iter().map(row).collect(),
        best: row(&found.best),
        standing: None,
        warnings,
    })
}

impl RotorStudy for StudyFan {
    type Reading = FanReading;
    type Results = FanResults;

    fn of(study: &SimulationStudy) -> Option<&Self> {
        (study.kind == StudyKind::Fan).then_some(&study.fan)
    }

    fn other_kind(name: &str) -> String {
        format!("{name} is not a fan study")
    }

    fn problems(&self) -> Vec<String> {
        if self.rotation_speed > 0.0 {
            Vec::new()
        } else {
            vec!["the rotation speed is not set".to_owned()]
        }
    }

    fn key(&self, bodies: &[(u128, Transform)]) -> String {
        key_of("fan-study-v1", self, bodies)
    }

    fn blade_key(&self, bodies: &[(u128, Transform)]) -> String {
        key_of("fan-reading-v1", &self.reading(), bodies)
    }

    fn read(&self, surface: &BladeSurface, control: &Control) -> Result<FanReading, String> {
        read_fan(self, surface, control)
    }

    fn solve(
        &self,
        key: String,
        reading: &FanReading,
        control: &Control,
    ) -> Result<FanResults, String> {
        solve_fan(self, key, reading, control)
    }
}
