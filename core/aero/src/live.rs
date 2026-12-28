// SPDX-License-Identifier: MIT
//! A solved aircraft at any angle of attack, sideslip, speed and deflection
//! of its control surfaces, from the matrix the solve left: for numbers and
//! a picture that follow a slider (mitcad#6077).
//!
//! **Cost**, by arithmetic for the usual division (66 strips, 476 panels):
//! the matrix is factorised once, about 36 million multiplications, when the
//! study is solved. A condition is then a few steps of Newton's method on
//! the strips, each a system of 66 unknowns (`n³/3`, 96,000 multiplications)
//! with its matrix and rests (20,000), and one sum over the panels (`2 · 476
//! · 72`, 69,000), in a sideslip once more `n³` (290,000) for the wake that
//! goes to the side: about a million near the solved flight. A condition
//! farther off is reached in parts, each strip's turn the start of the next
//! part's, as the curves by angle are: at most about ten parts, 9 million.
//!
//! A condition's answer depends on the condition alone, not on the one
//! asked before it: the way always begins at the solved flight.

use serde::Serialize;

use crate::aircraft::{LARGEST_DEFLECTION, LARGEST_MACH, LOWEST_REYNOLDS, Model, State};
use crate::control::Control;
use crate::error::AeroError;
use crate::lattice::Motion;
use crate::results::{AeroResults, StripStates, UNTRUSTED};
use crate::surface::ControlKind;

/// The largest sideslip (degrees): the wake trails along the aircraft's own
/// axis, which holds for small angles.
pub const LARGEST_SIDESLIP: f64 = 15.0;
/// The longest parts of a way: angle of attack, sideslip and deflection
/// (degrees).
const PARTS: [f64; 3] = [3.0, 5.0, 8.0];
/// What a value may lie beyond its range by rounding.
const ROUNDING: f64 = 1e-9;

/// How the aircraft flies: angles in degrees, as the results give them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Condition {
    /// m/s.
    pub speed: f64,
    pub angle: f64,
    /// The air from the right is positive.
    pub sideslip: f64,
    /// One for each control surface: trailing edge down, ailerons that roll
    /// to the right and a rudder that turns the nose to the right are
    /// positive.
    pub deflections: Vec<f64>,
}

impl Condition {
    fn motion(&self) -> Motion {
        Motion::straight(
            self.speed,
            self.angle.to_radians(),
            self.sideslip.to_radians(),
        )
    }

    fn radians(&self) -> Vec<f64> {
        self.deflections.iter().map(|d| d.to_radians()).collect()
    }

    /// Into how many parts the way to `to` is divided.
    fn parts(&self, to: &Condition) -> usize {
        let turned = self
            .deflections
            .iter()
            .zip(&to.deflections)
            .map(|(a, b)| (b - a).abs())
            .fold(0.0, f64::max);
        let ways = [
            (to.angle - self.angle).abs(),
            (to.sideslip - self.sideslip).abs(),
            turned,
        ];
        ways.iter()
            .zip(PARTS)
            .map(|(way, part)| (way / part).ceil())
            .fold(1.0, f64::max) as usize
    }

    /// The condition at a share of the way to `to`.
    fn toward(&self, to: &Condition, share: f64) -> Condition {
        let mix = |a: f64, b: f64| a + share * (b - a);
        Condition {
            speed: mix(self.speed, to.speed),
            angle: mix(self.angle, to.angle),
            sideslip: mix(self.sideslip, to.sideslip),
            deflections: self
                .deflections
                .iter()
                .zip(&to.deflections)
                .map(|(a, b)| mix(*a, *b))
                .collect(),
        }
    }
}

/// Where the method holds for an aircraft, each from the least to the
/// largest: degrees and m/s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Range {
    /// From a little lift downward to just past the highest lift.
    pub angle: [f64; 2],
    pub sideslip: [f64; 2],
    pub speed: [f64; 2],
    pub deflection: [f64; 2],
}

/// Coefficients by the wing's area, its span (roll and yaw) and its mean
/// chord (pitch).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Coefficients {
    pub lift: f64,
    pub drag: f64,
    pub induced_drag: f64,
    pub profile_drag: f64,
    /// The fuselage's and the extra drag.
    pub body_drag: f64,
    /// To the aircraft's right.
    pub side: f64,
    /// To the right.
    pub roll: f64,
    /// Nose up.
    pub pitch: f64,
    /// Nose to the right.
    pub yaw: f64,
}

/// Forces (N) and moments about the center of gravity (N·m), signed as the
/// [`Coefficients`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Forces {
    pub lift: f64,
    pub drag: f64,
    pub side: f64,
    pub roll: f64,
    pub pitch: f64,
    pub yaw: f64,
}

/// The aircraft in a condition.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AirForces {
    pub condition: Condition,
    pub coefficients: Coefficients,
    pub forces: Forces,
    pub lift_to_drag: f64,
    /// The lift in weights; none without a mass.
    pub load_factor: Option<f64>,
    pub strips: StripStates,
    /// The least part of its highest lift any strip has left: 0 at its
    /// stall, below it past it.
    pub stall_margin: f64,
    pub warnings: Vec<String>,
}

/// A solved aircraft with its matrix.
pub struct Live {
    model: Model,
    solved: Condition,
    /// The strips' turns in the solved flight.
    turn: Vec<f64>,
    range: Range,
}

/// The state in a condition, reached in parts from another one with its
/// strips' turns.
fn reach(
    model: &Model,
    from: &Condition,
    turn: Option<&[f64]>,
    to: &Condition,
    control: &Control,
) -> Result<State, AeroError> {
    let parts = from.parts(to);
    let mut turn = turn.map(<[f64]>::to_vec);
    for k in 1..parts {
        let at = from.toward(to, k as f64 / parts as f64);
        turn = Some(model.turns(&at.motion(), &at.radians(), turn.as_deref(), control)?);
    }
    model.state(&to.motion(), &to.radians(), turn.as_deref(), control)
}

