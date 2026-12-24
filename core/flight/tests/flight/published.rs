// SPDX-License-Identifier: MIT
//! Two aircraft whose derivatives and motions are published: the roots, and
//! the simulated motion against them.

use mitcad_flight::find_trim;
use mitcad_flight::linear::{Derivatives, LinearModel};
use mitcad_flight::trim::TrimWanted;
use mitcad_flight::{
    Aircraft, Complex, Controls, FlightSession, Mass, Mode, ModeKind, Trim, Wind, find_modes,
};

use crate::support::{AIR, near, swing};

fn level(speed: f64) -> Trim {
    Trim {
        speed,
        angle_of_attack: 0.0,
        climb: 0.0,
        elevator: 0.0,
        throttle: 0.0,
        neutral_point_behind: 0.0,
        stalled: 0.0,
    }
}

/// The transport aircraft at 40,000 ft and Mach 0.8 of Etkin and Reid,
/// Dynamics of Flight, 3rd ed. (1996), sections 6.2 and 6.7: weight
/// 2.83176 MN, derivatives in SI units.
fn transport() -> Aircraft {
    let weight = 2.83176e6;
    let gravity = 9.81;
    let mass = weight / gravity;
    let derivatives = Derivatives {
        x_u: -1.982e3,
        x_w: 4.025e3,
        x_q: 0.0,
        z_u: -2.595e4,
        z_w: -9.030e4,
        z_q: -4.524e5,
        z_w_rate: 1.909e3,
        m_u: 1.593e4,
        m_w: -1.563e5,
        m_q: -1.521e7,
        m_w_rate: -1.702e4,
        y_v: -1.610e4,
        y_p: 0.0,
        y_r: 0.0,
        l_v: -3.062e5,
        l_p: -1.076e7,
        l_r: 9.925e6,
        n_v: 2.131e5,
        n_p: -1.330e6,
        n_r: -8.934e6,
    };
    let (ix, iy, iz, izx) = (0.247e8, 0.449e8, 0.673e8, -0.212e7);
    let inertia = [[ix, 0.0, -izx], [0.0, iy, 0.0], [-izx, 0.0, iz]];
    let air = LinearModel {
        derivatives,
        speed: 235.9,
        weight,
        mass,
    };
    let mut aircraft = Aircraft::new(Mass::new(mass, inertia).expect("mass"), Box::new(air), AIR);
    aircraft.gravity = gravity;
    aircraft
}

/// The four-seat general aviation aeroplane of Nelson, Flight Stability and
/// Automatic Control, 2nd ed. (1998), at 176 ft/s at sea level: 2,750 lb,
/// coefficients from its appendix, turned into SI derivatives here.
fn four_seat() -> (Aircraft, f64) {
    let foot = 0.3048;
    let pound = 4.448_221_615_260_5;
    let slug_foot2 = 1.355_817_948_331_4;
    let (weight, speed) = (2750.0 * pound, 176.0 * foot);
    let gravity = 32.2 * foot;
    let mass = weight / gravity;
    let density = 0.002_377 * 515.378_818_393_2;
    let area = 184.0 * foot * foot;
    let (span, chord) = (33.4 * foot, 5.7 * foot);
    let pressure = 0.5 * density * speed * speed * area;
    // Per m/s, and per rad/s with half a chord's or span's way.
    let (per_u, pitch, side) = (pressure / speed, 0.5 * chord / speed, 0.5 * span / speed);
    let (cl0, cd0, cl_a, cd_a) = (0.41, 0.05, 4.44, 0.33);
    let (cm_a, cm_rate, cm_q) = (-0.683, -4.36, -9.96);
    let derivatives = Derivatives {
        x_u: -2.0 * cd0 * per_u,
        x_w: (cl0 - cd_a) * per_u,
        z_u: -2.0 * cl0 * per_u,
        z_w: -(cl_a + cd0) * per_u,
        m_w: cm_a * per_u * chord,
        m_w_rate: cm_rate * pitch * per_u * chord,
        m_q: cm_q * pitch * pressure * chord,
        y_v: -0.564 * per_u,
        l_v: -0.074 * per_u * span,
        n_v: 0.071 * per_u * span,
        l_p: -0.410 * side * pressure * span,
        n_p: -0.0575 * side * pressure * span,
        l_r: 0.107 * side * pressure * span,
        n_r: -0.125 * side * pressure * span,
        ..Derivatives::default()
    };
    let inertia = [
        [1048.0 * slug_foot2, 0.0, 0.0],
        [0.0, 3000.0 * slug_foot2, 0.0],
        [0.0, 0.0, 3530.0 * slug_foot2],
    ];
    let air = LinearModel {
        derivatives,
        speed,
        weight,
        mass,
    };
    let mut aircraft = Aircraft::new(Mass::new(mass, inertia).expect("mass"), Box::new(air), AIR);
    aircraft.gravity = gravity;
    (aircraft, speed)
}

