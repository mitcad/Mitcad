// SPDX-License-Identifier: MIT
//! The aircraft's own motions about its trimmed flight: the equations
//! differentiated numerically, split into the motions along and across the
//! plane of symmetry (Etkin and Reid, Dynamics of Flight, 3rd ed., 1996,
//! chapters 4 and 6), and their roots.
//!
//! An air model that follows the flow with a lag has more states than the
//! body. They enter to first order: a memory that is behind by its lag in a
//! steadily changing flow adds forces in proportion to the rates, which is
//! what the derivatives to the rate of the angle of attack are.

use crate::air::Controls;
use crate::aircraft::Aircraft;
use crate::body::{Quat, Rate, State};
use crate::error::FlightError;
use crate::linalg::{Complex, eigenvalues4, eigenvector4, solve};
use crate::trim::Trim;
use crate::wind::Wind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeKind {
    /// The nose swings at nearly constant speed (the short period).
    FastPitching,
    /// Speed and height trade places (the phugoid).
    SlowPitching,
    /// The aircraft swings sideways and rolls (the Dutch roll).
    SideSwing,
    /// A roll dies out against the wing's resistance.
    RollDamping,
    /// A turn slowly tightens or straightens.
    Spiral,
}

/// One motion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mode {
    pub kind: ModeKind,
    /// Its root's real part (1/s): negative dies out.
    pub growth: f64,
    /// Its root's imaginary part (rad/s); 0 does not swing.
    pub frequency: f64,
    /// How the aircraft moves in it beside the steady flight, for a drawing
    /// that moves: the way (m) forward, to the right and down and the
    /// turning (radians) in roll, pitch and yaw, along and about the body
    /// axes. Each is `|z| e^(growth t) cos(frequency t + phase of z)`. The
    /// largest turning is 1 radian at phase 0 (the largest way 1 m when it
    /// does not turn); the motion is small, so any share of it is as true.
    pub shape: [Complex; 6],
}

impl Mode {
    /// Seconds of one swing.
    pub fn period(&self) -> Option<f64> {
        (self.frequency > 0.0).then(|| std::f64::consts::TAU / self.frequency)
    }

    /// Seconds in which it halves, when it dies out.
    pub fn time_to_half(&self) -> Option<f64> {
        (self.growth < 0.0).then(|| std::f64::consts::LN_2 / -self.growth)
    }

    /// Seconds in which it doubles, when it grows.
    pub fn time_to_double(&self) -> Option<f64> {
        (self.growth > 0.0).then(|| std::f64::consts::LN_2 / self.growth)
    }
}

/// The motions of a trimmed flight and the matrices they come from: along
/// (forward speed, downward speed, pitch rate, pitch) and across (sideways
/// speed, roll rate, yaw rate, roll), in body axes.
#[derive(Clone, Debug, PartialEq)]
pub struct Modes {
    pub modes: Vec<Mode>,
    pub along: [[f64; 4]; 4],
    pub across: [[f64; 4]; 4],
}

/// The base state moved along one of a part's four states.
fn moved(trim: &Trim, along: bool, index: usize, by: f64) -> State {
    let mut state = trim.state(0.0);
    let pitch = trim.climb + trim.angle_of_attack;
    match (along, index) {
        (true, 0) => state.velocity[0] += by,
        (true, 1) => state.velocity[2] += by,
        (true, 2) => state.turn[1] += by,
        (true, _) => state.attitude = Quat::from_angles(0.0, pitch + by, 0.0),
        (false, 0) => state.velocity[1] += by,
        (false, 1) => state.turn[0] += by,
        (false, 2) => state.turn[2] += by,
        (false, _) => state.attitude = Quat::from_angles(by, pitch, 0.0),
    }
    state
}

/// The rates of a part's four states.
fn part(rate: &Rate, state: &State, trim: &Trim, along: bool) -> [f64; 4] {
    if along {
        [
            rate.velocity[0],
            rate.velocity[2],
            rate.turn[1],
            state.turn[1],
        ]
    } else {
        let pitch = trim.climb + trim.angle_of_attack;
        [
            rate.velocity[1],
            rate.turn[0],
            rate.turn[2],
            state.turn[0] + state.turn[2] * pitch.tan(),
        ]
    }
}