impl Live {
    /// The aircraft whose `results` the model gave.
    pub fn new(model: Model, results: &AeroResults, control: &Control) -> Result<Self, AeroError> {
        let elevator = results.level.map_or(0.0, |level| level.elevator);
        let solved = Condition {
            speed: results.speed,
            angle: results.in_flight.angle,
            sideslip: 0.0,
            deflections: model
                .aircraft
                .controls
                .iter()
                .map(|c| {
                    if c.kind == ControlKind::Elevator {
                        elevator
                    } else {
                        0.0
                    }
                })
                .collect(),
        };
        let rest = Condition {
            angle: 0.0,
            deflections: vec![0.0; solved.deflections.len()],
            ..solved.clone()
        };
        let state = reach(&model, &rest, None, &solved, control)?;
        // The curves by angle end where the method does.
        let angle = results
            .angles
            .iter()
            .map(|row| row.angle)
            .fold([solved.angle; 2], |[low, high], a| {
                [low.min(a), high.max(a)]
            });
        let air = model.aircraft.air;
        let largest = LARGEST_DEFLECTION.to_degrees();
        let range = Range {
            angle,
            sideslip: [-LARGEST_SIDESLIP, LARGEST_SIDESLIP],
            speed: [
                LOWEST_REYNOLDS * air.viscosity / (air.density * model.reference.chord),
                LARGEST_MACH * air.sound,
            ],
            deflection: [-largest, largest],
        };
        Ok(Self {
            model,
            solved,
            turn: state.turn,
            range,
        })
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    /// The flight the study was solved in.
    pub fn solved(&self) -> &Condition {
        &self.solved
    }

    pub fn range(&self) -> &Range {
        &self.range
    }

    /// Why the method does not hold in a condition, if it does not.
    fn refuse(&self, at: &Condition) -> Result<(), AeroError> {
        let within = |v: f64, [low, high]: [f64; 2]| v >= low - ROUNDING && v <= high + ROUNDING;
        let refused = |text: String| Err(AeroError::Input(text));
        let range = &self.range;
        let [low, high] = range.angle;
        if !within(at.angle, range.angle) {
            return refused(format!(
                "the angle of attack must be from {low:.1} to {high:.1}°: beyond it the wing is stalled and the method does not hold"
            ));
        }
        if !within(at.sideslip, range.sideslip) {
            return refused(format!(
                "the sideslip must be from -{LARGEST_SIDESLIP:.0} to {LARGEST_SIDESLIP:.0}°: beyond it the method does not hold"
            ));
        }
        let [low, high] = range.speed;
        if !within(at.speed, range.speed) {
            return refused(format!(
                "the speed must be from {low:.1} to {high:.0} m/s: below it this aircraft's Reynolds number and above it the speed of sound end the method"
            ));
        }
        let controls = &self.model.aircraft.controls;
        if at.deflections.len() != controls.len() {
            return refused("each control surface needs a deflection".to_owned());
        }
        for (control, &deflection) in controls.iter().zip(&at.deflections) {
            if !within(deflection, range.deflection) {
                return refused(format!(
                    "{}: its deflection must be from -{high:.0} to {high:.0}°",
                    control.name,
                    high = range.deflection[1]
                ));
            }
        }
        Ok(())
    }

    /// The aircraft in a condition; refused in words where the method does
    /// not hold.
    pub fn at(&self, condition: &Condition, control: &Control) -> Result<AirForces, AeroError> {
        self.refuse(condition)?;
        let model = &self.model;
        let state = reach(model, &self.solved, Some(&self.turn), condition, control)?;
        let row = model.angle_row(&state);
        let area = model.pressure(state.speed()) * model.reference.area;
        let (span, chord) = (model.reference.span, model.reference.chord);
        let forces = Forces {
            lift: state.lift,
            drag: state.drag,
            side: state.force[1],
            // The aircraft's axes have x aft: right and nose right turn
            // against them.
            roll: -state.moment[0],
            pitch: state.pitching(),
            yaw: -state.moment[2],
        };
        let strips = model.strip_rows(&state);
        let mut warnings = Vec::new();
        model.check_reynolds(state.speed(), &mut warnings)?;
        if strips.rows.iter().any(|r| !r.trusted) {
            warnings.push(UNTRUSTED.to_owned());
        }
        for (index, surface) in model.aircraft.surfaces.iter().enumerate() {
            let stalled = model
                .lattice
                .strips()
                .iter()
                .zip(&strips.rows)
                .any(|(strip, row)| strip.surface == index && row.used > 1.0);
            if stalled {
                warnings.push(format!(
                    "{}: a part of its span is past its stall.",
                    surface.name
                ));
            }
        }
        let weight = model.weight();
        Ok(AirForces {
            condition: condition.clone(),
            coefficients: Coefficients {
                lift: row.lift,
                drag: row.drag,
                induced_drag: row.induced_drag,
                profile_drag: row.profile_drag,
                body_drag: row.body_drag,
                side: forces.side / area,
                roll: forces.roll / (area * span),
                pitch: forces.pitch / (area * chord),
                yaw: forces.yaw / (area * span),
            },
            forces,
            lift_to_drag: row.lift_to_drag,
            load_factor: (weight > 0.0).then(|| state.lift / weight),
            stall_margin: strips
                .rows
                .iter()
                .map(|r| 1.0 - r.used)
                .fold(f64::INFINITY, f64::min),
            strips,
            warnings,
        })
    }
}