fn mode(modes: &[Mode], kind: ModeKind) -> Mode {
    *modes
        .iter()
        .find(|m| m.kind == kind)
        .unwrap_or_else(|| panic!("no {kind:?} in {modes:?}"))
}

fn root(modes: &[Mode], kind: ModeKind, growth: f64, frequency: f64, within: f64) {
    let m = mode(modes, kind);
    near(m.growth, growth, within, "growth");
    near(m.frequency, frequency, within, "frequency");
}

/// Etkin and Reid (6.2,3): -0.003289 ± 0.06723i (93.4 s) and -0.3719 ±
/// 0.8875i (7.08 s); across: -0.0073, -0.5625, -0.0330 ± 0.9465i (6.64 s).
#[test]
fn the_transports_motions_are_the_published_ones() {
    let found = find_modes(&mut transport(), &level(235.9)).expect("modes");
    let m = &found.modes;
    root(m, ModeKind::SlowPitching, -0.003289, 0.06723, 6e-5);
    root(m, ModeKind::FastPitching, -0.3719, 0.8875, 1e-3);
    root(m, ModeKind::Spiral, -0.0073, 0.0, 6e-5);
    root(m, ModeKind::RollDamping, -0.5625, 0.0, 1e-3);
    root(m, ModeKind::SideSwing, -0.0330, 0.9465, 1e-3);
    let slow = mode(m, ModeKind::SlowPitching);
    near(slow.period().expect("a period"), 93.5, 0.2, "period");
    near(slow.time_to_half().expect("dies out"), 211.0, 1.0, "half");
}

/// A shape's way and turning by its length and phase (degrees).
fn swings(found: Complex, length: f64, degrees: f64, what: &str) {
    near(found.abs() / length, 1.0, 1e-3, what);
    let off = (found.phase().to_degrees() - degrees + 180.0).rem_euclid(360.0) - 180.0;
    near(off, 0.0, 0.1, what);
}

/// Etkin and Reid's eigenvectors of the transport's motions along its path,
/// by the pitch: the slow one's speed 0.62 at 92.4° and angle of attack
/// 0.036 at 82.8°, the fast one's 0.029 at 57.4° and 1.08 at 19.2°; more
/// digits, the ways and the motions across from a separate calculation with
/// the same derivatives.
#[test]
fn the_transports_shapes_are_the_published_ones() {
    let speed = 235.9;
    let found = find_modes(&mut transport(), &level(speed)).expect("modes");
    let shape = |kind| {
        let m = mode(&found.modes, kind);
        (
            Complex {
                re: m.growth,
                im: m.frequency,
            },
            m.shape,
        )
    };
    for (kind, forward, attack) in [
        (ModeKind::SlowPitching, (0.61705, 92.36), (0.035916, 82.78)),
        (ModeKind::FastPitching, (0.028993, 57.38), (1.0803, 19.20)),
    ] {
        let (root, s) = shape(kind);
        swings(s[4], 1.0, 0.0, "pitch");
        // The speeds beside the steady flight are the way's rates without
        // what the turned flight gives.
        let u = (root * s[0]).scaled(1.0 / speed);
        let w = (root * s[2] + s[4].scaled(speed)).scaled(1.0 / speed);
        swings(u, forward.0, forward.1, "forward speed");
        swings(w, attack.0, attack.1, "angle of attack");
        assert!([s[1], s[3], s[5]].iter().all(|z| z.abs() < 1e-9));
    }
    let (_, slow) = shape(ModeKind::SlowPitching);
    swings(slow[0], 2163.4, -0.44, "the slow motion's way forward");
    swings(slow[2], 3492.5, 85.15, "the slow motion's way down");
    let (_, swing) = shape(ModeKind::SideSwing);
    swings(swing[1], 7.069, -165.40, "the swing's way to the side");
    swings(swing[3], 1.0, 0.0, "the swing's roll");
    swings(swing[5], 0.30758, 155.68, "the swing's yaw");
    let (_, roll) = shape(ModeKind::RollDamping);
    swings(roll[3], 1.0, 0.0, "the roll");
    swings(roll[5], 0.056061, 180.0, "the roll's yaw");
    let (_, spiral) = shape(ModeKind::Spiral);
    swings(spiral[5], 1.0, 0.0, "the slow turn's yaw");
    swings(spiral[3], 0.17599, 180.0, "the slow turn's roll");
}

