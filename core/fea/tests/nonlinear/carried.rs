// SPDX-License-Identifier: MIT
//! Moments and loads at a point on a part that turns far: a cantilever
//! under an end moment bends to the circle `φ = M L / E I`, the moment whole
//! at the wall; a post with its load on a rigid arm above it buckles at
//! `k L tan k L = L / a`, `P = k² E I` (Timoshenko and Gere, "Theory of
//! Elastic Stability", chapter 2: the load goes with the arm), far below
//! Euler's load.

use crate::common::{E, close, direct, load, node_at, problem, support};
use crate::support::block;

use mitcad_fea::{Axis, Control, LoadKind, NonlinearSettings, SupportKind, solve_nonlinear};

const LENGTH: f64 = 100.0;
const SIDE: f64 = 4.0;

/// `E I` of the square bar.
fn bending() -> f64 {
    E * SIDE.powi(4) / 12.0
}

/// `M L / E I = 1`: the end turns by one radian (57.3°).
#[test]
fn an_end_moment_bends_a_bar_to_a_circle() {
    let mut setup = problem(block([LENGTH, SIDE, SIDE], [20, 1, 2]), "Bar");
    setup.supports = vec![support("Wall", &[0], SupportKind::Fixed)];
    let moment = bending() / LENGTH;
    setup.loads = vec![load(
        "Moment",
        LoadKind::Moment {
            faces: vec![1],
            axis: Axis {
                origin: [0.0; 3],
                direction: [0.0, 1.0, 0.0],
            },
            moment,
        },
    )];
    let settings = NonlinearSettings {
        steps: 5,
        ..NonlinearSettings::default()
    };
    let solution =
        solve_nonlinear(&setup, &[], &settings, &direct(), &Control::none()).expect("solves");
    assert!(
        solution.summary.stopped.is_none(),
        "{:?}",
        solution.summary.stopped
    );
    let last = solution.steps.cases.last().expect("a step");
    let mesh = &setup.mesh;
    let moved = |z: f64| {
        let node = node_at(mesh, [LENGTH, 0.5 * SIDE, z]);
        let (p, u) = (mesh.nodes[node], last.displacement[node]);
        [p[0] + u[0], p[2] + u[2]]
    };
    let (top, bottom) = (moved(SIDE), moved(0.0));
    let turn = (top[0] - bottom[0]).atan2(top[1] - bottom[1]);
    assert!(close(turn, 1.0, 0.015), "turned {turn} rad, right 1 rad");
    // The deflection of the circle's end: L (1 − cos 1).
    let centre = node_at(mesh, [LENGTH, 0.5 * SIDE, 0.5 * SIDE]);
    let down = -last.displacement[centre][2];
    assert!(
        close(down, LENGTH * (1.0 - 1f64.cos()), 0.015),
        "deflection {down} mm"
    );
    // The wall holds the whole moment; a couple has no force.
    let wall = &last.reactions[0];
    assert!(close(wall.moment[1], -moment, 1e-4), "{:?}", wall.moment);
    assert!(
        wall.force.iter().all(|f| f.abs() < 1e-5 * moment / LENGTH),
        "{:?}",
        wall.force
    );
}

/// The load `a` = L / 2 above the post's end: `k L tan k L = 2`, so the
/// post carries 1.160 E I / L², where a load on the end itself carries
/// Euler's π² / 4 = 2.467. Pushed with 0.7 times Euler's load it stops at
/// 67.2 % of it.
#[test]
fn a_post_with_its_load_on_an_arm_buckles_early() {
    let mut setup = problem(block([LENGTH, SIDE, SIDE], [16, 1, 1]), "Post");
    setup.supports = vec![support("Foot", &[0], SupportKind::Fixed)];
    let euler = std::f64::consts::PI.powi(2) / 4.0;
    let push = 0.7 * euler * bending() / (LENGTH * LENGTH);
    setup.loads = vec![load(
        "Mass above",
        LoadKind::Remote {
            faces: vec![1],
            point: [1.5 * LENGTH, 0.5 * SIDE, 0.5 * SIDE],
            force: [-push, 0.0, 0.0],
            moment: [0.0; 3],
        },
    )];
    let solution = solve_nonlinear(
        &setup,
        &[],
        &NonlinearSettings::default(),
        &direct(),
        &Control::none(),
    )
    .expect("the steps before the buckling are kept");
    assert!(solution.summary.stopped.is_some(), "it carried the load");
    let (mut low, mut high) = (0.0f64, 1.5f64);
    for _ in 0..60 {
        let middle = 0.5 * (low + high);
        if middle * middle.tan() < 2.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    let expected = low * low / (0.7 * euler);
    let reached = *solution.summary.factors.last().expect("a step");
    assert!(
        close(reached, expected, 0.02),
        "carried {reached} of the load, right {expected}"
    );
}
