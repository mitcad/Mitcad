// SPDX-License-Identifier: MIT
//! A cantilever with a large tip rotation against the elastica
//! (mitcad#1335 section 16, phase 5): a slender steel beam (length 50
//! times its depth) clamped at one end, a dead force at the other of
//! P L² / E I = 2, which turns the tip by about 45°. The reference is the
//! inextensible elastica, `E I θ'' = −P cos θ` with `θ(0) = 0` and
//! `θ'(L) = 0`, integrated in the test (Runge–Kutta, shooting on the
//! curvature at the clamp). Every load step's tip deflection is compared,
//! the full load's deflection and rotation within 1 % (shear and the
//! strain's own nonlinearity are below 0.1 % at this slenderness), and a
//! coarser mesh's error is larger (the convergence test).

use crate::common::{E, close, direct, load, node_at, problem, support};
use crate::support::block;

use mitcad_fea::{
    Control, LoadKind, Mesh, NonlinearSettings, NonlinearSolution, SupportKind, Target,
    solve_nonlinear,
};

pub const LENGTH: f64 = 100.0;
pub const SIDE: f64 = 2.0;
pub const ALPHA: f64 = 2.0;

/// The elastica of a cantilever of unit length under a dead tip force
/// with `P L² / E I = alpha`: the tip's horizontal shortening, its
/// deflection (both over the length) and its rotation (radians).
pub fn elastica(alpha: f64) -> (f64, f64, f64) {
    let shoot = |curvature: f64| {
        let steps = 4000;
        let h = 1.0 / steps as f64;
        // θ, θ', x, y along the beam.
        let f = |y: [f64; 4]| [y[1], -alpha * y[0].cos(), y[0].cos(), y[0].sin()];
        let along = |y: [f64; 4], k: [f64; 4], t: f64| {
            [
                y[0] + t * k[0],
                y[1] + t * k[1],
                y[2] + t * k[2],
                y[3] + t * k[3],
            ]
        };
        let mut y = [0.0, curvature, 0.0, 0.0];
        for _ in 0..steps {
            let k1 = f(y);
            let k2 = f(along(y, k1, 0.5 * h));
            let k3 = f(along(y, k2, 0.5 * h));
            let k4 = f(along(y, k3, h));
            for i in 0..4 {
                y[i] += h / 6.0 * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]);
            }
        }
        y
    };
    // θ'(L) grows with the curvature at the clamp: below 0 at 0, above it
    // at alpha (the moment there is at most P L).
    let (mut low, mut high) = (0.0, alpha);
    for _ in 0..80 {
        let middle = 0.5 * (low + high);
        if shoot(middle)[1] > 0.0 {
            high = middle;
        } else {
            low = middle;
        }
    }
    let y = shoot(0.5 * (low + high));
    (1.0 - y[2], y[3], y[0])
}

/// The tip force for `alpha`.
pub fn tip_force(alpha: f64) -> f64 {
    let inertia = SIDE.powi(4) / 12.0;
    alpha * E * inertia / (LENGTH * LENGTH)
}

/// The cantilever of `nx` cells along and two across each way, solved
/// with large displacements in `settings`.
pub fn cantilever(nx: usize, settings: &NonlinearSettings) -> (Mesh, NonlinearSolution) {
    let mut setup = problem(block([LENGTH, SIDE, SIDE], [nx, 2, 2]), "Beam");
    setup.supports = vec![support("Wall", &[0], SupportKind::Fixed)];
    setup.loads = vec![load(
        "Tip",
        LoadKind::Force {
            target: Target::Faces(vec![1]),
            force: [0.0, 0.0, -tip_force(ALPHA)],
        },
    )];
    let solution = solve_nonlinear(&setup, &[], settings, &direct(), &Control::none())
        .expect("the cantilever solves");
    (setup.mesh, solution)
}

/// The tip's shortening and deflection (at the end face's centre) and its
/// rotation (of the end face's vertical centre line).
pub fn tip(mesh: &Mesh, u: &[[f64; 3]]) -> (f64, f64, f64) {
    let centre = node_at(mesh, [LENGTH, 0.5 * SIDE, 0.5 * SIDE]);
    let top = node_at(mesh, [LENGTH, 0.5 * SIDE, SIDE]);
    let bottom = node_at(mesh, [LENGTH, 0.5 * SIDE, 0.0]);
    let moved = |node: usize| {
        let p = mesh.nodes[node];
        [p[0] + u[node][0], p[1] + u[node][1], p[2] + u[node][2]]
    };
    let (a, b) = (moved(top), moved(bottom));
    let rotation = (a[0] - b[0]).atan2(a[2] - b[2]);
    (-u[centre][0], -u[centre][2], rotation)
}

fn settings() -> NonlinearSettings {
    NonlinearSettings {
        large_displacements: true,
        steps: 8,
        ..NonlinearSettings::default()
    }
}

/// The reference itself: the small-load limit (α / 3) and the tabulated
/// deflection at α = 1 (0.3017 of the length).
#[test]
fn elastica_reference_is_right() {
    let (_, small, _) = elastica(1e-3);
    assert!(close(small, 1e-3 / 3.0, 1e-3), "{small}");
    let (_, unit, _) = elastica(1.0);
    assert!((unit - 0.3017).abs() < 1e-3, "{unit}");
}

#[test]
fn cantilever_with_a_large_tip_rotation() {
    let (mesh, fine) = cantilever(50, &settings());
    assert!(fine.summary.stopped.is_none(), "{:?}", fine.summary.stopped);
    // Every step on the elastica's load–deflection curve.
    for (case, factor) in fine.steps.cases.iter().zip(&fine.summary.factors) {
        let (_, deflection, _) = tip(&mesh, &case.displacement);
        let (_, expected, _) = elastica(ALPHA * factor);
        assert!(
            close(deflection, expected * LENGTH, 0.01),
            "factor {factor}: deflection {deflection} mm, elastica {} mm",
            expected * LENGTH
        );
    }
    let last = fine.steps.cases.last().expect("a step");
    let (shortening, deflection, rotation) = tip(&mesh, &last.displacement);
    let (short, down, turn) = elastica(ALPHA);
    // Far from the linear theory's α / 3 and π / 4 tip rotation's order.
    assert!(down < 0.8 * ALPHA / 3.0 && turn > 0.6, "{down} {turn}");
    assert!(
        close(deflection, down * LENGTH, 0.01),
        "deflection {deflection} mm, elastica {} mm",
        down * LENGTH
    );
    assert!(
        close(rotation, turn, 0.01),
        "rotation {rotation} rad, elastica {turn} rad"
    );
    assert!(
        close(shortening, short * LENGTH, 0.02),
        "shortening {shortening} mm, elastica {} mm",
        short * LENGTH
    );
    // The wall holds the dead force.
    let wall = &last.reactions[0];
    assert!(
        close(wall.force[2], tip_force(ALPHA), 1e-5),
        "{:?}",
        wall.force
    );
    // The convergence test: a coarser mesh is further off.
    let (coarse_mesh, coarse) = cantilever(12, &settings());
    let (_, coarse_deflection, _) = tip(
        &coarse_mesh,
        &coarse.steps.cases.last().expect("a step").displacement,
    );
    let fine_error = (deflection - down * LENGTH).abs();
    let coarse_error = (coarse_deflection - down * LENGTH).abs();
    assert!(
        fine_error < coarse_error,
        "deflection errors {coarse_error} mm (coarse), {fine_error} mm (fine)"
    );
}
