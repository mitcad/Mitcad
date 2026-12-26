// SPDX-License-Identifier: MIT
//! Steady-state heat conduction (mitcad#3277) against closed-form
//! solutions: one-dimensional conduction through a wall with convection
//! and with heat generation (polynomial temperatures the quadratic
//! element holds exactly, on every mesh), a tube generating heat (a
//! logarithm: the error falls with refinement and is below 1 % of the
//! temperature rise on the finest mesh), a wall radiating, the heat
//! balance of the conditions, the refusals, the results file, the surface
//! field, probes and the VTK file.
//!
//! Units: millimetres and milliwatts; conductivity mW/(mm·K) (= W/(m·K)),
//! fluxes mW/mm², convection mW/(mm²·K), generation mW/mm³, °C.

use std::f64::consts::PI;

use mitcad_fea::probe::locate;
use mitcad_fea::store::{StoredResults, decode, encode};
use mitcad_fea::thermal::{
    ABSOLUTE_ZERO_CELSIUS, STEFAN_BOLTZMANN, ThermalQuantity, thermal_surface_field,
    thermal_values_at,
};
use mitcad_fea::vtk::thermal_vtu;
use mitcad_fea::{
    BodySetup, Control, FeaError, LoopProgress, Mesh, Selection, SolverChoice, SolverSettings,
    Stage, StaticSolution, ThermalCondition, ThermalKind, ThermalMaterial, ThermalProblem,
    ThermalSolution, solve_thermal,
};

use super::mesh::{block, tube};

fn problem(
    mesh: Mesh,
    conductivity: Option<f64>,
    conditions: Vec<ThermalCondition>,
) -> ThermalProblem {
    ThermalProblem {
        mesh,
        bodies: vec![BodySetup {
            name: "Wall".to_string(),
            material: 0,
        }],
        materials: vec![ThermalMaterial {
            name: "Insulation".to_string(),
            conductivity,
        }],
        conditions,
        ..ThermalProblem::default()
    }
}

fn fixed(name: &str, faces: &[u32], temperature: f64) -> ThermalCondition {
    ThermalCondition {
        name: name.to_string(),
        kind: ThermalKind::Temperature {
            selection: Selection::faces(faces),
            temperature,
        },
    }
}

fn convection(name: &str, faces: &[u32], coefficient: f64, ambient: f64) -> ThermalCondition {
    ThermalCondition {
        name: name.to_string(),
        kind: ThermalKind::Convection {
            faces: faces.to_vec(),
            coefficient,
            ambient,
        },
    }
}

fn generation(name: &str, power: f64) -> ThermalCondition {
    ThermalCondition {
        name: name.to_string(),
        kind: ThermalKind::HeatGeneration {
            bodies: vec![0],
            power,
        },
    }
}

fn settings(choice: SolverChoice) -> SolverSettings {
    SolverSettings {
        choice,
        ..SolverSettings::default()
    }
}

fn solved(problem: &ThermalProblem, choice: SolverChoice) -> ThermalSolution {
    solve_thermal(problem, &settings(choice), &Control::none()).expect("solves")
}

/// The largest difference of the nodes' temperatures from `exact`.
fn worst(mesh: &Mesh, solution: &ThermalSolution, exact: impl Fn([f64; 3]) -> f64) -> f64 {
    mesh.nodes
        .iter()
        .zip(&solution.temperature)
        .map(|(x, t)| (t - exact(*x)).abs())
        .fold(0.0, f64::max)
}

fn close(actual: f64, expected: f64, relative: f64) -> bool {
    (actual - expected).abs() <= relative * expected.abs().max(1e-30)
}

