// SPDX-License-Identifier: MIT
//! Thermal stress (mitcad#3277): the thermal strain `α (T − T_ref)` with
//! the structural loads. A free bar heated evenly expands by `α ΔT L`
//! without stress; one held at both ends takes `σ = −E α ΔT`; a bar whose
//! temperature a heat conduction gives (linear along it) and that is free
//! to bend its cross-sections expands without stress; a pull on a heated
//! free bar adds its own stress only. Each on
//! several meshes: the quadratic element holds these fields exactly. A
//! plate making heat, whose temperature curves, needs several elements
//! through its thickness, which the convergence gives it
//! (mitcad#sim-mend-mesh).
//!
//! Units: millimetres, newtons, megapascals, °C.

use mitcad_fea::convergence::{ConvergenceSettings, Model, Refine, converge_model};
use mitcad_fea::{
    BodySetup, Control, FeaError, Load, LoadKind, Material, Mesh, Selection, SolverSettings,
    StaticProblem, StaticSolution, Support, SupportKind, TaggedVertex, ThermalCondition,
    ThermalKind, ThermalMaterial, ThermalProblem, ThermalStrain, curved_temperature_stress,
    solve_static_with_temperature, solve_thermal,
};

use super::mesh::block;

const E: f64 = 210_000.0;
const NU: f64 = 0.3;
/// Steel's expansion, per °C.
const ALPHA: f64 = 12e-6;
const MESHES: [[usize; 3]; 3] = [[1, 1, 1], [4, 1, 1], [6, 2, 2]];

fn steel() -> Material {
    Material {
        name: "Steel".to_string(),
        youngs_modulus: Some(E),
        poisson_ratio: Some(NU),
        density: None,
        yield_strength: Some(250.0),
    }
}

/// A bar on the planes x = 0, y = 0 and z = 0 (free to expand), and on
/// `more` faces besides.
fn bar(mesh: Mesh, more: &[u32]) -> StaticProblem {
    let plane = |name: &str, face: u32| Support {
        name: name.to_string(),
        selection: Selection::faces(&[face]),
        kind: SupportKind::Frictionless,
    };
    let mut supports = vec![plane("X", 0), plane("Y", 2), plane("Z", 4)];
    for face in more {
        supports.push(plane("End", *face));
    }
    StaticProblem {
        mesh,
        bodies: vec![BodySetup {
            name: "Bar".to_string(),
            material: 0,
        }],
        materials: vec![steel()],
        supports,
        ..StaticProblem::default()
    }
}

fn solved(problem: &StaticProblem, thermal: &ThermalStrain) -> StaticSolution {
    solve_static_with_temperature(
        problem,
        thermal,
        &SolverSettings::default(),
        &Control::none(),
    )
    .expect("solves")
}

/// The largest component of any element node's stress.
fn largest_stress(solution: &StaticSolution) -> f64 {
    solution.cases[0]
        .stress
        .iter()
        .flatten()
        .flat_map(|tensor| tensor.0)
        .map(f64::abs)
        .fold(0.0, f64::max)
}

#[test]
fn free_bar_expands_without_stress() {
    let (length, heated, reference) = (100.0, 120.0, 20.0);
    for n in MESHES {
        let problem = bar(block([length, 10.0, 10.0], n), &[]);
        let thermal = ThermalStrain::uniform(&problem.mesh, heated, reference, vec![ALPHA]);
        let solution = solved(&problem, &thermal);
        let strain = ALPHA * (heated - reference);
        let case = &solution.cases[0];
        for (x, u) in problem.mesh.nodes.iter().zip(&case.displacement) {
            for k in 0..3 {
                assert!((u[k] - strain * x[k]).abs() < 1e-10, "{n:?} {x:?} {u:?}");
            }
        }
        assert!(
            largest_stress(&solution) < 1e-6,
            "{n:?}: {}",
            largest_stress(&solution)
        );
        for reaction in &case.reactions {
            assert!(
                reaction.force.iter().all(|f| f.abs() < 1e-6),
                "{reaction:?}"
            );
        }
        // The strain reported is the total one, the thermal strain.
        let total = case.nodal_strain(&problem.mesh);
        assert!(total.iter().all(|e| (e.0[0] - strain).abs() < 1e-12));
    }
}

