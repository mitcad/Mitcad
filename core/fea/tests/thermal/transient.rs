// SPDX-License-Identifier: MIT
//! Heat conduction over time (mitcad#6152) against closed-form solutions: a
//! small body cooling in air (an exponential, the error falling with the
//! square of the step), a wall suddenly in cold air on both faces (its
//! series, at the center and the surface at three times); a long run's end
//! against the steady analysis, the range kept at a step too short and at one
//! too long, a condition switched off, two bonded bodies, a cancelled run and
//! the results file.
//!
//! Units: millimetres, milliwatts and seconds; the heat capacity in
//! mJ/(mm³·K).

use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};

use mitcad_fea::probe::locate;
use mitcad_fea::store::{StoredResults, decode, encode};
use mitcad_fea::vtk::thermal_vtu_at;
use mitcad_fea::{
    BodySetup, Contact, ContactKind, Control, FeaError, Mesh, Selection, SolverSettings, Stage,
    StaticSolution, ThermalCondition, ThermalKind, ThermalMaterial, ThermalProblem,
    ThermalSolution, TimeTable, TransientProblem, TransientResults, TransientSettings,
    solve_thermal, solve_transient,
};

use super::mesh::{block, block_at, join};

const COLD: f64 = 20.0;
const HOT: f64 = 100.0;

fn condition(name: &str, kind: ThermalKind) -> ThermalCondition {
    ThermalCondition {
        name: name.to_string(),
        kind,
    }
}

fn fixed(faces: &[u32], temperature: f64) -> ThermalCondition {
    condition(
        "Plate",
        ThermalKind::Temperature {
            selection: Selection::faces(faces),
            temperature,
        },
    )
}

fn convection(faces: &[u32], coefficient: f64) -> ThermalCondition {
    condition(
        "Air",
        ThermalKind::Convection {
            faces: faces.to_vec(),
            coefficient,
            ambient: COLD,
        },
    )
}

/// A study of one body starting at `start`.
fn study(
    mesh: Mesh,
    conductivity: f64,
    capacity: f64,
    conditions: Vec<ThermalCondition>,
    start: f64,
    settings: TransientSettings,
) -> TransientProblem {
    let nodes = mesh.nodes.len();
    TransientProblem {
        thermal: ThermalProblem {
            mesh,
            bodies: vec![BodySetup {
                name: "Body".to_string(),
                material: 0,
            }],
            materials: vec![ThermalMaterial {
                name: "Brass".to_string(),
                conductivity: Some(conductivity),
            }],
            conditions,
            ..ThermalProblem::default()
        },
        capacity: vec![Some(capacity)],
        start: vec![start; nodes],
        tables: Vec::new(),
        settings,
    }
}

fn steps(end: f64, step: Option<f64>) -> TransientSettings {
    TransientSettings {
        end,
        step,
        ..TransientSettings::default()
    }
}

fn solved(problem: &TransientProblem) -> ThermalSolution {
    solve_transient(problem, &SolverSettings::default(), &Control::none()).expect("solves")
}

fn over_time(solution: &ThermalSolution) -> &TransientResults {
    solution.transient.as_ref().expect("a study over time")
}

/// The temperature at a place at a time.
fn at(problem: &TransientProblem, results: &TransientResults, x: [f64; 3], time: f64) -> f64 {
    let mesh = &problem.thermal.mesh;
    let location = locate(mesh, x).expect("in the body");
    let values = results.temperature_at(time);
    mitcad_fea::element::shape(location.natural)
        .iter()
        .zip(&mesh.elements[location.element].nodes)
        .map(|(n, node)| n * values[*node])
        .sum()
}

