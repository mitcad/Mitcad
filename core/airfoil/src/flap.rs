// SPDX-License-Identifier: MIT
//! What a plain control surface (an elevator, aileron or rudder: the rear
//! part of a section turned about a hinge) does to its section.
//!
//! Thin airfoil theory on the bent camber line gives the change of the
//! angle without lift and of the moment for a flap of any chord (Glauert,
//! "Theoretical Relationships for an Aerofoil with Hinged Flap", ARC R&M
//! 1095, 1927): behind a hinge at three quarters of the chord 0.609 of
//! turning the whole section. How much of that a real flap reaches, how it
//! moves the highest lift, and its drag, are taken from Abbott and
//! Greenberg, "Tests in the Variable-Density Wind Tunnel of the N.A.C.A.
//! 23012 Airfoil with Plain and Split Flaps", NACA Report 661 (1938), table
//! I: a plain flap of a fifth of the chord, its gap closed, at an effective
//! Reynolds number of 8.4 million. An open gap and a small Reynolds number
//! make a real one weaker.

use std::f64::consts::PI;

/// The largest deflection the data covers (radians).
pub const LARGEST: f64 = 60.0 * PI / 180.0;
/// The chord of the measured flap, in chords.
const MEASURED_CHORD: f64 = 0.2;
/// The deflections of the tables below (degrees).
const DEGREES: [f64; 6] = [0.0, 10.0, 20.0, 30.0, 45.0, 60.0];
/// The change of the angle without lift over the theory's.
const LIFT_SHARE: [f64; 6] = [0.87, 0.87, 0.85, 0.67, 0.58, 0.51];
/// The change of the moment over the theory's.
const MOMENT_SHARE: [f64; 6] = [0.73, 0.73, 0.64, 0.54, 0.48, 0.41];
/// The drag added to the section's lowest.
const DRAG: [f64; 6] = [0.0, 0.0015, 0.0062, 0.028, 0.063, 0.103];

/// How much of a flap's lift at a fixed angle the highest lift gains when
/// the flap turns toward the side the section lifts to.
pub const GAIN: f64 = 0.4;
/// How much of it the highest lift loses when the flap turns away.
pub const LOSS: f64 = 0.8;
/// The largest share of the highest lift it loses. The loss follows the
/// flap's lift only to about 20°: with the flap up by 30, 45 and 60° the
/// report's section keeps 0.88, 0.90 and 0.88 of its 1.74, and with it down
/// by as much its lower side (the inverted airfoil's rows) 0.72, 0.70 and
/// 0.71 of its 1.26.
pub const MOST_LOST: f64 = 0.5;

fn between(table: &[f64; 6], deflection: f64) -> f64 {
    let degrees = deflection.abs().to_degrees().min(DEGREES[5]);
    let i = DEGREES.partition_point(|&d| d < degrees).clamp(1, 5);
    let t = (degrees - DEGREES[i - 1]) / (DEGREES[i] - DEGREES[i - 1]);
    table[i - 1] + t * (table[i] - table[i - 1])
}

/// The place of the hinge as the angle of thin airfoil theory.
fn theta(hinge: f64) -> f64 {
    (1.0 - 2.0 * hinge.clamp(0.0, 1.0)).acos()
}

/// Thin airfoil theory's change of the angle of attack that is worth one
/// radian of a flap behind `hinge` (in chords from the leading edge).
pub fn effect(hinge: f64) -> f64 {
    let theta = theta(hinge);
    1.0 - (theta - theta.sin()) / PI
}

/// Thin airfoil theory's change of the moment about the quarter chord for
/// one radian of a flap behind `hinge`: nose down for a trailing edge
/// turned down.
pub fn moment_effect(hinge: f64) -> f64 {
    let theta = theta(hinge);
    -0.5 * theta.sin() * (1.0 - theta.cos())
}

/// The angle of attack (radians) a deflection is worth.
pub fn worth(hinge: f64, deflection: f64) -> f64 {
    effect(hinge) * between(&LIFT_SHARE, deflection) * deflection.clamp(-LARGEST, LARGEST)
}

/// The moment coefficient a deflection adds, nose up positive.
pub fn moment(hinge: f64, deflection: f64) -> f64 {
    moment_effect(hinge) * between(&MOMENT_SHARE, deflection) * deflection.clamp(-LARGEST, LARGEST)
}

/// The drag coefficient a deflection adds, in proportion to the flap's
/// chord.
pub fn drag(hinge: f64, deflection: f64) -> f64 {
    between(&DRAG, deflection) * (1.0 - hinge).clamp(0.0, 1.0) / MEASURED_CHORD
}
