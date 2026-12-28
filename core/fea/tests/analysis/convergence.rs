// SPDX-License-Identifier: MIT
//! The Zienkiewicz–Zhu error estimate and mesh convergence (mitcad#1335
//! sections 7.5 and 15, criterion 1's convergence test, mitcad#3283): the
//! estimated error falling as a cantilever's mesh is refined, the elements
//! to refine where the error is large, and the convergence driver refining
//! until every load case settles, on meshes that do become finer, and giving
//! the last results when no finer mesh can be made (mitcad#sim-mend-mesh).

use mitcad_fea::convergence::{ConvergenceSettings, Watched, converge};
use mitcad_fea::estimate::{refined_sizes, zz_estimate};
use mitcad_fea::{
    Axis, BodySetup, Control, FeaError, Load, LoadCase, LoadKind, Material, Selection,
    SolverChoice, SolverSettings, StaticProblem, Support, SupportKind, Target, solve_static,
};

use crate::blocks::block;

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

/// The estimate beside the true error where the energy is known
/// (mitcad#6634). A block of side a without Poisson's effect turns about its
/// edge: the pull along each radius direction stands alone, σxx = ρω² (a² −
/// x²) / 2 and σyy likewise, so `∫ σ : C⁻¹ : σ dV` is (ρω²)² / 4E times
/// 8/15 a⁴ for each, over the volume. The solution of the mesh has the energy
/// of the exact one less the square of its error (Galerkin's orthogonality:
/// the load is integrated exactly), which gives the true error without
/// looking at the stresses.
///
/// The estimate is far too low, as Oliver and others measured (0.40 to 0.81
/// of the true error for quadratic triangles, "Analysis of the effectivity
/// of the Zienkiewicz-Zhu error estimator", 1993): along one line of elements
/// the averages at the nodes are the elements' own values and it would be
/// zero. What a mesh of tetrahedra gives was worked out by a program apart
/// (its own elements, solver and averages), which also integrates the true
/// error from the exact stresses and finds the energy's: 0.4106 and 0.3609
/// of it on the two meshes. The report says "a third to two thirds too low".
#[test]
fn the_estimate_against_a_known_energy() {
    let (side, height, modulus, density, speed) = (10.0f64, 5.0f64, 1000.0f64, 2.0f64, 3.0f64);
    let mut errors = Vec::new();
    for (cells, error, share) in [
        ([2, 2, 1], 0.020_452, 0.4106),
        ([4, 4, 2], 0.005_704, 0.3609),
    ] {
        let mut setup = steel_problem(block([0.0; 3], [side, side, height], cells));
        setup.materials[0].youngs_modulus = Some(modulus);
        setup.materials[0].poisson_ratio = Some(0.0);
        setup.materials[0].density = Some(density);
        let plane = |name: &str, face| Support {
            name: name.to_string(),
            selection: Selection::faces(&[face]),
            kind: SupportKind::Frictionless,
        };
        setup.supports = vec![plane("X", 0), plane("Y", 2), plane("Z", 4)];
        setup.loads = vec![Load {
            name: "Turning".to_string(),
            kind: LoadKind::Rotation {
                axis: Axis {
                    origin: [0.0; 3],
                    direction: [0.0, 0.0, 1.0],
                },
                speed,
            },
        }];
        let solution = solve_static(&setup, &direct(), &Control::none()).expect("solves");
        let estimate = zz_estimate(&setup, &solution.cases[0]).expect("an estimate");
        let pull = density * speed * speed;
        let energy = 2.0 * pull * pull / (4.0 * modulus) * 8.0 / 15.0
            * side.powi(4)
            * (side * side * height);
        assert!(estimate.energy < energy, "a mesh is never too soft");
        let truth = (1.0 - estimate.energy / energy).sqrt();
        // The same mesh, elements and direct solver: only the last printed
        // digit of the numbers from the program apart is unsure.
        assert!((truth - error).abs() < 2e-6, "true error {truth}");
        let estimated = estimate.elements.iter().map(|e| e * e).sum::<f64>() / energy;
        let found = estimated.sqrt() / truth;
        assert!(
            (found - share).abs() < 2e-4,
            "the estimate is {found} of the error"
        );
        errors.push(truth);
    }
    // Quadratic elements half as large: a quarter of the error as the mesh
    // becomes fine, less where nearly every element is at a side.
    let fall = errors[0] / errors[1];
    assert!((3.0..4.0).contains(&fall), "the error falls {fall} times");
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