/// Every kept temperature and the extremes of the whole time are from
/// `low` to `high`.
fn assert_in_range(results: &TransientResults, low: f64, high: f64) {
    for (time, values) in results.times.iter().zip(&results.temperature) {
        for t in values {
            assert!(
                *t >= low - 1e-6 && *t <= high + 1e-6,
                "{t} at {time} s is outside {low} to {high}"
            );
        }
    }
    assert!(
        results.lowest.temperature >= low - 1e-6,
        "{:?}",
        results.lowest
    );
    assert!(
        results.highest.temperature <= high + 1e-6,
        "{:?}",
        results.highest
    );
}

/// The heat stored is the heat brought in, within `part` of `scale`.
fn assert_balanced(results: &TransientResults, scale: f64, part: f64) {
    let brought: f64 = results.brought.iter().map(|heat| heat.heat).sum();
    assert!(
        (results.stored - brought).abs() <= part * scale,
        "stored {}, brought {brought}",
        results.stored
    );
}

/// The small body's: a cube of 10 mm, hot, in air on every face, conducting
/// so well (a Biot number of 2e-5) that it cools as one: `T∞ + (T0 − T∞)
/// exp(−t/τ)`, `τ = ρ c V/(h A)`.
const SMALL_CAPACITY: f64 = 3.5;
const SMALL_TIME: f64 = SMALL_CAPACITY * 1000.0 / (4e-3 * 600.0);

fn small_body(settings: TransientSettings) -> TransientProblem {
    study(
        block([10.0; 3], [2, 2, 2]),
        400.0,
        SMALL_CAPACITY,
        vec![convection(&[0, 1, 2, 3, 4, 5], 4e-3)],
        HOT,
        settings,
    )
}

/// The exponential at `t = τ` with steps of a quarter, an eighth and a
/// sixteenth of τ: the error falls with the square of the step (the
/// scheme's order), and one factorisation solves every step.
#[test]
fn a_small_body_cools_exponentially_with_the_order_of_the_scheme() {
    let exact = COLD + (HOT - COLD) * (-1.0_f64).exp();
    let mut errors = Vec::new();
    for count in [4.0, 8.0, 16.0] {
        let problem = small_body(steps(SMALL_TIME, Some(SMALL_TIME / count)));
        let solution = solved(&problem);
        let results = over_time(&solution);
        assert_eq!(results.steps, count as usize);
        assert_eq!(results.factorisations, 1);
        assert_eq!(results.first_order_steps, 0);
        assert!(results.completed && !results.automatic);
        errors.push((solution.temperature[0] - exact).abs());
        // What the body lost went into the air.
        assert_balanced(results, SMALL_CAPACITY * 1000.0 * (HOT - COLD), 1e-8);
        assert!(results.stored < 0.0);
        assert_in_range(results, COLD, HOT);
    }
    assert!(errors[2] < 0.01 * (HOT - COLD), "{errors:?}");
    for pair in errors.windows(2) {
        let ratio = pair[0] / pair[1];
        assert!((3.4..4.7).contains(&ratio), "{errors:?}");
    }
}

/// How long the small body takes to fall half way: `τ ln 2`, from the kept
/// times; a temperature it never has is never reached.
#[test]
fn the_time_to_reach_a_temperature() {
    let problem = small_body(steps(3.0 * SMALL_TIME, None));
    let solution = solved(&problem);
    let results = over_time(&solution);
    assert!(results.automatic);
    let exact = SMALL_TIME * 2.0_f64.ln();
    for time in results.time_to_reach(0.5 * (HOT + COLD)) {
        let time = time.expect("every place cools past it");
        assert!((time - exact).abs() < 0.01 * exact, "{time} for {exact}");
    }
    assert!(results.time_to_reach(HOT + 1.0).iter().all(Option::is_none));
    assert!(results.time_to_reach(HOT).iter().all(|t| *t == Some(0.0)));
    // The hottest is the start, the coldest the end.
    assert_eq!(results.highest.time, 0.0);
    assert!((results.lowest.time - 3.0 * SMALL_TIME).abs() < 1e-9 * SMALL_TIME);
}