fn matrix(
    aircraft: &mut Aircraft,
    trim: &Trim,
    controls: &Controls,
    along: bool,
) -> Result<[[f64; 4]; 4], FlightError> {
    let wind = Wind::default();
    let base = trim.state(0.0);
    let base_flow = aircraft.flow(&base, &wind);
    aircraft.air.settle(&base_flow, controls);
    let memory = aircraft.air.memory();
    let lag = aircraft.air.memory_lag(&base_flow);
    // Steps in proportion to the flight: a speed, a rate over a second's
    // way, an angle.
    let steps = [1e-4 * trim.speed, 1e-4 * trim.speed, 1e-4, 1e-4];
    let mut a = [[0.0; 4]; 4];
    // I - B, B the forces' share that goes with the rates.
    let mut held = [0.0; 16];
    for j in 0..4 {
        held[j * 4 + j] = 1.0;
        let h = steps[j];
        let mut at = |by: f64| {
            let state = moved(trim, along, j, by);
            let flow = aircraft.flow(&state, &wind);
            aircraft.air.settle(&flow, controls);
            let rates = part(&aircraft.rate(&state, controls, &wind), &state, trim, along);
            (rates, aircraft.air.memory())
        };
        let (above, memory_above) = at(h);
        let (below, memory_below) = at(-h);
        for i in 0..4 {
            a[i][j] = (above[i] - below[i]) / (2.0 * h);
        }
        if memory.is_empty() {
            continue;
        }
        let mut behind = |sign: f64| {
            let late: Vec<f64> = (0..memory.len())
                .map(|k| {
                    let slope = (memory_above[k] - memory_below[k]) / (2.0 * h);
                    memory[k] - sign * h * lag[k] * slope
                })
                .collect();
            aircraft.air.set_memory(&late);
            // The tail answers the late downwash with a finite wing's
            // slope: the rest of the memory follows it.
            aircraft.air.catch_up(&base_flow, controls);
            part(&aircraft.rate(&base, controls, &wind), &base, trim, along)
        };
        let (late, early) = (behind(1.0), behind(-1.0));
        for i in 0..4 {
            held[i * 4 + j] -= (late[i] - early[i]) / (2.0 * h);
        }
    }
    aircraft.air.set_memory(&memory);
    if !memory.is_empty() {
        for j in 0..4 {
            let mut column: [f64; 4] = std::array::from_fn(|i| a[i][j]);
            if !solve(&mut held.clone(), &mut column) {
                return Err(not_found());
            }
            for i in 0..4 {
                a[i][j] = column[i];
            }
        }
    }
    Ok(a)
}

/// The motion in the six body directions of an eigenvector of a part's
/// matrix.
///
/// Its speeds `v` and rates `ω` swing with the root `λ`, so the small
/// turning is `δ = ω / λ`, and the way beside the steady flight, whose
/// velocity `V` turns with the body, `r = (v + δ × V) / λ`. Multiplied by
/// `λ²` nothing is divided, and a turn that neither grows nor straightens
/// (`λ = 0`) has a shape too: its way alone.
fn shape(vector: &[Complex; 4], root: Complex, velocity: [f64; 3], along: bool) -> [Complex; 6] {
    let zero = Complex::ZERO;
    let [a, b, c, _] = *vector;
    let (speeds, rates) = if along {
        ([a, zero, b], [zero, c, zero])
    } else {
        ([zero, a, zero], [b, zero, c])
    };
    let mut found = [zero; 6];
    for i in 0..3 {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        let turned = rates[j].scaled(velocity[k]) - rates[k].scaled(velocity[j]);
        found[i] = root * speeds[i] + turned;
        found[i + 3] = root * rates[i];
    }
    // By the largest turning, or by the largest way when it does not turn.
    let largest = |list: &[Complex]| {
        list.iter()
            .copied()
            .fold(zero, |most, z| if z.abs() > most.abs() { z } else { most })
    };
    let (way, turning) = (largest(&found[..3]), largest(&found[3..]));
    let unit = if turning.abs() > 1e-12 * way.abs() {
        turning
    } else {
        // What is left of the turning is rounding.
        found[3..].fill(zero);
        way
    };
    if unit.abs() == 0.0 {
        return found;
    }
    found.map(|z| z / unit)
}

fn not_found() -> FlightError {
    FlightError::Modes("the aircraft's motions could not be computed at this flight".to_owned())
}

/// The roots largest first, a pair as one.
fn motions(a: &[[f64; 4]; 4]) -> Result<Vec<Complex>, FlightError> {
    let mut roots: Vec<Complex> = eigenvalues4(a)
        .ok_or_else(not_found)?
        .into_iter()
        .filter(|r| r.im >= 0.0)
        .collect();
    roots.sort_by(|p, q| q.abs().total_cmp(&p.abs()));
    Ok(roots)
}

/// The motions about a trimmed flight; the air's memory is left at rest in
/// it.
pub fn find_modes(aircraft: &mut Aircraft, trim: &Trim) -> Result<Modes, FlightError> {
    let controls = trim.controls();
    let along = matrix(aircraft, trim, &controls, true)?;
    let across = matrix(aircraft, trim, &controls, false)?;
    let velocity = trim.state(0.0).velocity;
    let mode = |kind, root: &Complex, lengthwise: bool| {
        let matrix = if lengthwise { &along } else { &across };
        Mode {
            kind,
            growth: root.re,
            frequency: root.im,
            shape: shape(&eigenvector4(matrix, *root), *root, velocity, lengthwise),
        }
    };
    let mut modes = Vec::new();
    let mut before = 0;
    for root in &motions(&along)? {
        let pair = root.im > 0.0;
        // The two larger roots are the fast motion; a pair between two
        // single roots is the slow one of an unbalanced aircraft.
        let fast = if pair { before == 0 } else { before < 2 };
        modes.push(mode(
            if fast {
                ModeKind::FastPitching
            } else {
                ModeKind::SlowPitching
            },
            root,
            true,
        ));
        before += if pair { 2 } else { 1 };
    }
    let roots = motions(&across)?;
    let single = roots.iter().filter(|r| r.im == 0.0).count();
    let (mut singles, mut pairs) = (0, 0);
    for root in &roots {
        let kind = if root.im > 0.0 {
            pairs += 1;
            if pairs == 1 {
                ModeKind::SideSwing
            } else {
                ModeKind::Spiral
            }
        } else {
            singles += 1;
            match singles {
                1 => ModeKind::RollDamping,
                n if n == single => ModeKind::Spiral,
                _ => ModeKind::SideSwing,
            }
        };
        modes.push(mode(kind, root, false));
    }
    Ok(Modes {
        modes,
        along,
        across,
    })
}
