// SPDX-License-Identifier: MIT
//! Thermal studies over time without a kernel (mitcad#6152): the file
//! form, the checks in words, a material's heat capacity, a small block
//! cooling as the exponential in the model's units, a study that starts
//! from a steady one's temperatures, the time a thermal stress study takes,
//! a cancelled solve, and the results key.

use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::json;

use super::super::problem::{BodyInput, BodyMesh};
use super::super::tests::{FACES, block};
use super::super::thermal::solve_thermal_meshed;
use super::*;
use mitcad_fea::{Stage, ThermalMaterial};

/// A block of 10 mm, hot, in air on every face.
fn cooling() -> SimulationStudy {
    serde_json::from_value(json!({
        "name": "Cooling",
        "kind": "thermal",
        "bodies": [{"body": "F1.b0"}],
        "thermal": [
            {"name": "Air", "faces": FACES, "type": "convection",
             "coefficient": 4.0, "ambient": 20.0}
        ],
        "over_time": {"end": 1500.0, "start": 100.0}
    }))
    .unwrap()
}

fn body(size: f64) -> BodyInput {
    BodyInput {
        name: "Block".to_owned(),
        material: mitcad_fea::Material {
            name: "Brass".to_owned(),
            youngs_modulus: Some(100_000.0),
            poisson_ratio: Some(0.3),
            density: Some(8.5e-9),
            yield_strength: None,
        },
        mesh: BodyMesh {
            mesh: block([size; 3], [2, 2, 2]),
            faces: FACES.iter().map(|f| f.parse().unwrap()).collect(),
            ..BodyMesh::default()
        },
    }
}

/// The study's inputs with a heat capacity of 3.5 mJ/(mm³·K), as the
/// document makes them.
fn inputs(study: &SimulationStudy) -> ThermalInputs {
    ThermalInputs {
        bodies: vec!["F1.b0".parse().unwrap()],
        materials: vec![ThermalMaterial {
            name: "Brass".to_owned(),
            conductivity: Some(400.0),
        }],
        expansion: vec![Some(2e-5)],
        conditions: study.thermal.clone(),
        transient: over_time(study).map(|settings| TransientInputs {
            settings: settings.clone(),
            capacity: vec![Some(3.5)],
            start: None,
            until: None,
        }),
        ..ThermalInputs::default()
    }
}

fn solved(study: &SimulationStudy, inputs: &ThermalInputs) -> Result<StoredResults, String> {
    solve_thermal_meshed(
        study,
        "key".to_owned(),
        vec![body(10.0)],
        String::new(),
        inputs,
        &Control::none(),
    )
}

#[test]
fn the_file_form_reads_and_writes_back() {
    let mut study = cooling();
    study.thermal[0].time_table = vec![[0.0, 1.0], [60.0, 1.0], [60.0, 0.0]];
    study.check().unwrap();
    let written = serde_json::to_value(&study).unwrap();
    assert_eq!(written["over_time"], json!({"end": 1500.0, "start": 100.0}));
    assert_eq!(
        written["thermal"][0]["time_table"],
        json!([[0.0, 1.0], [60.0, 1.0], [60.0, 0.0]])
    );
    let again: SimulationStudy = serde_json::from_value(written).unwrap();
    assert_eq!(again, study);
    // A steady study writes neither.
    study.over_time = None;
    study.thermal[0].time_table.clear();
    let written = serde_json::to_value(&study).unwrap();
    assert!(written.get("over_time").is_none());
    assert!(written["thermal"][0].get("time_table").is_none());
}

