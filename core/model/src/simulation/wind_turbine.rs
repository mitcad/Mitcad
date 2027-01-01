// SPDX-License-Identifier: MIT
//! Wind turbine studies (mitcad#8139): what a modelled open rotor takes from
//! the wind, by blade element momentum theory (`mitcad_propeller::turbine`).
//!
//! Here: the study's operating point and what its user may set right about
//! the rotor found ([`StudyWindTurbine`]), where the wind comes from
//! ([`WindFacing`]), the keys, the results as their file keeps them
//! ([`WindTurbineResults`]) and the calculation ([`solve_wind_turbine`]).
//! The blades are read as a propeller study's are.

use std::f64::consts::PI;

use mitcad_airfoil::Air;
use mitcad_propeller::{
    Axis, BladeReading, Control, PropellerError, RotorUse, Turbine, WindCurves, WindLoad,
    WindOperation, WindPerformance, rotor, wind_side,
};
// The API tells the curves' points and the blades by these.
pub use mitcad_propeller::{WindPoint, WindSide};
use mitcad_vec3::{self as v3, Vec3};
use serde::{Deserialize, Serialize};

use super::blades::BladeSurface;
use super::light_results::LightResults;
use super::propeller::{
    MOST_ROTATION, StudyPropeller, check_blades, is_no, key_of, mild, read_blades_as, ring_at,
};
use super::rotor_study::RotorStudy;
use super::{AxisSpec, SimulationStudy, StudyKind};
use crate::transform::Transform;

/// The ending of the results files.
pub const RESULTS_SUFFIX: &str = "wind-turbine.json";
/// The strongest wind taken, m/s.
pub const MOST_WIND: f64 = 100.0;

/// What the method leaves out and how near it comes, in words: with the
/// results, in the report and in the user guide. The numbers are those of
/// core/propeller/README.md, "In the wind".
pub const LIMITS: &[&str] = &[
    "This is an estimate for an open rotor in a steady wind straight along its axis. Near the best speed of a measured rotor of 0.8 m the power came out 9 to 18 % too low and the thrust 3 to 10 % too low.",
    "Where the blades stall, as in strong wind at a held rotation speed, the power comes out far too high: against a measured rotor of 10 m by up to 65 %, and by 33 % shortly before the stall.",
    "A propeller that the wind drives is met only roughly: against a measured one of 1.22 m the thrust came out 17 to 37 % too low, the torque from 31 % too low to 48 % too high.",
    "The power is the rotor's at its shaft. A generator, a gearbox and the bearings take their part of it.",
    "The starting torque is that of the blades standing still. It was not compared with measurements, and what the bearings and the generator hold against it is not taken off.",
    "The blades are taken as rigid: they do not bend or twist under their load.",
    "Left out: a tower and what else stands beside the rotor, gusts, wind from the side, other turbines nearby, ducts, vertical axes, the control of the blades' angle, noise, and water.",
];

/// A wind turbine study's own values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyWindTurbine {
    /// The axis it turns about, in the design's coordinates; none: found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<AxisSpec>,
    /// Turns the other way than the blades' edges tell.
    #[serde(default, skip_serializing_if = "is_no")]
    pub reverse: bool,
    /// Where the blades begin, mm from the axis; none: found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blade_start: Option<f64>,
    /// The wind comes from the other side than the one from which it gives
    /// the rotor more power.
    #[serde(default, skip_serializing_if = "is_no")]
    pub wind_from_other_side: bool,
    /// m/s; 0: not set yet.
    #[serde(default)]
    pub wind_speed: f64,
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

impl Default for StudyWindTurbine {
    fn default() -> Self {
        Self {
            axis: None,
            reverse: false,
            blade_start: None,
            wind_from_other_side: false,
            wind_speed: 0.0,
            rotation_speed: 0.0,
            height: 0.0,
            temperature: mild(),
        }
    }
}