/// A wall 20 mm thick, one side at 100 °C, the other cooled by air at
/// 20 °C: the flux `(T1 − T∞) / (L/k + 1/h)` through it, the temperature
/// linear. Exact on every mesh, with both solvers; the heat in through the
/// hot side leaves through the air.
#[test]
fn wall_with_convection() {
    let (length, k, h, hot, air) = (20.0, 1.0, 0.025, 100.0, 20.0);
    let flux = (hot - air) / (length / k + 1.0 / h);
    let area = 100.0;
    for n in [[1, 1, 1], [2, 1, 1], [4, 2, 2]] {
        let mesh = block([length, 10.0, 10.0], n);
        let problem = problem(
            mesh,
            Some(k),
            vec![fixed("Hot", &[0], hot), convection("Air", &[1], h, air)],
        );
        for choice in [SolverChoice::Direct, SolverChoice::Iterative] {
            let solution = solved(&problem, choice);
            let error = worst(&problem.mesh, &solution, |x| hot - flux * x[0] / k);
            assert!(error < 1e-7 * (hot - air), "{n:?} {choice:?}: {error}");
            assert!(
                close(solution.heat[0].heat, flux * area, 1e-7),
                "{:?}",
                solution.heat
            );
            assert!(
                close(solution.heat[1].heat, -flux * area, 1e-7),
                "{:?}",
                solution.heat
            );
            assert_eq!(solution.heat[1].condition, "Air");
            for q in solution.nodal_flux(&problem.mesh) {
                assert!((q[0] - flux).abs() < 1e-7 * flux, "{q:?}");
                assert!(
                    q[1].abs() < 1e-7 * flux && q[2].abs() < 1e-7 * flux,
                    "{q:?}"
                );
            }
            assert_eq!(solution.iterations, 1);
        }
    }
}

/// A plate 10 mm thick generating heat, both sides at 30 °C: the parabola
/// `T0 + q x (L − x) / 2k`, exact on every mesh; each side takes half the
/// heat out.
#[test]
fn wall_with_heat_generation() {
    let (length, k, q, side) = (10.0, 2.0, 0.5, 30.0);
    for n in [[1, 1, 1], [2, 1, 1], [4, 2, 2]] {
        let mesh = block([length, 10.0, 10.0], n);
        let problem = problem(
            mesh,
            Some(k),
            vec![
                fixed("Left", &[0], side),
                fixed("Right", &[1], side),
                generation("Inside", q),
            ],
        );
        let solution = solved(&problem, SolverChoice::Direct);
        let rise = q * length * length / (8.0 * k);
        let error = worst(&problem.mesh, &solution, |x| {
            side + q * x[0] * (length - x[0]) / (2.0 * k)
        });
        assert!(error < 1e-9 * rise, "{n:?}: {error}");
        let total = q * length * 100.0;
        assert!(
            close(solution.heat[2].heat, total, 1e-9),
            "{:?}",
            solution.heat
        );
        assert!(
            close(solution.heat[0].heat, -total / 2.0, 1e-8),
            "{:?}",
            solution.heat
        );
        assert!(
            close(solution.heat[1].heat, -total / 2.0, 1e-8),
            "{:?}",
            solution.heat
        );
        let ((_, low), (_, high)) = solution.temperature_range();
        assert!(close(low, side, 1e-12) && close(high, side + rise, 1e-9));
    }
}

/// A quarter of a tube generating heat, its bore insulated and its outside
/// at 20 °C: `T(r) = Ts + q (b² − r²) / 4k − q a² ln(b/r) / 2k`. The error
/// falls as the mesh is refined, below 1 % of the rise on the finest; the
/// heat generated leaves through the outside.
#[test]
fn tube_with_heat_generation() {
    let (a, b, k, q, surface, height) = (2.0, 10.0, 1.0, 1.0, 20.0, 2.0);
    let exact = |x: [f64; 3]| {
        let r = x[0].hypot(x[1]);
        surface + q * (b * b - r * r) / (4.0 * k) - q * a * a * (b / r).ln() / (2.0 * k)
    };
    let rise = exact([a, 0.0, 0.0]) - surface;
    let mut errors = Vec::new();
    for n in [[2, 2, 1], [4, 4, 1], [8, 8, 1]] {
        let mesh = tube(a, b, PI / 2.0, height, n);
        let problem = problem(
            mesh,
            Some(k),
            vec![fixed("Outside", &[1], surface), generation("Core", q)],
        );
        let solution = solved(&problem, SolverChoice::Direct);
        errors.push(worst(&problem.mesh, &solution, exact) / rise);
        let generated = solution.heat[1].heat;
        let expected = q * PI / 4.0 * (b * b - a * a) * height;
        assert!(close(generated, expected, 0.01), "{generated} {expected}");
        assert!(
            (solution.heat[0].heat + generated).abs() < 1e-8 * generated,
            "{:?}",
            solution.heat
        );
    }
    assert!(errors[1] < errors[0] && errors[2] < errors[1], "{errors:?}");
    assert!(errors[2] < 0.01, "{errors:?}");
}