#[test]
fn checks_refuse_in_words() {
    let refused = |change: &dyn Fn(&mut SimulationStudy)| {
        let mut study = cooling();
        change(&mut study);
        study.check().expect_err("refused")
    };
    fn settings(study: &mut SimulationStudy) -> &mut StudyOverTime {
        study.over_time.as_mut().unwrap()
    }
    assert_eq!(
        refused(&|s| settings(s).end = 0.0),
        "Cooling: the end time must be above 0"
    );
    assert_eq!(
        refused(&|s| settings(s).step = Some(0.0)),
        "Cooling: the time step must be above 0"
    );
    assert_eq!(
        refused(&|s| settings(s).step = Some(1e-6)),
        "Cooling: the time step is too short for the end time: at most a million steps"
    );
    assert_eq!(
        refused(&|s| settings(s).start = Some(-300.0)),
        "Cooling: the starting temperature must be above absolute zero"
    );
    assert_eq!(
        refused(&|s| settings(s).start_study = Some("Heat".to_owned())),
        "Cooling: the bodies start either from one temperature or from a thermal study's"
    );
    assert_eq!(
        refused(&|s| {
            settings(s).start = None;
            settings(s).start_study = Some("Cooling".to_owned());
        }),
        "Cooling: a study cannot start from its own result"
    );
    assert_eq!(
        refused(&|s| s.thermal[0].time_table = vec![[5.0, 1.0], [1.0, 1.0]]),
        "Cooling: Air: the times of its table must rise"
    );
    assert_eq!(
        refused(&|s| s.thermal[0].time_table = vec![[5.0, -1.0]]),
        "Cooling: Air: the times and factors of its table must be numbers from 0 up"
    );
    assert_eq!(
        refused(&|s| {
            s.thermal[0].kind = ThermalSpec::Radiation {
                emissivity: 0.8,
                ambient: 20.0,
            };
            s.thermal[0].time_table = vec![[0.0, 1.0], [5.0, 2.0]];
        }),
        "Cooling: Air: its emissivity times its largest factor must be at most 1"
    );
    assert_eq!(
        refused(&|s| {
            s.kind = StudyKind::Static;
            s.thermal.clear();
        }),
        "Cooling: only a thermal study goes over time"
    );
    let stress: SimulationStudy = serde_json::from_value(json!({
        "name": "Stress", "kind": "thermal_stress", "bodies": [{"body": "F1.b0"}],
        "temperatures": {"uniform": 50.0, "time": 10.0}
    }))
    .unwrap();
    assert_eq!(
        stress.check().expect_err("refused"),
        "Stress: one temperature for every body has no time; take a thermal study's temperatures"
    );
}

/// The heat capacity per volume of steel: 7.85 g/cm³ × 486 J/(kg·K) is
/// 3.815 J/(cm³·K), numerically the solver's mJ/(mm³·K).
#[test]
fn the_heat_capacity_of_a_material() {
    let mut steel: crate::material::Material =
        serde_json::from_value(json!({"id": "custom1", "name": "Steel", "density": 7.85})).unwrap();
    assert_eq!(
        heat_capacity(&steel),
        Err("specific heat not given for Steel".to_owned())
    );
    steel.properties.specific_heat = Some(486.0);
    assert!((heat_capacity(&steel).unwrap() - 3.8151).abs() < 1e-9);
    steel.density = 0.0;
    assert_eq!(
        heat_capacity(&steel),
        Err("density not given for Steel".to_owned())
    );
}

/// τ = ρ c V/(h A) = 3.5e6 J/(m³·K) × 10 mm/6 / 4 W/(m²·K).
const TAU: f64 = 3.5e6 * 0.01 / 6.0 / 4.0;

#[test]
fn a_block_cools_as_the_exponential() {
    let study = cooling();
    let results = solved(&study, &inputs(&study)).expect("solves");
    assert!(!over_time_stopped(&results));
    let thermal = results.thermal.as_ref().unwrap();
    let exact = 20.0 + 80.0 * (-1500.0_f64 / TAU).exp();
    for t in &thermal.temperature {
        assert!((t - exact).abs() < 0.5, "{t} for {exact}");
    }
    let transient = thermal.transient.as_ref().unwrap();
    assert!(transient.automatic && transient.completed);
    assert_eq!(transient.times.last(), Some(&1500.0));
}

