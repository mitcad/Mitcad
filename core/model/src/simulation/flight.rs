// SPDX-License-Identifier: MIT
//! The test flight of a simulation study (mitcad#6077): the settings a
//! flight starts with ([`StudyFlight`]) and what a flight's result says of
//! its limits ([`flight_notes`]). The flight itself is the crate
//! `mitcad-flight`'s.
//!
//! The aircraft comes from an aerodynamics study (mitcad#6073), whose model
//! `mitcad_flight::from_aerodynamics` makes one that flies.

use serde::{Deserialize, Serialize};

use mitcad_aero::reader::Frame;
use mitcad_flight::thrust::{Engine, PropellerCurves};
use mitcad_flight::{Aircraft, FlightError, FlightSession, Start, Trim, Wind};
use mitcad_vec3::{Vec3, sub};

use super::propeller::PropellerResults;
use super::{SimulationStudy, StudyKind};

/// The start height when the study gives none (m).
pub const DEFAULT_HEIGHT: f64 = 30.0;
/// The highest start (m): the air's density is the ground's.
pub const MAX_HEIGHT: f64 = 1000.0;
/// The fastest start and wind (m/s): the air is taken as incompressible.
pub const MAX_SPEED: f64 = 100.0;
/// The share of the aircraft's mass above which the air moved with its
/// wing, which the method leaves out, is told.
const MOVED_AIR_TOLD: f64 = 0.1;

/// How a study's test flight starts, saved with the study. The flight
/// itself is never saved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyFlight {
    /// The start height of the centre of gravity over the ground (m).
    #[serde(default = "default_height")]
    pub height: f64,
    /// The start speed through the air (m/s); none: the speed at which the
    /// aircraft balances hands off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    /// The wind 2 m over the ground (m/s).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub wind_speed: f64,
    /// Where the wind blows from, in degrees clockwise from the start
    /// heading: 0 a head wind, 90 from the right.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub wind_direction: f64,
    /// The throttle at the start, 0 to 1: the share of the propeller
    /// study's rotation speed.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub throttle: f64,
    /// The propeller study (mitcad#6074) whose propeller pulls the
    /// aircraft, at its place in the design; none: a glider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub propeller: Option<String>,
}