#[test]
fn held_bar_takes_e_alpha_delta_t() {
    let (length, heated, reference) = (100.0, 120.0, 20.0);
    let expected = -E * ALPHA * (heated - reference);
    for n in MESHES {
        let problem = bar(block([length, 10.0, 10.0], n), &[1]);
        let thermal = ThermalStrain::uniform(&problem.mesh, heated, reference, vec![ALPHA]);
        let solution = solved(&problem, &thermal);
        let case = &solution.cases[0];
        for tensor in case.stress.iter().flatten() {
            assert!(
                (tensor.0[0] - expected).abs() < 1e-6 * expected.abs(),
                "{tensor:?}"
            );
            for k in 1..6 {
                assert!(tensor.0[k].abs() < 1e-6 * expected.abs(), "{tensor:?}");
            }
        }
        // The end support pushes back with σ A.
        let end = case
            .reactions
            .iter()
            .find(|r| r.support == "End")
            .expect("the end's reaction");
        assert!(
            (end.force[0] - expected * 100.0).abs() < 1e-6 * expected.abs() * 100.0,
            "{end:?}"
        );
    }
}

/// The temperatures of a heat conduction through the bar (100 °C at one
/// end, 0 °C at the other): linear, so a bar free to take its shape
/// expands without stress. Its isotropic strain `f(x) = α (T − T_ref)` is
/// that of `u_x = ∫ f dx − f′ (y² + z²) / 2`, `u_y = f y`, `u_z = f z`:
/// the cross-sections bend, so the bar is held along x at one corner only
/// (a symmetry plane at x = 0 would keep its end flat and stress it), on
/// the planes y = 0 and z = 0 besides.
#[test]
fn temperatures_of_a_heat_conduction() {
    let (length, reference) = (50.0, 20.0);
    for n in MESHES {
        let mut mesh = block([length, 10.0, 10.0], n);
        let corner = mesh
            .nodes
            .iter()
            .position(|p| p.iter().all(|c| c.abs() < 1e-12))
            .expect("the corner at the origin");
        mesh.vertices.push(TaggedVertex {
            node: corner,
            vertex: 0,
        });
        let fixed = |name: &str, face: u32, temperature: f64| ThermalCondition {
            name: name.to_string(),
            kind: ThermalKind::Temperature {
                selection: Selection::faces(&[face]),
                temperature,
            },
        };
        let conduction = ThermalProblem {
            mesh: mesh.clone(),
            bodies: vec![BodySetup {
                name: "Bar".to_string(),
                material: 0,
            }],
            materials: vec![ThermalMaterial {
                name: "Steel".to_string(),
                conductivity: Some(50.0),
            }],
            conditions: vec![fixed("Hot", 0, 100.0), fixed("Cold", 1, 0.0)],
            ..ThermalProblem::default()
        };
        let temperatures = solve_thermal(&conduction, &SolverSettings::default(), &Control::none())
            .expect("conducts");
        let mut problem = bar(mesh, &[]);
        problem.supports[0] = Support {
            name: "X".to_string(),
            selection: Selection {
                vertices: vec![0],
                ..Selection::default()
            },
            kind: SupportKind::Displacement {
                axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                values: [Some(0.0), None, None],
            },
        };
        let thermal = ThermalStrain {
            temperature: temperatures.temperature,
            reference,
            expansion: vec![ALPHA],
        };
        let solution = solved(&problem, &thermal);
        assert!(
            largest_stress(&solution) < 1e-6 * E * ALPHA * 100.0,
            "{n:?}: {}",
            largest_stress(&solution)
        );
        // T(x) = 100 (1 − x/L): f = α (T − T_ref), f′ = −100 α / L.
        let f = |x: f64| ALPHA * (100.0 - 100.0 * x / length - reference);
        let slope = -100.0 * ALPHA / length;
        let along = |x: f64| ALPHA * (100.0 * x - 50.0 * x * x / length - reference * x);
        for (p, u) in problem
            .mesh
            .nodes
            .iter()
            .zip(&solution.cases[0].displacement)
        {
            let expected = [
                along(p[0]) - 0.5 * slope * (p[1] * p[1] + p[2] * p[2]),
                f(p[0]) * p[1],
                f(p[0]) * p[2],
            ];
            for k in 0..3 {
                assert!(
                    (u[k] - expected[k]).abs() < 1e-9,
                    "{n:?} {p:?} {u:?} {expected:?}"
                );
            }
        }
    }
}

