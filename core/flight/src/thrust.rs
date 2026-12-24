// SPDX-License-Identifier: MIT
//! A propeller on the aircraft: its thrust along its axis at its place, the
//! torque it puts on the airframe and its rotor's spin.

use std::f64::consts::TAU;

use mitcad_propeller::sweep::Sweep;
use mitcad_vec3::{Vec3, add, cross, dot, scale};

use crate::air::{Controls, Flow, Load};
use crate::error::FlightError;

/// Thrust and torque of a propeller over its speed through the air.
pub trait Propeller: Send {
    /// Thrust (N) and the torque that turns it (N·m), at `along` m/s along
    /// its axis and `rotation` turns a second (0: it stands and brakes; the
    /// torque then holds it).
    fn thrust_and_torque(&self, along: f64, rotation: f64, density: f64) -> (f64, f64);
}

/// A propeller study's curves (mitcad#6074), computed at one rotation and
/// read at any by the advance ratio: what the Reynolds number changes at
/// another rotation is left out. Before the first row (flown backwards) the
/// standing propeller's values hold. Past the last one the propeller brakes,
/// the more the slower it turns and down to one that stands in the wind.
#[derive(Clone, Debug, PartialEq)]
pub struct PropellerCurves {
    diameter: f64,
    /// Advance ratio, thrust and power coefficient, by rising ratio.
    rows: Vec<[f64; 3]>,
    /// From the last row on: the angle whose tangent is the advance ratio,
    /// thrust and torque by `V² + (n D)²` ([`mitcad_propeller::BrakePoint`]).
    braking: Vec<[f64; 3]>,
}

/// The two values of rows at a place, straight between them and held beyond
/// their ends.
fn between(rows: &[[f64; 3]], at: f64) -> [f64; 2] {
    let next = rows.partition_point(|r| r[0] <= at);
    if next == 0 || next == rows.len() {
        let [_, first, second] = rows[next.saturating_sub(1)];
        return [first, second];
    }
    let (a, b) = (rows[next - 1], rows[next]);
    let share = (at - a[0]) / (b[0] - a[0]);
    [1, 2].map(|k| a[k] + share * (b[k] - a[k]))
}

impl PropellerCurves {
    /// From the curves of a propeller of a diameter (m).
    pub fn new(sweep: &Sweep, diameter: f64) -> Result<Self, FlightError> {
        let unreadable = || {
            FlightError::Input(
                "the propeller's curves cannot be read: solve its study again".to_owned(),
            )
        };
        let rows: Vec<[f64; 3]> = sweep
            .points
            .iter()
            .map(|p| [p.advance_ratio, p.ct, p.cp])
            .collect();
        let Some(&[last, ct, cp]) = rows.last() else {
            return Err(unreadable());
        };
        if sweep.braking.is_empty() {
            return Err(FlightError::Input(
                "the drag of the propeller cannot be calculated when it turns slowly or stands: a part of its blades has no pitch"
                    .to_owned(),
            ));
        }
        // The last row's values by both speeds, where the braking begins.
        let both = 1.0 + last * last;
        let mut braking = vec![[last.atan(), ct / both, cp / (TAU * both)]];
        braking.extend(
            sweep
                .braking
                .iter()
                .map(|p| [p.advance_ratio.atan(), p.thrust, p.torque]),
        );
        let usable = |list: &[[f64; 3]]| {
            list.windows(2).all(|w| w[0][0] < w[1][0])
                && list.iter().flatten().all(|v| v.is_finite())
        };
        if !usable(&rows) || !usable(&braking) || !(diameter.is_finite() && diameter > 0.0) {
            return Err(unreadable());
        }
        Ok(Self {
            diameter,
            rows,
            braking,
        })
    }
}

impl Propeller for PropellerCurves {
    fn thrust_and_torque(&self, along: f64, rotation: f64, density: f64) -> (f64, f64) {
        let d = self.diameter;
        let turning = rotation * d;
        let last = self.rows[self.rows.len() - 1][0];
        if along > 0.0 && along > last * turning {
            let [thrust, torque] = between(&self.braking, along.atan2(turning));
            let force = density * (along * along + turning * turning) * d * d;
            return (thrust * force, torque * force * d);
        }
        if rotation <= 0.0 {
            return (0.0, 0.0);
        }
        let [ct, cp] = between(&self.rows, along / turning);
        let pressure = density * rotation * rotation * d.powi(4);
        (ct * pressure, cp * pressure * d / TAU)
    }
}

/// A propeller at its place.
pub struct Engine {
    pub propeller: Box<dyn Propeller>,
    /// Its middle from the centre of mass, in body axes (m).
    pub at: Vec3,
    /// The unit vector it pulls along, in body axes.
    pub axis: Vec3,
    /// Its rotation at full throttle (turns a second).
    pub full_rotation: f64,
    /// Whether it turns clockwise seen from behind (about `axis` by the
    /// right-hand rule).
    pub clockwise: bool,
    /// The inertia of what turns, about its axis (kg·m²).
    pub rotor_inertia: f64,
}

impl Engine {
    fn sense(&self) -> f64 {
        if self.clockwise { 1.0 } else { -1.0 }
    }

    /// The throttle is the share of the full rotation: closed, the propeller
    /// stands still.
    fn rotation(&self, controls: &Controls) -> f64 {
        self.full_rotation * controls.throttle
    }

    pub fn load(&self, flow: &Flow, controls: &Controls) -> Load {
        let rotation = self.rotation(controls);
        let along = dot(add(flow.velocity, cross(flow.turn, self.at)), self.axis);
        let (thrust, torque) = self
            .propeller
            .thrust_and_torque(along, rotation, flow.density);
        let force = scale(self.axis, thrust);
        Load {
            force,
            // The airframe takes the reaction, against the turning.
            moment: add(
                cross(self.at, force),
                scale(self.axis, -self.sense() * torque),
            ),
        }
    }

    /// The rotor's angular momentum in body axes (kg·m²/s).
    pub fn spin(&self, controls: &Controls) -> Vec3 {
        let speed = TAU * self.rotation(controls);
        scale(self.axis, self.sense() * self.rotor_inertia * speed)
    }
}