impl StudyWindTurbine {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Why a study cannot keep the values, if it cannot.
    pub fn check(&self, study: &SimulationStudy) -> Result<(), String> {
        let name = &study.name;
        if study.kind != StudyKind::WindTurbine {
            return if self.is_default() {
                Ok(())
            } else {
                Err(format!(
                    "{name}: only a wind turbine study takes a wind turbine's operating point"
                ))
            };
        }
        check_blades(name, self.axis.as_ref(), self.blade_start)?;
        let within = |value: f64, most: f64| value.is_finite() && (0.0..=most).contains(&value);
        if !within(self.wind_speed, MOST_WIND) {
            return Err(format!(
                "{name}: the wind speed must be from 0 to {MOST_WIND} m/s"
            ));
        }
        if !within(self.rotation_speed, MOST_ROTATION) {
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

    /// The operating point in the calculation's units.
    pub fn operation(&self) -> Result<WindOperation, String> {
        Ok(WindOperation {
            wind: self.wind_speed,
            rotation: self.rotation_speed * PI / 30.0,
            air: self.air()?,
        })
    }

    /// The values the blades are read with, as a propeller study has them.
    fn blades(&self) -> StudyPropeller {
        StudyPropeller {
            axis: self.axis,
            reverse: self.reverse,
            blade_start: self.blade_start,
            ..StudyPropeller::default()
        }
    }
}

/// Where the wind comes from, and how the rotor turns in it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindFacing {
    pub side: WindSide,
    /// Where the wind blows to (unit).
    pub direction: Vec3,
    /// Seen from behind the rotor, looking into the wind.
    pub clockwise: bool,
    /// The blades bulge toward the wind instead of away from it.
    pub bent_wrong: bool,
}

impl WindFacing {
    /// The side from which the wind gives the rotor more power, or the other
    /// one when the study says so.
    pub fn find(
        values: &StudyWindTurbine,
        blades: &BladeReading,
        control: &Control,
    ) -> Result<Self, PropellerError> {
        let found = wind_side(&blades.rotor()?, control)?;
        let side = if values.wind_from_other_side {
            found.other()
        } else {
            found
        };
        let direction = match side {
            // From where the blades would pull to.
            WindSide::Front => v3::scale(blades.thrust_direction, -1.0),
            WindSide::Behind => blades.thrust_direction,
        };
        Ok(Self {
            side,
            direction,
            clockwise: v3::dot(blades.rotation_axis, direction) < 0.0,
            bent_wrong: blades.bent_into_the_wind(side),
        })
    }

    /// What the user should check about the blades in this wind, in words.
    pub fn notes(&self, blades: &BladeReading) -> Vec<String> {
        let mut notes = blades.notes.clone();
        if self.bent_wrong {
            notes.push(
                "The blades are cambered the wrong way for this wind: they bulge toward it, as a propeller's do that the wind drives. A wind turbine's blades bulge away from the wind and give more power."
                    .to_owned(),
            );
        }
        notes
    }
}

/// The rotor as the results keep it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindTurbineShape {
    pub axis: Axis,
    pub blades: usize,
    /// mm.
    pub radius: f64,
    /// mm.
    pub blade_start: f64,
    /// Seen from behind the rotor, looking into the wind.
    pub clockwise: bool,
    /// Where the wind blows to (unit).
    pub wind_direction: Vec3,
    /// What the user should check about the blades, in words.
    pub notes: Vec<String>,
}

/// A wind turbine study's results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindTurbineResults {
    pub key: String,
    pub shape: WindTurbineShape,
    /// At the study's operating point.
    pub performance: WindPerformance,
    /// What the wind turns the standing rotor with, N·m; negative: the other
    /// way than it is to turn.
    pub starting_torque: f64,
    pub curves: WindCurves,
    /// What makes these numbers less sure than the method's limits say, in
    /// words.
    pub warnings: Vec<String>,
}

impl LightResults for WindTurbineResults {
    const SUFFIX: &'static str = RESULTS_SUFFIX;

    fn key(&self) -> &str {
        &self.key
    }
}

impl WindTurbineResults {
    /// The ring of the blades a place of the design lies in: none in the
    /// hub, the last one beyond the tip.
    pub fn ring_at(&self, place: Vec3) -> Option<&WindLoad> {
        ring_at(&self.shape.axis, place, &self.performance.rings, |ring| {
            (ring.from, ring.to)
        })
    }
}