fn default_height() -> f64 {
    DEFAULT_HEIGHT
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

impl Default for StudyFlight {
    fn default() -> Self {
        Self {
            height: DEFAULT_HEIGHT,
            speed: None,
            wind_speed: 0.0,
            wind_direction: 0.0,
            throttle: 0.0,
            propeller: None,
        }
    }
}

/// Whether a kind of study has the air forces a flight needs.
pub fn flies(kind: StudyKind) -> bool {
    kind == StudyKind::Aerodynamics
}

impl StudyFlight {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Why a study cannot keep the settings, if it cannot.
    pub fn check(&self, study: &SimulationStudy) -> Result<(), String> {
        let name = &study.name;
        if !flies(study.kind) && !self.is_default() {
            return Err(format!(
                "{name}: only an aircraft study takes flight settings"
            ));
        }
        self.check_values().map_err(|e| format!("{name}: {e}"))
    }

    /// Why the values themselves cannot be flown from.
    pub fn check_values(&self) -> Result<(), String> {
        let within = |v: f64, low: f64, high: f64| v.is_finite() && (low..=high).contains(&v);
        if !(self.height > 0.0 && within(self.height, 0.0, MAX_HEIGHT)) {
            return Err(format!(
                "the start height must be above 0 and at most {MAX_HEIGHT:.0} m"
            ));
        }
        if self
            .speed
            .is_some_and(|v| !(v > 0.0 && within(v, 0.0, MAX_SPEED)))
        {
            return Err(format!(
                "the start speed must be above 0 and at most {MAX_SPEED:.0} m/s"
            ));
        }
        if !within(self.wind_speed, 0.0, MAX_SPEED) {
            return Err(format!(
                "the wind speed must be from 0 to {MAX_SPEED:.0} m/s"
            ));
        }
        if !within(self.wind_direction, -360.0, 360.0) {
            return Err("the wind direction must be from -360 to 360 degrees".to_owned());
        }
        if !within(self.throttle, 0.0, 1.0) {
            return Err("the throttle must be from 0 to 1".to_owned());
        }
        Ok(())
    }

    /// The flight of an aircraft from these settings.
    pub fn session(&self, aircraft: Aircraft) -> Result<FlightSession, FlightError> {
        self.check_values().map_err(FlightError::Input)?;
        FlightSession::new(
            aircraft,
            Wind {
                speed: self.wind_speed,
                from: self.wind_direction.to_radians(),
            },
            Start {
                height: self.height,
                speed: self.speed,
                throttle: self.throttle,
            },
        )
    }
}

/// A propeller study's propeller on the aircraft whose axes in the design
/// are `frame` and whose center of gravity is `center` (m, in those axes).
/// `rotor_inertia` is that of what turns, about its axis (kg·m²), and
/// `rotation_speed` the study's (rpm), which full throttle gives.
pub fn propeller_engine(
    results: &PropellerResults,
    rotation_speed: f64,
    frame: &Frame,
    center: Vec3,
    rotor_inertia: f64,
) -> Result<Engine, String> {
    // The study's axes are x aft and z up, the flight's x forward and z
    // down.
    let turned = |v: Vec3| [-v[0], v[1], -v[2]];
    let shape = &results.shape;
    let axis = turned(frame.direction(shape.thrust_direction));
    if axis[0] <= 0.0 {
        return Err(
            "its propeller pulls the aircraft backwards: check which way it turns and the aircraft's direction of flight"
                .to_owned(),
        );
    }
    let curves =
        PropellerCurves::new(&results.sweep, 2e-3 * shape.radius).map_err(|e| e.to_string())?;
    Ok(Engine {
        propeller: Box::new(curves),
        at: turned(sub(frame.point(shape.axis.origin), center)),
        axis,
        full_rotation: rotation_speed / 60.0,
        clockwise: shape.clockwise,
        rotor_inertia,
    })
}

/// What a flight's result tells of its limits, in words: always the
/// method's, then what this aircraft adds.
pub fn flight_notes(aircraft: &Aircraft, trim: Option<&Trim>) -> Vec<String> {
    let mut notes = vec![
        "An estimate for rigid fixed-wing models at low speed. Stall and spin are indicative only."
            .to_owned(),
        "Left out: ground effect, take-off and landing roll, propeller wash over the tail, gusts and thermals."
            .to_owned(),
        // ISO 2533: 9.3 % less dense at 1000 m, so √(1/0.907) = 1.05.
        "The air is as dense at every height as in the study. At 1000 m real air is 9 % thinner, and the aircraft flies and stalls 5 % faster."
            .to_owned(),
    ];
    let share = aircraft.air.moved_air(aircraft.density) / aircraft.mass.mass();
    if share > MOVED_AIR_TOLD {
        notes.push(format!(
            "The aircraft is very light: the air that moves with its wing, about {:.0} % of its mass, is left out, so it answers a little too fast.",
            100.0 * share
        ));
    }
    if !aircraft.engines.is_empty() {
        notes.push(
            "With the throttle closed the propeller stands still and brakes. One that turns freely in the wind brakes less, and a folded one hardly at all: glide without the propeller study to see that."
                .to_owned(),
        );
    }
    if let Some(trim) = trim.filter(|t| t.throttle > 0.0 && !aircraft.engines.is_empty()) {
        // What the propellers put on the airframe about its length.
        let flow = aircraft.flow(&trim.state(DEFAULT_HEIGHT), &Wind::default());
        let roll: f64 = aircraft
            .engines
            .iter()
            .map(|engine| engine.load(&flow, &trim.controls()).moment[0])
            .sum();
        if roll > 0.0 {
            notes.push(
                "The start balances the speed and the nose, not the roll: the propeller's torque slowly rolls the aircraft to the right. Hold it with the ailerons."
                    .to_owned(),
            );
        } else if roll < 0.0 {
            notes.push(
                "The start balances the speed and the nose, not the roll: the propeller's torque slowly rolls the aircraft to the left. Hold it with the ailerons."
                    .to_owned(),
            );
        }
    }
    if let Some(trim) = trim {
        if trim.neutral_point_behind < 0.0 {
            notes.push(format!(
                "Unstable: the center of gravity is {:.0} mm behind the neutral point.",
                -1000.0 * trim.neutral_point_behind
            ));
        }
        if trim.stalled > 0.0 {
            notes.push(format!(
                "At the start {:.0} % of the wing and tail area is stalled.",
                100.0 * trim.stalled
            ));
        }
    }
    notes
}
