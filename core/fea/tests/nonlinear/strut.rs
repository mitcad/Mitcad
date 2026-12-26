// SPDX-License-Identifier: MIT
//! A leaning strut pressed far past yield by a material that hardens little
//! (mitcad#6794, GitHub mitcad/Mitcad#1947): a strut of the reported
//! lattice, 2.4 mm thick and leaning at 45°, held at its foot, its top pressed
//! down and free to go sideways, along points of the reported stress–strain
//! curve (47.6 MPa at yield, then a slope of about 30 MPa, 1/2600 of Young's
//! modulus). A hinge yields through in the first load step. Whole Newton steps
//! go back and forth past the points that are elastic again: without a line
//! search two of these three load steps were halved. With it each is taken
//! whole, to the state small steps reach.

use crate::common::{GLOBAL, close, direct, problem, support};
use crate::support::{MidNodes, mapped};

use mitcad_fea::{
    Control, Hardening, Material, NonlinearSettings, NonlinearSolution, StaticProblem, SupportKind,
    solve_nonlinear,
};

/// The strut's thickness, and its height and lean (mm).
const SIDE: f64 = 2.4;
const HEIGHT: f64 = 7.5;
/// How far its top is pressed down (mm): 4 % of its height in three steps.
/// The reported lattice is pressed by two thirds of its height in a hundred.
const DOWN: f64 = 0.3;

fn strut() -> StaticProblem {
    let mesh = mapped([2, 2, 6], MidNodes::Straight, |p| {
        [p[0] * SIDE + p[2] * HEIGHT, p[1] * SIDE, p[2] * HEIGHT]
    });
    let mut setup = problem(mesh, "Strut");
    setup.materials = vec![Material {
        name: "Aluminum".to_string(),
        youngs_modulus: Some(70_000.0),
        poisson_ratio: Some(0.33),
        density: Some(2.7e-9),
        yield_strength: None,
    }];
    setup.supports = vec![
        support("Foot", &[4], SupportKind::Fixed),
        support(
            "Top",
            &[5],
            SupportKind::Displacement {
                axes: GLOBAL,
                values: [None, None, Some(-DOWN)],
            },
        ),
    ];
    setup
}

/// The strut solved in `steps` load steps with the reported study's limits.
fn pressed(steps: usize) -> NonlinearSolution {
    let curve = Hardening::Curve(vec![
        [0.440933, 47.592701],
        [0.837363, 58.300854],
        [1.254922, 65.237106],
        [1.803063, 71.368614],
    ]);
    let settings = NonlinearSettings {
        steps,
        max_iterations: 50,
        max_bisections: 10,
        ..NonlinearSettings::default()
    };
    solve_nonlinear(
        &strut(),
        &[Some(curve)],
        &settings,
        &direct(),
        &Control::none(),
    )
    .expect("the strut solves")
}

/// The force that presses the top down at the last step.
fn push(solution: &NonlinearSolution) -> f64 {
    let last = solution.steps.cases.last().expect("a step");
    let top = last.reactions.iter().find(|r| r.support == "Top");
    top.expect("the top's reaction").force[2]
}

#[test]
fn a_pressed_strut_takes_its_load_steps_whole() {
    let solution = pressed(3);
    let summary = &solution.summary;
    assert!(summary.stopped.is_none(), "{:?}", summary.stopped);
    for increment in &summary.increments {
        println!(
            "{:.4} to {:.4}: converged {} in {} iterations",
            increment.from,
            increment.to,
            increment.converged,
            increment.residuals.len() - 1
        );
    }
    // No step halved, and none near its 50 iterations.
    assert_eq!(summary.increments.len(), 3);
    for increment in &summary.increments {
        assert!(increment.converged, "{increment:?}");
        assert!(increment.residuals.len() <= 21, "{increment:?}");
    }
    // It is well past yield.
    let flowed = solution
        .plastic_strain
        .last()
        .expect("a plastic body")
        .iter()
        .flatten()
        .copied()
        .fold(0.0, f64::max);
    assert!(flowed > 0.05, "{flowed}");

    // Steps a quarter as long reach the same state, within what the longer
    // ones' plastic flow in one direction each leaves.
    let fine = pressed(12);
    assert!(fine.summary.stopped.is_none(), "{:?}", fine.summary.stopped);
    let (a, b) = (push(&solution), push(&fine));
    assert!(b < 0.0 && close(a, b, 0.01), "{a} N, in small steps {b} N");
}
