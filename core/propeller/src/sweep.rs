// SPDX-License-Identifier: MIT
//! A propeller's curves over the flight speed at one rotation speed: from
//! standing still to where its thrust ends. The table a flight simulation
//! takes (mitcad#6077) is the same: thrust and power coefficients over the
//! advance ratio with a marked end, and past it the braking propeller down to
//! one that stands still in the wind.

use std::f64::consts::PI;

use mitcad_airfoil::Air;
use serde::{Deserialize, Serialize};

use crate::control::{Control, PropellerError, refused};
use crate::rotor::{Operation, Performance, Rotor};

/// The points from standing still to the end of the thrust.
const POINTS: usize = 40;
/// The step, in advance ratio, in which the end of the thrust is looked for.
const STEP: f64 = 0.1;
/// The highest advance ratio looked at.
const MOST_ADVANCE: f64 = 6.0;

/// The rows of the braking propeller.
const BRAKING: usize = 24;
/// The advance ratio that counts as a propeller standing in the wind: its
/// blade tips move at a 300th of the flight speed.
const STANDING: f64 = 1000.0;

/// A point of the curves.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CurvePoint {
    /// m/s.
    pub speed: f64,
    pub advance_ratio: f64,
    /// N.
    pub thrust: f64,
    /// N·m.
    pub torque: f64,
    /// W.
    pub power: f64,
    pub ct: f64,
    pub cp: f64,
    pub efficiency: Option<f64>,
    /// Whether the point is past the end of the thrust: the propeller
    /// brakes.
    pub braking: bool,
}

/// The curves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sweep {
    /// By rising speed, from 0.
    pub points: Vec<CurvePoint>,
    /// The speed at which the thrust ends, m/s; none when the blade tips
    /// reach the method's limit before.
    pub end: Option<f64>,
    /// Past the last point: the propeller that turns slower and slower in
    /// the wind, the last row one that stands. Empty when a part of its
    /// blades has no pitch, for which no flow is found there.
    #[serde(default)]
    pub braking: Vec<BrakePoint>,
}

/// The propeller past its curves. Its forces are by the speeds of the flight
/// and of the rotation together, `V² + (n D)²`: so they stay finite when it
/// stands, where those by the rotation alone do not.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BrakePoint {
    /// `V / (n D)`.
    pub advance_ratio: f64,
    /// `T / (ρ (V² + n² D²) D²)`, negative: it brakes.
    pub thrust: f64,
    /// `Q / (ρ (V² + n² D²) D³)`, negative: the wind drives it.
    pub torque: f64,
}

impl CurvePoint {
    fn of(performance: &Performance) -> Self {
        CurvePoint {
            speed: performance.operation.speed,
            advance_ratio: performance.advance_ratio,
            thrust: performance.thrust,
            torque: performance.torque,
            power: performance.power,
            ct: performance.ct,
            cp: performance.cp,
            efficiency: performance.efficiency,
            braking: performance.thrust < 0.0,
        }
    }
}

/// The braking propeller from the advance ratio `from` on. The rows keep the
/// blade tips' speed through the air that `rotation` (rad/s) gives them
/// standing still, so that no tip passes the method's limit and the Reynolds
/// numbers stay near the curves' own.
fn braking(
    rotor: &Rotor,
    rotation: f64,
    air: Air,
    from: f64,
    control: &Control,
) -> Result<Vec<BrakePoint>, PropellerError> {
    let (tip, diameter) = (rotation * rotor.radius(), 2.0 * rotor.radius());
    let (first, last) = (from.atan(), STANDING.atan());
    let mut rows = Vec::with_capacity(BRAKING);
    for i in 1..=BRAKING {
        let ratio = (first + (last - first) * i as f64 / BRAKING as f64).tan();
        // V / (n D) = π V / (Ω R).
        let (sin, cos) = (ratio / PI).atan().sin_cos();
        let operation = Operation {
            speed: tip * sin,
            rotation: tip * cos / rotor.radius(),
            air,
        };
        let found = match rotor.performance(&operation, control) {
            Ok(found) => found,
            Err(PropellerError::Cancelled) => return Err(PropellerError::Cancelled),
            Err(PropellerError::Refused(_)) => return Ok(Vec::new()),
        };
        let turning = operation.rotation / (2.0 * PI) * diameter;
        let force =
            air.density * (operation.speed.powi(2) + turning * turning) * diameter * diameter;
        rows.push(BrakePoint {
            advance_ratio: found.advance_ratio,
            thrust: found.thrust / force,
            torque: found.torque / (force * diameter),
        });
    }
    Ok(rows)
}

/// The curves of a propeller at a rotation speed (rad/s).
pub fn sweep(
    rotor: &Rotor,
    rotation: f64,
    air: Air,
    control: &Control,
) -> Result<Sweep, PropellerError> {
    let at = |speed: f64| {
        rotor.performance(
            &Operation {
                speed,
                rotation,
                air,
            },
            control,
        )
    };
    let standing = at(0.0)?;
    if standing.thrust <= 0.0 {
        return refused(
            "the propeller gives no thrust standing still: its blades have no pitch, or it turns the other way",
        );
    }
    let step = STEP * rotation / PI * rotor.radius();
    let (mut low, mut high) = (0.0, None);
    let mut limit = None;
    for i in 1..=(MOST_ADVANCE / STEP) as usize {
        let speed = step * i as f64;
        match at(speed) {
            Ok(found) if found.thrust < 0.0 => {
                high = Some(speed);
                break;
            }
            Ok(_) => low = speed,
            Err(PropellerError::Cancelled) => return Err(PropellerError::Cancelled),
            // The blade tips reach the method's limit.
            Err(PropellerError::Refused(_)) => {
                limit = Some(low);
                break;
            }
        }
    }
    let end = match high {
        Some(mut high) => {
            for _ in 0..30 {
                let middle = 0.5 * (low + high);
                if at(middle)?.thrust < 0.0 {
                    high = middle;
                } else {
                    low = middle;
                }
            }
            Some(low)
        }
        None => None,
    };
    let last = end.or(limit).unwrap_or(low);
    let mut points = Vec::with_capacity(POINTS + 1);
    points.push(CurvePoint::of(&standing));
    // Nothing flies when the first step is past the method's limit.
    let count = if last > 0.0 { POINTS } else { 1 };
    for i in 1..count {
        control.report(i as f64 / POINTS as f64);
        let speed = last * i as f64 / (POINTS - 1) as f64;
        points.push(CurvePoint::of(&at(speed)?));
    }
    // One point past the end, so that a chart crosses the axis.
    if let Some(end) = end
        && let Ok(past) = at(1.05 * end)
    {
        points.push(CurvePoint::of(&past));
    }
    let from = points.last().map_or(0.0, |p| p.advance_ratio);
    let braking = braking(rotor, rotation, air, from, control)?;
    control.report(1.0);
    Ok(Sweep {
        points,
        end,
        braking,
    })
}
