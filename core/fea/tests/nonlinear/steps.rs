// SPDX-License-Identifier: MIT
//! The load steps (mitcad#1335 section 11): a step too large for Newton's
//! iterations is halved and the analysis still reaches the full load; a
//! load the structure cannot carry stops the analysis with the steps
//! solved so far and a plain message; with small displacements and no
//! plasticity the analysis is the linear one; a pressure follows its face
//! as it turns; the results file keeps the steps.

use crate::bar::{SIDE, bilinear, pulled_bar};
use crate::common::{YIELD, close, direct, load, problem, support};
use crate::elastica::{ALPHA, cantilever, elastica, tip};
use crate::support::block;

use mitcad_fea::nonlinear::follower_pressure_forces;
use mitcad_fea::store::{self, StoredResults};
use mitcad_fea::{
    Control, LoadKind, NonlinearResults, NonlinearSettings, SupportKind, Target, solve_nonlinear,
    solve_static,
};

/// A perfectly plastic bar pulled by 1.25 times the force that yields it:
/// the load is carried to 80 % and no further.
#[test]
fn load_beyond_the_limit_stops_in_words() {
    let area = SIDE * SIDE;
    let force = 1.25 * YIELD * area;
    let setup = pulled_bar([2, 1, 1], force);
    let settings = NonlinearSettings {
        large_displacements: false,
        steps: 5,
        max_bisections: 3,
        ..NonlinearSettings::default()
    };
    let solution = solve_nonlinear(
        &setup,
        &bilinear(0.0),
        &settings,
        &direct(),
        &Control::none(),
    )
    .expect("the steps before the limit are kept");
    let summary = &solution.summary;
    let why = summary.stopped.as_deref().expect("it stops");
    assert!(
        why.contains("only to 80 % of its full value") && why.contains("to 82.5 %"),
        "{why}"
    );
    assert_eq!(summary.factors.len(), 4);
    assert!(close(*summary.factors.last().expect("a step"), 0.8, 1e-12));
    // The last step tried and its three halvings failed.
    let failed: Vec<f64> = summary
        .increments
        .iter()
        .filter(|i| !i.converged)
        .map(|i| i.to)
        .collect();
    assert_eq!(failed.len(), 4, "{:?}", summary.increments);
    assert!(close(failed[3], 0.825, 1e-12));
    let last = solution.steps.cases.last().expect("a step");
    let end = last
        .reactions
        .iter()
        .find(|r| r.support == "End")
        .expect("the end's reaction");
    assert!(close(end.force[0], -0.8 * force, 1e-5), "{:?}", end.force);
}

/// The whole load in one step is too much for four iterations: the step
/// is halved until it converges, and the end state is the one of eight
/// steps (an elastic material: the path does not matter).
#[test]
fn a_step_that_does_not_converge_is_halved() {
    let one = NonlinearSettings {
        large_displacements: true,
        steps: 1,
        max_iterations: 4,
        ..NonlinearSettings::default()
    };
    let (mesh, halved) = cantilever(12, &one);
    let summary = &halved.summary;
    assert!(summary.stopped.is_none(), "{:?}", summary.stopped);
    assert!(summary.increments.iter().any(|i| !i.converged));
    assert!(summary.increments.len() > 2);
    assert_eq!(summary.factors, vec![1.0]);
    let eight = NonlinearSettings {
        large_displacements: true,
        steps: 8,
        ..NonlinearSettings::default()
    };
    let (_, stepped) = cantilever(12, &eight);
    let (_, a, _) = tip(&mesh, &halved.steps.cases[0].displacement);
    let (_, b, _) = tip(
        &mesh,
        &stepped.steps.cases.last().expect("a step").displacement,
    );
    assert!(close(a, b, 1e-4), "{a} {b}");
    // On the elastica's curve within the coarse mesh's error.
    let (_, down, _) = elastica(ALPHA);
    assert!(close(a, down * crate::elastica::LENGTH, 0.05), "{a}");
}