/// Revolutions per minute.
pub fn rpm(rotation: f64) -> f64 {
    rotation * 30.0 / PI
}

/// The share of the blades from which something about them is told.
const TOLD: f64 = 1.0 / 3.0;

fn warnings(performance: &WindPerformance, starting: f64, curves: &WindCurves) -> Vec<String> {
    let mut out = Vec::new();
    let percent = |share: f64| (100.0 * share).round();
    if curves.best.is_none() {
        out.push(
            "The rotor gives no power in this wind at any rotation speed with its leading edges ahead."
                .to_owned(),
        );
    } else if performance.power < 0.0 {
        out.push(match curves.runaway {
            Some(runaway) if performance.operation.rotation > runaway => format!(
                "The wind does not drive the rotor at this rotation speed: something else has to turn it. In this wind it gives power below {:.0} rpm.",
                rpm(runaway)
            ),
            _ => "The wind does not drive the rotor at this rotation speed: something else has to turn it."
                .to_owned(),
        });
    }
    if starting <= 0.0 {
        out.push(
            "The wind does not start the rotor: standing still, it is not turned the way it is to turn."
                .to_owned(),
        );
    }
    if performance.stalled > TOLD {
        out.push(format!(
            "The air has separated from {} % of the blades' length (stall): the real power may be 40 % lower.",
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
    if performance.loaded > TOLD {
        out.push(format!(
            "The rotor holds up the wind so strongly on {} % of the blades' length that the thrust there follows measurements in place of the theory: it is less sure.",
            percent(performance.loaded)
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

/// The results of a rotor read at a study's operating point.
pub fn solve_wind_turbine(
    values: &StudyWindTurbine,
    key: String,
    blades: &BladeReading,
    control: &Control,
) -> Result<WindTurbineResults, String> {
    let operation = values.operation()?;
    let words = |e: PropellerError| e.to_string();
    let rotor = blades.rotor().map_err(words)?;
    let facing = WindFacing::find(values, blades, control).map_err(words)?;
    let turbine = Turbine::new(&rotor, facing.side);
    let performance = turbine.performance(&operation, control).map_err(words)?;
    let standing = WindOperation {
        rotation: 0.0,
        ..operation
    };
    let starting_torque = turbine
        .performance(&standing, control)
        .map_err(words)?
        .torque;
    let curves = turbine.curves(&operation, control).map_err(words)?;
    Ok(WindTurbineResults {
        key,
        shape: WindTurbineShape {
            axis: blades.axis,
            blades: rotor.blades(),
            radius: blades.radius,
            blade_start: blades.blade_start,
            clockwise: facing.clockwise,
            wind_direction: facing.direction,
            notes: facing.notes(blades),
        },
        warnings: warnings(&performance, starting_torque, &curves),
        performance,
        starting_torque,
        curves,
    })
}

impl RotorStudy for StudyWindTurbine {
    type Reading = BladeReading;
    type Results = WindTurbineResults;

    fn of(study: &SimulationStudy) -> Option<&Self> {
        (study.kind == StudyKind::WindTurbine).then_some(&study.wind_turbine)
    }

    fn other_kind(name: &str) -> String {
        format!("{name} is not a wind turbine study")
    }

    fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if self.wind_speed <= 0.0 {
            problems.push("there is no wind: the wind speed is not set".to_owned());
        }
        if self.rotation_speed <= 0.0 {
            problems.push("the rotation speed is not set".to_owned());
        }
        problems
    }

    fn key(&self, bodies: &[(u128, Transform)]) -> String {
        key_of("wind-turbine-study-v1", self, bodies)
    }

    fn blade_key(&self, bodies: &[(u128, Transform)]) -> String {
        key_of("wind-turbine-blades-v1", &self.blades(), bodies)
    }

    fn read(&self, surface: &BladeSurface, control: &Control) -> Result<BladeReading, String> {
        read_blades_as(RotorUse::WindTurbine, &self.blades(), surface, control)
    }

    fn solve(
        &self,
        key: String,
        blades: &BladeReading,
        control: &Control,
    ) -> Result<WindTurbineResults, String> {
        solve_wind_turbine(self, key, blades, control)
    }
}