/// A block at the steady study's 80 °C, its conditions then the study's
/// own: at a tiny time it is still there.
#[test]
fn a_study_starts_from_a_steady_ones_temperatures() {
    let mut study = cooling();
    study.over_time = Some(StudyOverTime {
        end: 0.01,
        step: None,
        start: None,
        start_study: Some("Warm".to_owned()),
    });
    let mut inputs = inputs(&study);
    let mut warm = inputs.clone();
    warm.transient = None;
    warm.conditions = serde_json::from_value(json!([
        {"name": "Plate", "faces": ["F1:left"], "type": "temperature", "temperature": 80.0}
    ]))
    .unwrap();
    inputs.transient.as_mut().unwrap().start = Some(Box::new(warm));
    let results = solved(&study, &inputs).expect("solves");
    let transient = results.thermal.unwrap().transient.unwrap();
    for t in &transient.temperature[0] {
        assert!((t - 80.0).abs() < 1e-6, "{t}");
    }
}

/// A free block expands by its temperature at the chosen time, and keeps
/// only that time's temperatures.
#[test]
fn a_thermal_stress_study_takes_a_chosen_time() {
    let source = cooling();
    let study: SimulationStudy = serde_json::from_value(json!({
        "name": "Stress", "kind": "thermal_stress", "bodies": [{"body": "F1.b0"}],
        "supports": [
            {"name": "X", "faces": ["F1:left"], "type": "frictionless"},
            {"name": "Y", "faces": ["F1:front"], "type": "frictionless"},
            {"name": "Z", "faces": ["F1:bottom"], "type": "frictionless"}
        ],
        "temperatures": {"study": "Cooling", "time": 750.0, "reference": 20.0}
    }))
    .unwrap();
    study.check().unwrap();
    let mut inputs = inputs(&source);
    inputs.transient.as_mut().unwrap().until = Some(750.0);
    let results = solved(&study, &inputs).expect("solves");
    let thermal = results.thermal.as_ref().unwrap();
    assert!(thermal.transient.is_none());
    let exact = 20.0 + 80.0 * (-750.0_f64 / TAU).exp();
    assert!((thermal.temperature[0] - exact).abs() < 0.5);
    let moved = results.solution.cases[0]
        .displacement
        .iter()
        .map(|u| u[0])
        .fold(0.0, f64::max);
    let expected = 2e-5 * 80.0 * (-750.0_f64 / TAU).exp() * 10.0;
    assert!(
        (moved - expected).abs() < 0.01 * expected,
        "{moved} {expected}"
    );
}

/// Cancelled on the way: a thermal study keeps the steps solved and is
/// solved again; a thermal stress study has nothing to show.
#[test]
fn a_cancelled_solve_keeps_its_steps() {
    let mut study = cooling();
    study.over_time.as_mut().unwrap().step = Some(100.0);
    let flag = AtomicBool::new(false);
    let progress = |stage: Stage, part: f64| {
        if stage == Stage::Solve && part > 0.4 {
            flag.store(true, Ordering::Relaxed);
        }
    };
    let control = Control::none().with_cancel(&flag).with_progress(&progress);
    let results = solve_thermal_meshed(
        &study,
        "key".to_owned(),
        vec![body(10.0)],
        String::new(),
        &inputs(&study),
        &control,
    )
    .expect("the steps solved");
    assert!(over_time_stopped(&results));
    let transient = results.thermal.unwrap().transient.unwrap();
    assert_eq!(transient.steps, 7);
}

#[test]
fn the_key_follows_the_capacities_and_the_starting_study() {
    let study = cooling();
    let inputs = inputs(&study).transient.unwrap();
    let key = over_time_key("base", &inputs, None);
    assert_eq!(over_time_key("base", &inputs, None), key);
    assert_ne!(over_time_key("other", &inputs, None), key);
    assert_ne!(over_time_key("base", &inputs, Some("warm")), key);
    let mut heavier = inputs.clone();
    heavier.capacity = vec![Some(3.6)];
    assert_ne!(over_time_key("base", &heavier, None), key);
}