/// A shape is an eigenvector of the matrix its root comes from: put back
/// into the matrix' states it is only made longer and turned by the root.
#[test]
fn the_shapes_are_the_eigenvectors() {
    let (four, speed) = four_seat();
    // Nose up, so that the body's axes are neither the path's nor level.
    let raised = Trim {
        angle_of_attack: 0.05,
        climb: -0.02,
        ..level(speed)
    };
    for (mut aircraft, trim) in [
        (transport(), level(235.9)),
        (four, level(speed)),
        (four_seat().0, raised),
    ] {
        let found = find_modes(&mut aircraft, &trim).expect("modes");
        let velocity = trim.state(0.0).velocity;
        let pitch = trim.climb + trim.angle_of_attack;
        for m in &found.modes {
            let root = Complex {
                re: m.growth,
                im: m.frequency,
            };
            let along = matches!(m.kind, ModeKind::FastPitching | ModeKind::SlowPitching);
            let [x, y, z, roll, nose, yaw] = m.shape;
            // v = λ r − δ × V, ω = λ δ.
            let state = if along {
                [
                    root * x - nose.scaled(velocity[2]),
                    root * z + nose.scaled(velocity[0]),
                    root * nose,
                    nose,
                ]
            } else {
                let turned = yaw.scaled(velocity[0]) - roll.scaled(velocity[2]);
                [
                    root * y - turned,
                    root * roll,
                    root * yaw,
                    roll + yaw.scaled(pitch.tan()),
                ]
            };
            let matrix = if along { &found.along } else { &found.across };
            for (row, own) in matrix.iter().zip(state) {
                let sum = row
                    .iter()
                    .zip(state)
                    .fold(Complex::ZERO, |sum, (a, s)| sum + s.scaled(*a));
                let parts: f64 = row
                    .iter()
                    .zip(state)
                    .map(|(a, s)| (a * s.abs()).abs())
                    .sum();
                let off = (sum - root * own).abs();
                assert!(
                    off < 1e-6 * parts.max(1e-9),
                    "{:?}: {off} of {parts}",
                    m.kind
                );
            }
        }
    }
}

/// Nelson's aeroplane: a published course example of the same data gives
/// -2.508 ± 2.577i and -0.01715 ± 0.2135i; the values here are recomputed
/// from the coefficients without the lift's derivatives to the rates.
#[test]
fn the_four_seat_aeroplanes_motions_are_the_published_ones() {
    let (mut aircraft, speed) = four_seat();
    let found = find_modes(&mut aircraft, &level(speed)).expect("modes");
    let m = &found.modes;
    root(m, ModeKind::FastPitching, -2.509, 2.592, 0.01);
    root(m, ModeKind::SlowPitching, -0.0171, 0.2129, 5e-4);
    root(m, ModeKind::Spiral, -0.0082, 0.0, 5e-4);
    root(m, ModeKind::RollDamping, -8.43, 0.0, 0.02);
    root(m, ModeKind::SideSwing, -0.487, 2.347, 0.005);
}

/// The whole simulation from a small disturbance swings and dies out as the
/// roots say, within 2 %.
#[test]
fn the_simulated_motions_agree_with_the_roots() {
    let (four, four_speed) = four_seat();
    let cases: [(Aircraft, f64, ModeKind, f64); 4] = [
        (transport(), 235.9, ModeKind::SlowPitching, 450.0),
        (transport(), 235.9, ModeKind::SideSwing, 45.0),
        (four_seat().0, four_speed, ModeKind::SlowPitching, 120.0),
        (four, four_speed, ModeKind::SideSwing, 9.0),
    ];
    for (mut aircraft, speed, kind, seconds) in cases {
        let trim = level(speed);
        let wanted = mode(
            &find_modes(&mut aircraft, &trim).expect("modes").modes,
            kind,
        );
        let mut state = trim.state(1000.0);
        let along = kind == ModeKind::SlowPitching;
        if along {
            state.velocity[0] += 1e-3 * speed;
        } else {
            state.velocity[1] += 1e-3 * speed;
        }
        let mut flight =
            FlightSession::from_state(aircraft, Wind::default(), state, Controls::default());
        // The fast motions have died out after the first swing.
        let after = std::f64::consts::TAU / wanted.frequency;
        let mut samples = Vec::new();
        while flight.time() < seconds {
            flight.step(Controls::default());
            let s = flight.now();
            if s.time > after {
                // The climb and the roll rate swing about zero.
                let value = if along { s.climb_rate } else { s.state.turn[0] };
                samples.push((s.time, value));
            }
        }
        let (growth, frequency) = swing(&samples);
        println!("{kind:?}: {growth} {frequency}, {wanted:?}");
        near(frequency / wanted.frequency, 1.0, 0.02, "frequency");
        near(growth / wanted.growth, 1.0, 0.02, "growth");
    }
}

/// A model without a stall or an elevator is refused in words.
#[test]
fn the_linear_model_has_no_elevator_to_trim() {
    let wanted = TrimWanted::AtSpeed {
        speed: 230.0,
        throttle: 0.0,
    };
    let refused = find_trim(&mut transport(), wanted).expect_err("no elevator");
    assert!(refused.to_string().contains("no elevator"), "{refused}");
}
