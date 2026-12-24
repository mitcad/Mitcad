// SPDX-License-Identifier: MIT
//! The Zienkiewicz–Zhu error estimate and mesh convergence (mitcad#1335
//! sections 7.5 and 15, criterion 1's convergence test, mitcad#3283): no
//! error where the exact stress is uniform, the estimated error falling as
//! a cantilever's mesh is refined, the elements to refine where the error
//! is large, and the convergence driver refining until the tip deflection
//! settles near beam theory, in every load case, on meshes that do become
//! finer, and giving the last results when no finer mesh can be made
//! (mitcad#sim-mend-mesh).

use mitcad_fea::convergence::{ConvergenceSettings, Refinement, Watched, converge};
use mitcad_fea::estimate::{refined_sizes, zz_estimate};
use mitcad_fea::{
    BodySetup, Control, FeaError, Load, LoadCase, LoadKind, Material, Selection, SolverChoice,
    SolverSettings, StaticProblem, Support, SupportKind, Target, solve_static,
};

use crate::blocks::{block, nodes_at_x};

const E: f64 = 210_000.0;
const NU: f64 = 0.3;

fn steel_problem(mesh: mitcad_fea::Mesh) -> StaticProblem {
    StaticProblem {
        mesh,
        bodies: vec![BodySetup {
            name: "Beam".to_string(),
            material: 0,
        }],
        materials: vec![Material {
            name: "Steel".to_string(),
            youngs_modulus: Some(E),
            poisson_ratio: Some(NU),
            density: None,
            yield_strength: None,
        }],
        ..StaticProblem::default()
    }
}

fn direct() -> SolverSettings {
    SolverSettings {
        choice: SolverChoice::Direct,
        ..SolverSettings::default()
    }
}

/// A cantilever 40 × 10 × 10 fixed at x = 0, 1000 N down at x = 40.
fn cantilever(cells: [usize; 3]) -> StaticProblem {
    let mut setup = steel_problem(block([0.0; 3], [40.0, 10.0, 10.0], cells));
    setup.supports = vec![Support {
        name: "Wall".to_string(),
        selection: Selection::faces(&[0]),
        kind: SupportKind::Fixed,
    }];
    setup.loads = vec![Load {
        name: "Tip".to_string(),
        kind: LoadKind::Force {
            target: Target::Faces(vec![1]),
            force: [0.0, 0.0, -1000.0],
        },
    }];
    setup
}

#[test]
fn the_estimate_finds_no_error_in_a_uniform_stress() {
    let mut setup = steel_problem(block([0.0; 3], [20.0, 10.0, 10.0], [3, 2, 2]));
    let plane = |name: &str, face| Support {
        name: name.to_string(),
        selection: Selection::faces(&[face]),
        kind: SupportKind::Frictionless,
    };
    setup.supports = vec![plane("X", 0), plane("Y", 2), plane("Z", 4)];
    setup.loads = vec![Load {
        name: "Pull".to_string(),
        kind: LoadKind::Pressure {
            faces: vec![1],
            pressure: -50.0,
        },
    }];
    let solution = solve_static(&setup, &direct(), &Control::none()).expect("solves");
    let estimate = zz_estimate(&setup, &solution.cases[0]).expect("an estimate");
    assert!(estimate.energy > 0.0);
    assert!(estimate.relative < 1e-6, "error {}", estimate.relative);
}

#[test]
fn the_estimated_error_falls_as_the_mesh_is_refined() {
    let errors: Vec<f64> = [[4, 1, 1], [8, 2, 2], [16, 4, 4]]
        .into_iter()
        .map(|cells| {
            let setup = cantilever(cells);
            let solution = solve_static(&setup, &direct(), &Control::none()).expect("solves");
            zz_estimate(&setup, &solution.cases[0])
                .expect("an estimate")
                .relative
        })
        .collect();
    assert!(
        errors[0] > errors[1] && errors[1] > errors[2],
        "errors {errors:?}"
    );
    assert!(errors[2] < 0.6 * errors[0], "errors {errors:?}");
}