/// With small displacements and no plastic body, one step is the linear
/// analysis.
#[test]
fn small_elastic_is_linear() {
    let mut setup = problem(block([100.0, 10.0, 10.0], [6, 2, 2]), "Beam");
    setup.supports = vec![support("Wall", &[0], SupportKind::Fixed)];
    setup.loads = vec![load(
        "Tip",
        LoadKind::Force {
            target: Target::Faces(vec![1]),
            force: [0.0, 300.0, -1000.0],
        },
    )];
    let linear = solve_static(&setup, &direct(), &Control::none()).expect("linear");
    let settings = NonlinearSettings {
        large_displacements: false,
        steps: 1,
        ..NonlinearSettings::default()
    };
    let nonlinear =
        solve_nonlinear(&setup, &[], &settings, &direct(), &Control::none()).expect("nonlinear");
    let a = &linear.cases[0];
    let b = &nonlinear.steps.cases[0];
    let (_, largest) = a.max_displacement();
    for (u, v) in a.displacement.iter().zip(&b.displacement) {
        for k in 0..3 {
            assert!((u[k] - v[k]).abs() < 1e-6 * largest, "{u:?} {v:?}");
        }
    }
    assert_eq!(b.iterations, 1);
    for (r, s) in a.reactions.iter().zip(&b.reactions) {
        for k in 0..3 {
            assert!((r.force[k] - s.force[k]).abs() < 1e-5 * 1000.0);
        }
    }
}

/// A pressure acts on the deformed face: turned by 90° about Z, the end
/// face's pressure pushes along −Y instead of −X.
#[test]
fn pressure_follows_its_face() {
    let mesh = block([10.0, 10.0, 10.0], [1, 1, 1]);
    let pressure = 2.0;
    let total = |u: &[[f64; 3]]| {
        let forces = follower_pressure_forces(&mesh, &[1], pressure, u);
        let mut sum = [0.0; 3];
        for f in forces {
            for k in 0..3 {
                sum[k] += f[k];
            }
        }
        sum
    };
    let still = total(&vec![[0.0; 3]; mesh.nodes.len()]);
    let expected = pressure * 100.0;
    assert!(
        close(still[0], -expected, 1e-12) && still[1].abs() < 1e-9,
        "{still:?}"
    );
    // (x, y, z) → (−y, x, z)
    let turned: Vec<[f64; 3]> = mesh
        .nodes
        .iter()
        .map(|p| [-p[1] - p[0], p[0] - p[1], 0.0])
        .collect();
    let moved = total(&turned);
    assert!(
        close(moved[1], -expected, 1e-12) && moved[0].abs() < 1e-9,
        "{moved:?}"
    );
}

/// A nonlinear analysis' steps, factors, history and plastic strains are
/// read back from its results file as they were written.
#[test]
fn results_file_keeps_the_steps() {
    let area = SIDE * SIDE;
    let setup = pulled_bar([1, 1, 1], 1.25 * YIELD * area);
    let settings = NonlinearSettings {
        large_displacements: false,
        steps: 5,
        max_bisections: 1,
        ..NonlinearSettings::default()
    };
    let solution = solve_nonlinear(
        &setup,
        &bilinear(0.0),
        &settings,
        &direct(),
        &Control::none(),
    )
    .expect("solves to the limit");
    let results = StoredResults {
        key: "nonlinear".to_string(),
        mesh: setup.mesh.clone(),
        bodies: vec!["Bar".to_string()],
        mesh_info: String::new(),
        solution: solution.steps.clone(),
        eigen: None,
        thermal: None,
        nonlinear: Some(NonlinearResults {
            summary: solution.summary.clone(),
            plastic_strain: solution.plastic_strain.clone(),
        }),
        contact: None,
        structural: None,
        topology: None,
        printed: None,
    };
    let read = store::decode(&store::encode(&results)).expect("reads back");
    assert_eq!(read, results);
    assert!(
        read.nonlinear
            .expect("its section")
            .summary
            .stopped
            .is_some()
    );
}