/// A wall at 500 °C on one side radiating from the other to a room at
/// 20 °C: the surface temperature where conduction meets radiation
/// (`k (T1 − Ts) / L = ε σ (Ts⁴ − T∞⁴)` in kelvins), found by Newton's
/// method within its tolerance; the heat balances.
#[test]
fn wall_radiating() {
    let (length, k, hot, emissivity, room) = (10.0, 20.0, 500.0, 0.8, 20.0);
    let zero = ABSOLUTE_ZERO_CELSIUS;
    let balance = |ts: f64| {
        k * (hot - ts) / length
            - emissivity * STEFAN_BOLTZMANN * ((ts - zero).powi(4) - (room - zero).powi(4))
    };
    let (mut low, mut high) = (room, hot);
    for _ in 0..200 {
        let middle = 0.5 * (low + high);
        if balance(middle) > 0.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    let surface = 0.5 * (low + high);
    let mesh = block([length, 5.0, 5.0], [2, 1, 1]);
    let problem = problem(
        mesh,
        Some(k),
        vec![
            fixed("Heater", &[0], hot),
            ThermalCondition {
                name: "Glow".to_string(),
                kind: ThermalKind::Radiation {
                    faces: vec![1],
                    emissivity,
                    ambient: room,
                },
            },
        ],
    );
    // Each iteration is told (mitcad#6789), not the linear solver's stages.
    let told = std::cell::RefCell::new(Vec::new());
    let on_loop = |progress: LoopProgress| told.borrow_mut().push(progress);
    let on_stage = |stage: Stage, _: f64| {
        assert!(!matches!(stage, Stage::Assembly | Stage::Factorisation));
    };
    let control = Control::none()
        .with_progress(&on_stage)
        .with_loops(&on_loop);
    let solution =
        solve_thermal(&problem, &settings(SolverChoice::Direct), &control).expect("solves");
    assert!(solution.iterations > 1, "{}", solution.iterations);
    let mut told = told.into_inner();
    assert_eq!(told.pop(), Some(LoopProgress::Done));
    let iterations: Vec<LoopProgress> = (1..=solution.iterations)
        .map(|iteration| LoopProgress::Radiation {
            iteration,
            max_iterations: 50,
        })
        .collect();
    assert_eq!(told, iterations);
    let error = worst(&problem.mesh, &solution, |x| {
        hot - (hot - surface) * x[0] / length
    });
    assert!(error < 1e-6 * (hot - room), "{error} (surface {surface})");
    let heat_in = solution.heat[0].heat;
    assert!(close(heat_in, k * (hot - surface) / length * 25.0, 1e-6));
    assert!((heat_in + solution.heat[1].heat).abs() < 1e-6 * heat_in);
}

/// What cannot be solved is refused in words.
#[test]
fn refusals_in_words() {
    let mesh = || block([10.0, 10.0, 10.0], [1, 1, 1]);
    let refused = |problem: ThermalProblem| -> String {
        match solve_thermal(&problem, &SolverSettings::default(), &Control::none()) {
            Err(FeaError::Material(text)) | Err(FeaError::Setup(text)) => text,
            other => panic!("{other:?}"),
        }
    };
    let text = refused(problem(mesh(), None, vec![fixed("Hot", &[0], 50.0)]));
    assert_eq!(text, "thermal conductivity not given for Insulation");
    let text = refused(problem(mesh(), Some(1.0), vec![generation("Inside", 1.0)]));
    assert_eq!(
        text,
        "body Wall has no fixed temperature, convection or radiation, so its temperature is not determined"
    );
    let text = refused(problem(
        mesh(),
        Some(1.0),
        vec![fixed("Hot", &[0], 100.0), fixed("Cold", &[2], 0.0)],
    ));
    assert_eq!(
        text,
        "Hot and Cold hold the same place at different temperatures"
    );
    let text = refused(problem(
        mesh(),
        Some(1.0),
        vec![
            fixed("Hot", &[0], 100.0),
            ThermalCondition {
                name: "Glow".to_string(),
                kind: ThermalKind::Radiation {
                    faces: vec![1],
                    emissivity: 1.5,
                    ambient: 20.0,
                },
            },
        ],
    ));
    assert_eq!(text, "the emissivity of Glow must be above 0 and at most 1");
    let text = refused(problem(mesh(), Some(1.0), vec![fixed("Hot", &[9], 100.0)]));
    assert_eq!(text, "Hot selects nothing in the mesh");
    let text = refused(problem(mesh(), Some(1.0), vec![fixed("Hot", &[0], -300.0)]));
    assert_eq!(text, "the temperature of Hot must be above absolute zero");
}

/// The results file keeps a heat conduction's results; the surface field,
/// a probe and the VTK file show them.
#[test]
fn thermal_results_file_field_probe_and_vtk() {
    let (length, k, h, hot, air) = (20.0, 1.0, 0.025, 100.0, 20.0);
    let flux = (hot - air) / (length / k + 1.0 / h);
    let mesh = block([length, 10.0, 10.0], [2, 1, 1]);
    let problem = problem(
        mesh,
        Some(k),
        vec![fixed("Hot", &[0], hot), convection("Air", &[1], h, air)],
    );
    let solution = solved(&problem, SolverChoice::Direct);
    // The direct solver factorises on the CPU (mitcad#3882).
    assert_eq!(solution.device, "CPU");
    let results = StoredResults {
        key: "thermal".to_string(),
        mesh: problem.mesh.clone(),
        bodies: vec!["Wall".to_string()],
        mesh_info: String::new(),
        solution: StaticSolution {
            cases: Vec::new(),
            method: solution.method,
            dofs: solution.dofs,
            memory: solution.memory,
            device: solution.device.clone(),
        },
        eigen: None,
        thermal: Some(solution.clone()),
        nonlinear: None,
        contact: None,
        structural: None,
        topology: None,
        printed: None,
        vibration: None,
        impact: None,
    };
    let bytes = encode(&results);
    assert_eq!(decode(&bytes).expect("reads"), results);
    for cut in [bytes.len() / 2, bytes.len() - 1] {
        assert!(matches!(decode(&bytes[..cut]), Err(FeaError::Damaged(_))));
    }

    let mesh = &problem.mesh;
    let field = thermal_surface_field(mesh, &solution, ThermalQuantity::Temperature);
    assert!(close(field.max, hot, 1e-9), "{}", field.max);
    assert!(
        close(field.min, hot - flux * length / k, 1e-7),
        "{}",
        field.min
    );
    let along = thermal_surface_field(mesh, &solution, ThermalQuantity::HeatFluxComponent(0));
    assert!(close(along.min, flux, 1e-7) && close(along.max, flux, 1e-7));
    assert_eq!(
        ThermalQuantity::named("heat_flux_y"),
        Some(ThermalQuantity::HeatFluxComponent(1))
    );
    assert_eq!(ThermalQuantity::named("von_mises"), None);

    let point = [7.0, 3.0, 4.0];
    let location = locate(mesh, point).expect("inside the wall");
    let (temperature, at) = thermal_values_at(mesh, &solution, location);
    assert!(
        close(temperature, hot - flux * point[0] / k, 1e-9),
        "{temperature}"
    );
    assert!(close(at[0], flux, 1e-7), "{at:?}");

    let text = thermal_vtu(mesh, &solution, "mm, °C, W/m²");
    assert!(text.contains("units: mm, °C, W/m²"));
    for name in ["temperature", "heat_flux", "body", "connectivity", "types"] {
        assert!(text.contains(&format!("Name=\"{name}\"")), "{name}");
    }
    assert!(text.trim_end().ends_with("</VTKFile>"));
}