#[test]
fn local_refinement_asks_for_small_elements_where_the_error_is_large() {
    let setup = cantilever([8, 2, 2]);
    let solution = solve_static(&setup, &direct(), &Control::none()).expect("solves");
    let estimate = zz_estimate(&setup, &solution.cases[0]).expect("an estimate");
    let (worst, share) = estimate.worst().expect("elements");
    assert!(share > 0.0 && share <= 1.0);
    // The error is largest at the fixed end, whose edges are singular.
    let centre_x: f64 = (0..4)
        .map(|k| setup.mesh.nodes[setup.mesh.elements[worst].nodes[k]][0])
        .sum::<f64>()
        / 4.0;
    assert!(centre_x < 20.0, "the worst element at x = {centre_x}");
    let sizes = refined_sizes(&setup.mesh, &estimate, 0.5 * estimate.relative);
    let own = mitcad_fea::estimate::element_sizes(&setup.mesh);
    assert!(sizes.iter().zip(&own).all(|(new, old)| new <= old));
    assert!(sizes[worst] < own[worst], "the worst element is refined");
    assert!(
        sizes.iter().zip(&own).any(|(new, old)| new == old),
        "elements whose error is small keep their size"
    );
}

#[test]
fn convergence_refines_until_the_tip_deflection_settles() {
    let settings = ConvergenceSettings {
        refinement: Refinement::Global,
        watched: Watched::MaxDisplacement,
        tolerance: 0.01,
        max_solves: 5,
        ..ConvergenceSettings::default()
    };
    // The test's mesher: the cantilever with more cells at each step.
    let mut remesh = |refine: mitcad_fea::convergence::Refine<'_>| {
        assert!(refine.sizes.len() == refine.problem.mesh.elements.len());
        let k = refine.step + 1;
        Ok::<_, mitcad_fea::FeaError>(cantilever([4 * k, k, k]))
    };
    let result = converge(
        cantilever([4, 1, 1]),
        &mut remesh,
        &direct(),
        &settings,
        &Control::none(),
    )
    .expect("converges");
    assert!(result.converged, "history {:?}", result.steps);
    assert!(result.steps.len() >= 2, "history {:?}", result.steps);
    assert!(!result.rising);
    for pair in result.steps.windows(2) {
        assert!(pair[1].elements > pair[0].elements);
        assert!(pair[1].error < pair[0].error, "history {:?}", result.steps);
    }
    // Timoshenko's beam: PL³/3EI + PL/κGA.
    let (length, side, force): (f64, f64, f64) = (40.0, 10.0, 1000.0);
    let inertia = side * side.powi(3) / 12.0;
    let shear = E / (2.0 * (1.0 + NU));
    let expected = force * length.powi(3) / (3.0 * E * inertia)
        + force * length / (5.0 / 6.0 * shear * side * side);
    let tip = nodes_at_x(&result.problem.mesh, 40.0);
    let deflection = -tip
        .iter()
        .map(|&node| result.solution.cases[0].displacement[node][2])
        .sum::<f64>()
        / tip.len() as f64;
    assert!(
        ((deflection - expected) / expected).abs() < 0.03,
        "tip {deflection}, beam theory {expected}"
    );
}

/// A mesh that is the same again says nothing (mitcad#sim-mend-mesh): the
/// largest stress does not change, and the study does not call it settled.
#[test]
fn a_mesh_that_stays_as_it_was_does_not_settle_a_stress() {
    let settings = ConvergenceSettings {
        max_solves: 3,
        ..ConvergenceSettings::default()
    };
    let mut remesh =
        |_: mitcad_fea::convergence::Refine<'_>| Ok::<_, FeaError>(cantilever([4, 1, 1]));
    let result = converge(
        cantilever([4, 1, 1]),
        &mut remesh,
        &direct(),
        &settings,
        &Control::none(),
    )
    .expect("solves");
    assert_eq!(result.steps.len(), 3, "history {:?}", result.steps);
    assert!(!result.converged, "history {:?}", result.steps);
    for step in &result.steps[1..] {
        assert!(step.change.is_some_and(|c| c < 1e-9), "{step:?}");
        assert!(
            step.refined.is_some_and(|r| (r - 1.0).abs() < 1e-9),
            "{step:?}"
        );
    }
}

