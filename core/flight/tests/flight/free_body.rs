// SPDX-License-Identifier: MIT
//! The equations and the step against closed solutions.

use mitcad_flight::air::{AirModel, Controls, Flow, Load};
use mitcad_flight::body::{Mat3, mat_vec, rate, step};
use mitcad_flight::{Aircraft, Mass, Quat, State, Wind};
use mitcad_vec3::{Vec3, cross, dot, norm, scale};

use crate::support::{AIR, near, rises};

const DT: f64 = 1.0 / 480.0;

fn diagonal(a: f64, b: f64, c: f64) -> Mat3 {
    [[a, 0.0, 0.0], [0.0, b, 0.0], [0.0, 0.0, c]]
}

fn spinning(turn: Vec3) -> State {
    State {
        position: [0.0; 3],
        attitude: Quat::from_angles(0.3, -0.2, 1.0),
        velocity: [0.0; 3],
        turn,
    }
}

fn free(state: &State, mass: &Mass) -> State {
    step(state, DT, |s| {
        rate(s, mass, &Load::default(), 0.0, [0.0; 3])
    })
}

/// A brick thrown about its middle axis tumbles; its energy and its angular
/// momentum in the ground's axes stay (Euler's equations).
#[test]
fn a_tumbling_brick_keeps_energy_and_momentum() {
    // 0.2 × 0.1 × 0.05 m, 2 kg, turned out of its own axes so that the
    // products of inertia take part.
    let own = [0.1_f64, 0.2, 0.05].map(|v| v * v);
    let [a, b, c] = [own[1] + own[2], own[0] + own[2], own[0] + own[1]].map(|v| v * 2.0 / 12.0);
    let (sin, cos) = 0.4_f64.sin_cos();
    let inertia = [
        [a * cos * cos + c * sin * sin, 0.0, (c - a) * sin * cos],
        [0.0, b, 0.0],
        [(c - a) * sin * cos, 0.0, a * sin * sin + c * cos * cos],
    ];
    let mass = Mass::new(2.0, inertia).expect("a brick");
    let energy = |s: &State| 0.5 * dot(s.turn, mat_vec(&inertia, s.turn));
    let momentum = |s: &State| s.attitude.to_ground(mat_vec(&inertia, s.turn));
    let mut state = spinning([2.0, 0.02, 0.5]);
    let (e0, h0) = (energy(&state), momentum(&state));
    for _ in 0..4800 {
        state = free(&state, &mass);
    }
    assert!((energy(&state) / e0 - 1.0).abs() < 1e-9);
    let h = momentum(&state);
    for i in 0..3 {
        near(h[i] / norm(h0), h0[i] / norm(h0), 1e-9, "momentum");
    }
}

/// A wing of constant lift coefficient without drag: the lift carries the
/// weight at 10 m/s.
struct Lift {
    weight: f64,
}

impl AirModel for Lift {
    fn load(&self, flow: &Flow, _: &Controls) -> Load {
        let speed = norm(flow.velocity);
        Load {
            force: scale(
                cross([0.0, 1.0, 0.0], flow.velocity),
                self.weight * speed / 100.0,
            ),
            moment: [0.0; 3],
        }
    }
}

/// The slow pitching motion without drag (Lanchester's phugoid): for small
/// swings `T = π √2 V / g` (Etkin and Reid, Dynamics of Flight, sec. 6.3);
/// larger ones from the closed first integral `(V/V₀) cos γ - (V/V₀)³ / 3`,
/// whose periods were integrated for this test.
#[test]
fn the_drag_free_slow_motion_has_its_closed_period() {
    for (faster, want, within) in [
        (0.001, 4.5305, 2e-4),
        (0.1, 4.5324, 2e-4),
        (0.3, 4.5492, 2e-4),
    ] {
        let mass = Mass::new(0.6, diagonal(0.05, 0.03, 0.07)).expect("a glider");
        let weight = 0.6 * mitcad_flight::aircraft::GRAVITY;
        let mut aircraft = Aircraft::new(mass, Box::new(Lift { weight }), AIR);
        let mut state = State {
            position: [0.0, 0.0, -100.0],
            attitude: Quat::LEVEL,
            velocity: [10.0 * (1.0 + faster), 0.0, 0.0],
            turn: [0.0; 3],
        };
        let kept = |s: &State| {
            let v = norm(s.velocity) / 10.0;
            s.velocity[0] / 10.0 - v.powi(3) / 3.0
        };
        let first = kept(&state);
        let still = Wind::default();
        let mut samples = Vec::new();
        for k in 0..6600 {
            samples.push((k as f64 * DT, state.velocity[2]));
            state = aircraft.step(&state, &Controls::default(), &still, DT);
            assert!((kept(&state) - first).abs() < 1e-8);
        }
        let times = rises(&samples);
        near(times[1] - times[0], want, within, "period");
    }
}

/// The wind by the height, from where it blows.
#[test]
fn the_wind_grows_with_the_height() {
    let wind = Wind {
        speed: 4.0,
        from: 0.0,
    };
    let at = |h: f64| wind.at(h);
    near(at(2.0)[0], -4.0, 1e-12, "a head wind at 2 m");
    near(
        at(20.0)[0],
        -4.0 * 10.0_f64.powf(1.0 / 7.0),
        1e-12,
        "at 20 m",
    );
    let right = Wind {
        from: std::f64::consts::FRAC_PI_2,
        ..wind
    };
    near(right.at(2.0)[1], -4.0, 1e-12, "from the right to the left");
}

#[test]
fn the_angles_of_an_attitude_come_back() {
    let angles = [0.4, -0.7, 2.1];
    let q = Quat::from_angles(angles[0], angles[1], angles[2]);
    for (got, want) in q.angles().iter().zip(angles) {
        near(*got, want, 1e-12, "angle");
    }
    // Pitched up by 90° the nose points up.
    let up = Quat::from_angles(0.0, std::f64::consts::FRAC_PI_2, 0.0).to_ground([1.0, 0.0, 0.0]);
    near(up[2], -1.0, 1e-12, "nose");
}