/// The wall's series: `θ = Σ 4 sin ζ/(2ζ + sin 2ζ) · exp(−ζ² Fo) cos(ζ
/// x/L)`, `ζ tan ζ = Bi` (Carslaw and Jaeger, "Conduction of Heat in
/// Solids", section 3.11).
fn wall_series(biot: f64, fourier: f64, place: f64) -> f64 {
    (0..30)
        .map(|n| {
            // `ζ tan ζ` rises from 0 without bound between n π and
            // (n + ½) π, so it is the Biot number once.
            let mut low = f64::from(n) * PI;
            let mut high = low + 0.5 * PI;
            for _ in 0..100 {
                let middle = 0.5 * (low + high);
                if middle * middle.tan() < biot {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            let zeta = low;
            4.0 * zeta.sin() / (2.0 * zeta + (2.0 * zeta).sin())
                * (-zeta * zeta * fourier).exp()
                * (zeta * place).cos()
        })
        .sum()
}

/// A wall 20 mm thick at 100 °C suddenly in air at 20 °C on both faces (a
/// Biot number of 2 with half its thickness), at the center and at the
/// surface at Fourier numbers of 0.2, 0.6 and 1.5: within 1 % of the fall,
/// with a fixed step and with the automatic one.
#[test]
fn a_wall_cooled_on_both_faces_follows_its_series() {
    let (half, conductivity, capacity, h) = (10.0, 1.0, 2.0, 0.2);
    let time_of = |fourier: f64| fourier * half * half * capacity / conductivity;
    let end = time_of(1.5);
    for step in [Some(end / 120.0), None] {
        let problem = study(
            block([2.0 * half, 4.0, 4.0], [16, 1, 1]),
            conductivity,
            capacity,
            vec![convection(&[0, 1], h)],
            HOT,
            steps(end, step),
        );
        let solution = solved(&problem);
        let results = over_time(&solution);
        for fourier in [0.2, 0.6, 1.5] {
            for (x, place) in [(half, 0.0), (2.0 * half, 1.0), (0.0, 1.0)] {
                let exact =
                    COLD + (HOT - COLD) * wall_series(h * half / conductivity, fourier, place);
                let found = at(&problem, results, [x, 2.0, 2.0], time_of(fourier));
                assert!(
                    (found - exact).abs() < 0.01 * (HOT - COLD),
                    "{step:?}, Fo {fourier}, x {x}: {found} for {exact}"
                );
            }
        }
        assert_in_range(results, COLD, HOT);
        assert_balanced(results, capacity * 320.0 * (HOT - COLD), 1e-8);
    }
}

/// A coarse mesh whose face jumps, in steps a thousandth of what the heat
/// needs through an element: no place is colder than the start or hotter
/// than the face, and no heat is made or lost by keeping to it.
#[test]
fn a_step_too_short_for_the_mesh_keeps_to_the_range() {
    let problem = study(
        block([20.0, 10.0, 10.0], [4, 2, 2]),
        1.0,
        2.0,
        vec![fixed(&[0], HOT)],
        COLD,
        steps(0.2, Some(0.01)),
    );
    let solution = solved(&problem);
    let results = over_time(&solution);
    assert_eq!(results.steps, 20);
    assert_in_range(results, COLD, HOT);
    assert!(results.stored > 0.0);
    assert_balanced(results, results.stored, 1e-8);
}

/// One step of five times the small body's own time: the second-order
/// method would pass the air's temperature, so the step is of the first
/// order: `1/(1 + 5)` of the difference is left.
#[test]
fn a_step_too_long_keeps_to_the_range() {
    let problem = small_body(steps(5.0 * SMALL_TIME, Some(5.0 * SMALL_TIME)));
    let solution = solved(&problem);
    let results = over_time(&solution);
    assert_eq!((results.steps, results.first_order_steps), (1, 1));
    let exact = COLD + (HOT - COLD) / 6.0;
    assert!((solution.temperature[0] - exact).abs() < 0.01);
    assert_in_range(results, COLD, HOT);
    assert_balanced(results, SMALL_CAPACITY * 1000.0 * (HOT - COLD), 1e-8);
}

/// One step of twice the small body's own time stays in the range, 6.7 % of
/// it off: the method's stability function `(1 + (1 − 2 γ) z)/(1 − γ z)²`
/// for `e^z`, `γ = 1 − 1/√2`, at `z` = −2, by hand. The error estimate
/// says so, and that a step of a quarter is good.
#[test]
fn a_step_moderately_too_long_has_a_large_error_estimate() {
    let problem = small_body(steps(2.0 * SMALL_TIME, Some(2.0 * SMALL_TIME)));
    let solution = solved(&problem);
    let results = over_time(&solution);
    assert_eq!((results.steps, results.first_order_steps), (1, 0));
    let (gamma, z) = (1.0 - 0.5_f64.sqrt(), -2.0_f64);
    let left = (1.0 + (1.0 - 2.0 * gamma) * z) / (1.0 - gamma * z).powi(2);
    assert!((left - z.exp() + 0.067).abs() < 5e-4);
    let share = (solution.temperature[0] - COLD) / (HOT - COLD);
    assert!((share - left).abs() < 1e-3, "{share} for {left}");
    assert!((results.step_error - 0.33).abs() < 0.01);
    let short = solved(&small_body(steps(SMALL_TIME, Some(SMALL_TIME / 4.0))));
    assert!(over_time(&short).step_error < 0.02);
}

/// A long run ends in the steady analysis' temperatures, heat flux and
/// heats: with convection and heat generation, and with radiation.
#[test]
fn a_long_run_ends_in_the_steady_solution() {
    let radiating = condition(
        "Room",
        ThermalKind::Radiation {
            faces: vec![1],
            emissivity: 0.9,
            ambient: COLD,
        },
    );
    let generating = condition(
        "Losses",
        ThermalKind::HeatGeneration {
            bodies: vec![0],
            power: 0.02,
        },
    );
    for conditions in [
        vec![fixed(&[0], HOT), convection(&[1], 0.025), generating],
        vec![fixed(&[0], 400.0), radiating],
    ] {
        let problem = study(
            block([20.0, 10.0, 10.0], [4, 2, 2]),
            1.0,
            2.0,
            conditions,
            COLD,
            steps(100_000.0, None),
        );
        let solution = solved(&problem);
        let steady = solve_thermal(
            &problem.thermal,
            &SolverSettings::default(),
            &Control::none(),
        )
        .expect("solves");
        for (now, then) in solution.temperature.iter().zip(&steady.temperature) {
            assert!((now - then).abs() < 0.01, "{now} for {then}");
        }
        for (now, then) in solution.heat.iter().zip(&steady.heat) {
            assert_eq!(now.condition, then.condition);
            assert!(
                (now.heat - then.heat).abs() < 0.001 * steady.heat[0].heat.abs(),
                "{now:?} for {then:?}"
            );
        }
        assert!(steady.transient.is_none());
        let results = over_time(&solution);
        let most = results.brought.iter().map(|h| h.heat.abs()).sum::<f64>();
        assert_balanced(results, most, 1e-7);
    }
}

/// A heat flux switched off after ten seconds into a body nothing else
/// touches: it holds exactly the flux' ten seconds, evened out at the end.
#[test]
fn a_heat_flux_switched_off_leaves_its_heat() {
    let mut problem = study(
        block([20.0, 10.0, 10.0], [4, 2, 2]),
        50.0,
        2.0,
        vec![condition(
            "Heater",
            ThermalKind::HeatFlux {
                faces: vec![0],
                flux: 5.0,
            },
        )],
        COLD,
        steps(1000.0, None),
    );
    problem.tables = vec![Some(TimeTable {
        rows: vec![(0.0, 1.0), (10.0, 1.0), (10.0, 0.0)],
    })];
    let solution = solved(&problem);
    let results = over_time(&solution);
    let heat = 5.0 * 100.0 * 10.0;
    assert!(
        (results.stored - heat).abs() < 1e-6 * heat,
        "{}",
        results.stored
    );
    assert_balanced(results, heat, 1e-8);
    let even = COLD + heat / (2.0 * 2000.0);
    for t in &solution.temperature {
        assert!((t - even).abs() < 1e-3, "{t} for {even}");
    }
    assert_eq!(solution.heat[0].heat, 0.0);
    // The switch's time is a kept one, and the hottest place is the heated
    // face then.
    assert!(results.times.contains(&10.0));
    assert!((results.highest.time - 10.0).abs() < 1e-9);
    assert!(problem.thermal.mesh.nodes[results.highest.node][0] < 1e-9);
}

/// An insulated plastic block that makes heat evenly warms evenly: every
/// node by `q t/(ρ c)`, 1.667 K after a minute, on elements of 5 mm too.
#[test]
fn a_body_heated_from_inside_warms_evenly() {
    let making = condition(
        "Losses",
        ThermalKind::HeatGeneration {
            bodies: vec![0],
            power: 0.05,
        },
    );
    let problem = study(
        block([10.0; 3], [2; 3]),
        0.2,
        1.8,
        vec![making],
        COLD,
        steps(60.0, Some(0.5)),
    );
    let solution = solved(&problem);
    let results = over_time(&solution);
    for time in [2.0, 10.0, 60.0] {
        for t in results.temperature_at(time) {
            let even = COLD + 0.05 * time / 1.8;
            assert!((t - even).abs() < 1e-6, "{t} for {even} at {time} s");
        }
    }
    assert_balanced(results, 0.05 * 1000.0 * 60.0, 1e-8);
}

/// 1000 W/m² into the face of a thick plastic body on elements of 4 mm: the
/// whole face is `2 q √(t/(π k ρ c))` warmer, 14.57 K after a minute
/// (Carslaw and Jaeger, section 2.9).
#[test]
fn a_heated_face_warms_evenly() {
    let heater = condition(
        "Heater",
        ThermalKind::HeatFlux {
            faces: vec![0],
            flux: 1.0,
        },
    );
    let problem = study(
        block([20.0, 4.0, 4.0], [5, 1, 1]),
        0.2,
        1.8,
        vec![heater],
        COLD,
        steps(60.0, Some(0.5)),
    );
    let solution = solved(&problem);
    let exact = 2.0 * (60.0 / (PI * 0.2 * 1.8)).sqrt();
    let nodes = &problem.thermal.mesh.nodes;
    for (node, t) in nodes.iter().zip(&solution.temperature) {
        if node[0] < 1e-9 {
            assert!((t - COLD - exact).abs() < 0.5, "{} for {exact}", t - COLD);
        }
    }
    assert_balanced(over_time(&solution), 16.0 * 60.0, 1e-8);
}

/// A steel face that jumps from 20 to 100 °C: `k ΔT/√(π α t)` goes in
/// through it (Carslaw and Jaeger, section 2.4). The step that takes the
/// jump shows it too, not the heat its own nodes took at once, with the
/// wrong sign.
#[test]
fn the_power_after_a_jump_goes_into_the_cold_body() {
    for step in [0.05, 0.1] {
        let problem = study(
            block([40.0, 4.0, 4.0], [20, 2, 2]),
            50.0,
            3.6,
            vec![fixed(&[0], HOT)],
            COLD,
            steps(3.0 * step, Some(step)),
        );
        let solution = solved(&problem);
        let results = over_time(&solution);
        for (time, heat) in results.times.iter().zip(&results.heat).skip(1) {
            let exact = 50.0 * (HOT - COLD) / (PI * 50.0 / 3.6 * time).sqrt() * 16.0;
            let part = heat[0] / exact;
            assert!((0.6..1.2).contains(&part), "{part} at {time} s");
        }
        assert_balanced(results, results.stored, 1e-8);
    }
}

/// A plate that heats a face for five seconds and is then taken off: the
/// place is let go, and the heat it brought evens out.
#[test]
fn a_fixed_temperature_with_a_factor_of_0_lets_its_place_go() {
    let mut problem = study(
        block([20.0, 10.0, 10.0], [4, 2, 2]),
        50.0,
        2.0,
        vec![fixed(&[0], HOT)],
        COLD,
        steps(2000.0, None),
    );
    problem.tables = vec![Some(TimeTable {
        rows: vec![(0.0, 0.0), (2.0, 1.0), (5.0, 1.0), (5.0, 0.0)],
    })];
    let solution = solved(&problem);
    let results = over_time(&solution);
    // The ramp: half way from the start's temperature at a second.
    let ramp = at(&problem, results, [0.0, 5.0, 5.0], 1.0);
    assert!((ramp - 0.5 * (HOT + COLD)).abs() < 0.5, "{ramp}");
    let even = COLD + results.stored / (2.0 * 2000.0);
    assert!(even > COLD + 1.0 && even < HOT);
    for t in &solution.temperature {
        assert!((t - even).abs() < 1e-3, "{t} for {even}");
    }
    assert_balanced(results, results.stored, 1e-8);
    assert_in_range(results, COLD, HOT);
}

/// A plate that holds a face from 60 to 112 s, in typed steps of 10 s: the
/// face is at the plate's temperature until it is taken off. The last of
/// the six steps ends at 103.33 + 8.67 s, which in doubles is one rounding
/// past 112.
#[test]
fn a_fixed_temperature_holds_until_the_time_it_ends() {
    let mut problem = study(
        block([20.0, 10.0, 10.0], [4, 2, 2]),
        50.0,
        2.0,
        vec![fixed(&[0], HOT)],
        COLD,
        steps(200.0, Some(10.0)),
    );
    problem.tables = vec![Some(TimeTable {
        rows: vec![
            (0.0, 0.0),
            (60.0, 0.0),
            (60.0, 1.0),
            (112.0, 1.0),
            (112.0, 0.0),
        ],
    })];
    let solution = solved(&problem);
    let results = over_time(&solution);
    assert!(results.times.contains(&112.0), "{:?}", results.times);
    let held = at(&problem, results, [0.0, 5.0, 5.0], 112.0);
    assert!((held - HOT).abs() < 1e-6, "{held}");
    // The time constant of a bar warmed at one end is 4 L² ρc / (π² k) =
    // 6.5 s: after 52 s all of it is at the plate's temperature, and its
    // heat stays when the plate is taken off.
    let far = at(&problem, results, [20.0, 5.0, 5.0], 112.0);
    assert!((far - HOT).abs() < 0.5, "{far}");
    let heat = 2.0 * 2000.0 * (HOT - COLD);
    assert!(
        (results.stored - heat).abs() < 5e-3 * heat,
        "{}",
        results.stored
    );
}

/// Two blocks bonded on meshes that do not match, one hot and one cold and
/// nothing else: the heat passes between them and none is made, at a step
/// too short for the mesh as well.
#[test]
fn bonded_bodies_share_their_heat() {
    for end in [0.01, 2000.0] {
        let mesh = join(vec![
            block_at([0.0; 3], [10.0; 3], [2, 2, 2]),
            block_at([0.0, 0.0, 10.0], [10.0; 3], [3, 3, 2]),
        ]);
        let start: Vec<f64> = mesh
            .node_bodies()
            .iter()
            .map(|body| if *body == 0 { COLD } else { HOT })
            .collect();
        let mut problem = study(mesh, 5.0, 2.0, Vec::new(), COLD, steps(end, None));
        problem.start = start;
        problem.thermal.bodies.push(BodySetup {
            name: "Upper".to_string(),
            material: 0,
        });
        problem.thermal.contacts = vec![Contact {
            name: "Glue".to_string(),
            kind: ContactKind::Bonded,
            sides: [vec![5], vec![10]],
            tolerance: 0.1,
            conductance: None,
        }];
        let solution = solved(&problem);
        let results = over_time(&solution);
        assert!(results.stored.abs() < 1e-6 * 2000.0 * (HOT - COLD));
        assert_in_range(results, COLD, HOT);
        if end > 1.0 {
            for t in &solution.temperature {
                assert!((t - 0.5 * (HOT + COLD)).abs() < 0.01, "{t}");
            }
        }
    }
}

/// Two blocks that touch through a joint of 0.5 mW/(mm²·K), one hot and one
/// cold and nothing else, conducting so well that each has one temperature:
/// their difference falls as `exp(−t/τ)`, `τ = ρ c V/(2 h A)` = 20 s, about
/// their mean.
#[test]
fn a_joints_conductance_evens_two_blocks_out() {
    let mesh = join(vec![
        block_at([0.0; 3], [10.0; 3], [2, 2, 2]),
        block_at([0.0, 0.0, 10.0], [10.0; 3], [3, 3, 2]),
    ]);
    let of_body = mesh.node_bodies();
    let start: Vec<f64> = of_body
        .iter()
        .map(|body| if *body == 0 { COLD } else { HOT })
        .collect();
    let time = 2.0 * 1000.0 / (2.0 * 0.5 * 100.0);
    let mut problem = study(
        mesh,
        1e5,
        2.0,
        Vec::new(),
        COLD,
        steps(time, Some(time / 50.0)),
    );
    problem.start = start;
    problem.thermal.bodies.push(BodySetup {
        name: "Upper".to_string(),
        material: 0,
    });
    problem.thermal.contacts = vec![Contact {
        name: "Joint".to_string(),
        kind: ContactKind::Bonded,
        sides: [vec![5], vec![10]],
        tolerance: 0.1,
        conductance: Some(0.5),
    }];
    let solution = solved(&problem);
    let half = 0.5 * (HOT - COLD) * (-1.0_f64).exp();
    for (t, body) in solution.temperature.iter().zip(&of_body) {
        let sign = if *body == 0 { -1.0 } else { 1.0 };
        let exact = 0.5 * (HOT + COLD) + sign * half;
        assert!((t - exact).abs() < 0.1, "{t} for {exact}");
    }
}

/// A body whose faces radiate over time against its closed form
/// (mitcad#6634), conducting so well that it stays even. At 800 K toward
/// empty space `C T' = −ε σ A T⁴` gives `1/T³ = 1/T0³ + 3 ε σ A t / C`; in a
/// furnace at `F` = 1073 K from 293 K the time to `T` is `C / (4 ε σ A F³)
/// (φ(T) − φ(T0))` with `φ = ln((F + T) / (F − T)) + 2 atan(T / F)`. Forty
/// steps of the scheme are off by 0.032 and 0.003 K (worked out apart).
#[test]
fn a_radiating_body_follows_its_closed_form() {
    let zero = mitcad_fea::thermal::ABSOLUTE_ZERO_CELSIUS;
    let (capacity, area) = (3.6 * 1000.0, 600.0);
    let after = |start: f64, outside: f64, emissivity: f64, time: f64| {
        let problem = study(
            block([10.0; 3], [2, 2, 2]),
            1e5,
            3.6,
            vec![condition(
                "Glow",
                ThermalKind::Radiation {
                    faces: (0..6).collect(),
                    emissivity,
                    ambient: outside + zero,
                },
            )],
            start + zero,
            steps(time, Some(time / 40.0)),
        );
        solved(&problem)
    };
    let rate =
        |emissivity: f64| emissivity * mitcad_fea::thermal::STEFAN_BOLTZMANN * area / capacity;

    let (start, time) = (800.0_f64, 400.0);
    let exact = (start.powi(-3) + 3.0 * rate(1.0) * time).powf(-1.0 / 3.0);
    let cooled = after(start, 0.0, 1.0, time);
    for t in &cooled.temperature {
        assert!(
            (t - zero - exact).abs() < 0.1,
            "{} K for {exact} K",
            t - zero
        );
    }
    // The heat gone is the capacity's.
    assert_balanced(over_time(&cooled), capacity * (start - exact), 1e-6);

    let (start, furnace, end) = (293.15_f64, 1073.15_f64, 900.0_f64);
    let phi = |t: f64| ((furnace + t) / (furnace - t)).ln() + 2.0 * (t / furnace).atan();
    let time = (phi(end) - phi(start)) / (4.0 * rate(0.8) * furnace.powi(3));
    for t in &after(start, furnace, 0.8, time).temperature {
        assert!((t - zero - end).abs() < 0.05, "{} K for {end} K", t - zero);
    }
}

/// A run cancelled on the way gives the steps solved; one cancelled before
/// the first gives none.
#[test]
fn a_cancelled_run_keeps_its_steps() {
    let problem = small_body(steps(SMALL_TIME, Some(SMALL_TIME / 40.0)));
    let flag = AtomicBool::new(false);
    let progress = |stage: Stage, part: f64| {
        if stage == Stage::Solve && part > 0.29 {
            flag.store(true, Ordering::Relaxed);
        }
    };
    let control = Control::none().with_cancel(&flag).with_progress(&progress);
    let solution =
        solve_transient(&problem, &SolverSettings::default(), &control).expect("the steps solved");
    let results = over_time(&solution);
    assert!(!results.completed);
    assert_eq!(results.steps, 12);
    assert_eq!(results.end, SMALL_TIME);
    let last = results.times.last().copied().expect("a time");
    assert!((last - 0.3 * SMALL_TIME).abs() < 1e-9 * SMALL_TIME);
    assert_eq!(
        solve_transient(&problem, &SolverSettings::default(), &control),
        Err(FeaError::Cancelled)
    );
}

/// The results file holds the study over time; a cut one is refused. A
/// time's solution has its temperatures, its heat flux and its heats, and
/// its VTK file says the time.
#[test]
fn the_results_file_and_a_chosen_time() {
    let problem = small_body(steps(SMALL_TIME, Some(SMALL_TIME / 4.0)));
    let solution = solved(&problem);
    let stored = StoredResults {
        key: "over time".to_string(),
        mesh: problem.thermal.mesh.clone(),
        bodies: vec!["Body".to_string()],
        mesh_info: String::new(),
        solution: StaticSolution {
            cases: Vec::new(),
            method: solution.method,
            dofs: solution.dofs,
            memory: solution.memory,
            device: solution.device.clone(),
            gpu_full: solution.gpu_full.clone(),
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
    let bytes = encode(&stored);
    assert_eq!(decode(&bytes).expect("reads"), stored);
    for cut in [bytes.len() - 1, bytes.len() - 5000] {
        assert!(matches!(decode(&bytes[..cut]), Err(FeaError::Damaged(_))));
    }

    let results = over_time(&solution);
    let mesh = &problem.thermal.mesh;
    let end = results
        .solution_at(mesh, &solution, SMALL_TIME)
        .expect("the end");
    assert_eq!(end.temperature, solution.temperature);
    assert_eq!(end.flux, solution.flux);
    assert_eq!(end.heat, solution.heat);
    let early = results
        .solution_at(mesh, &solution, 0.125 * SMALL_TIME)
        .expect("half of the first step");
    let mean = 0.5 * (results.temperature[0][0] + results.temperature[1][0]);
    assert!((early.temperature[0] - mean).abs() < 1e-9);
    let text = thermal_vtu_at(mesh, &early, "mm, °C, W/m²", Some(125.0));
    assert!(text.contains("at 125 s; units: mm, °C, W/m²"), "{text}");
}