/// Two load cases (mitcad#sim-mend-mesh): a pull, whose stretch F L / (E A)
/// a coarse mesh has already, and a side load, whose deflection needs a
/// finer one. The study goes on until both have settled; the history is the
/// side load's, within 1 % of beam theory.
#[test]
fn every_load_case_settles() {
    let settings = ConvergenceSettings {
        watched: Watched::MaxDisplacement,
        tolerance: 0.01,
        ..ConvergenceSettings::default()
    };
    let force = 1000.0;
    let two = |cells: [usize; 3]| {
        let mut setup = cantilever(cells);
        setup.loads.push(Load {
            name: "Pull".to_string(),
            kind: LoadKind::Force {
                target: Target::Faces(vec![1]),
                force: [force, 0.0, 0.0],
            },
        });
        setup.load_cases = vec![
            LoadCase {
                name: "Working".to_string(),
                loads: vec![(1, 1.0)],
            },
            LoadCase {
                name: "Side".to_string(),
                loads: vec![(0, 1.0)],
            },
        ];
        setup
    };
    let mut remesh = |refine: mitcad_fea::convergence::Refine<'_>| {
        let k = refine.step + 1;
        Ok::<_, FeaError>(two([4 * k, k, k]))
    };
    let result = converge(
        two([4, 1, 1]),
        &mut remesh,
        &direct(),
        &settings,
        &Control::none(),
    )
    .expect("converges");
    assert!(result.converged, "history {:?}", result.steps);
    // The pull alone settles in the second solve.
    assert_eq!(result.steps.len(), 3, "history {:?}", result.steps);
    assert_eq!(result.solution.cases[result.case].load_case, "Side");
    let (length, side): (f64, f64) = (40.0, 10.0);
    let stretch = force * length / (E * side * side);
    let pulled = result.solution.cases[0].max_displacement().1;
    assert!(((pulled - stretch) / stretch).abs() < 0.02, "{pulled}");
    let shear = E / (2.0 * (1.0 + NU));
    let deflection = force * length.powi(3) / (3.0 * E * side.powi(4) / 12.0)
        + force * length / (5.0 / 6.0 * shear * side * side);
    let last = result.steps.last().expect("solves").value;
    assert!(
        ((last - deflection) / deflection).abs() < 0.01,
        "{last}, beam theory {deflection}"
    );
}

/// When no finer mesh can be made, the results are the last solve's and the
/// reason is given; the first solve's error is the study's.
#[test]
fn a_refinement_that_fails_leaves_the_last_results() {
    let why = "its mesh would need more elements than the mesher makes";
    let mut remesh = |refine: mitcad_fea::convergence::Refine<'_>| {
        if refine.step == 1 {
            Ok(cantilever([8, 2, 2]))
        } else {
            Err(FeaError::Setup(why.to_string()))
        }
    };
    let settings = ConvergenceSettings::default();
    let result = converge(
        cantilever([4, 1, 1]),
        &mut remesh,
        &direct(),
        &settings,
        &Control::none(),
    )
    .expect("the second solve's results");
    assert!(!result.converged);
    assert_eq!(result.stopped, Some(FeaError::Setup(why.to_string())));
    assert_eq!(result.steps.len(), 2);
    assert_eq!(result.problem.mesh.elements.len(), 8 * 2 * 2 * 6);
    assert_eq!(result.solution.cases[0].displacement.len(), 17 * 5 * 5);
    let mut unheld = cantilever([4, 1, 1]);
    unheld.supports.clear();
    assert!(converge(unheld, &mut remesh, &direct(), &settings, &Control::none()).is_err());
}