/// A pull on a heated free bar: its stress is the pull's, its stretch the
/// pull's and the heat's together.
#[test]
fn heat_combined_with_a_load() {
    let (length, heated, reference, pull) = (100.0, 70.0, 20.0, 50.0);
    let mut problem = bar(block([length, 10.0, 10.0], [4, 1, 1]), &[]);
    problem.loads.push(Load {
        name: "Pull".to_string(),
        kind: LoadKind::Pressure {
            faces: vec![1],
            pressure: -pull,
        },
    });
    let thermal = ThermalStrain::uniform(&problem.mesh, heated, reference, vec![ALPHA]);
    let solution = solved(&problem, &thermal);
    let case = &solution.cases[0];
    for tensor in case.stress.iter().flatten() {
        assert!((tensor.0[0] - pull).abs() < 1e-6, "{tensor:?}");
    }
    let stretch = pull / E + ALPHA * (heated - reference);
    for (x, u) in problem.mesh.nodes.iter().zip(&case.displacement) {
        assert!((u[0] - stretch * x[0]).abs() < 1e-10, "{x:?} {u:?}");
    }
}

#[test]
fn temperatures_of_another_mesh_are_refused() {
    let problem = bar(block([10.0, 10.0, 10.0], [1, 1, 1]), &[]);
    let thermal = ThermalStrain {
        temperature: vec![20.0; 3],
        reference: 20.0,
        expansion: vec![ALPHA],
    };
    match solve_static_with_temperature(
        &problem,
        &thermal,
        &SolverSettings::default(),
        &Control::none(),
    ) {
        Err(FeaError::Setup(text)) => assert!(text.contains("temperatures"), "{text}"),
        other => panic!("{other:?}"),
    }
}

/// A plate 10 mm thick making heat, 60 K warmer in the middle than at its
/// faces, held flat: `σ = E α (T_mean − T) / (1 − ν)` (Timoshenko and
/// Goodier, thermal stress in plates), 144 MPa at the faces.
#[test]
fn a_heated_plate_settles_at_its_surface_stress() {
    let plate = |n: usize| {
        let mesh = block([10.0; 3], [n; 3]);
        let temperature = mesh
            .nodes
            .iter()
            .map(|p| 60.0 * (1.0 - ((p[2] - 5.0) / 5.0).powi(2)))
            .collect();
        Model {
            problem: bar(mesh, &[1, 3]),
            thermal: Some(ThermalStrain {
                temperature,
                reference: 40.0,
                expansion: vec![ALPHA],
            }),
        }
    };
    let exact = E * ALPHA * 40.0 / (1.0 - NU);
    assert!((exact - 144.0).abs() < 1e-9);
    // What the elements leave out falls with the square of their size.
    for n in [1, 2, 4] {
        let Model { problem, thermal } = plate(n);
        let left = curved_temperature_stress(&problem, &thermal.expect("heated")).expect("solves");
        let expected = E * ALPHA * 60.0 / (n * n) as f64 / (1.0 - NU);
        assert!((left - expected).abs() < 1e-9 * expected, "{n}: {left}");
    }
    let layers = [1, 2, 3, 4, 6, 8];
    let result = converge_model(
        plate(layers[0]),
        &mut |refine: Refine<'_>| Ok(plate(layers[refine.step])),
        &SolverSettings::default(),
        &ConvergenceSettings::default(),
        &Control::none(),
    )
    .expect("solves");
    assert!(result.converged, "{:?}", result.steps);
    let first = result.steps[0].value;
    assert!(first < 0.8 * exact, "{first} with one element through");
    let last = result.steps.last().expect("solves").value;
    assert!((last - exact).abs() < 0.02 * exact, "{last}");
    assert!(result.thermal.is_some());
}
