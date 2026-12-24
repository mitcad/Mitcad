// SPDX-License-Identifier: MIT
//! Thermal and thermal stress studies without a kernel (mitcad#3277): the
//! file form, the checks, studies on plain-data meshes solved through
//! `mitcad-fea` (a wall with convection in W/m² and W, a bar heated free
//! and through a thermal study's conditions) and the results key.

use serde_json::json;

use super::super::problem::{BodyInput, BodyMesh};
use super::super::tests::{FACES, block};
use super::super::{SimulationStudy, StudyKind};
use super::*;
use mitcad_fea::{Control, Material, ThermalMaterial};

/// A wall, its left face hot, its right face cooled by air.
fn thermal_json() -> serde_json::Value {
    json!({
        "name": "Heat",
        "kind": "thermal",
        "bodies": [{"body": "F1.b0"}],
        "thermal": [
            {"name": "Hot", "faces": ["F1:left"], "type": "temperature", "temperature": 100.0},
            {"name": "Air", "faces": ["F1:right"], "type": "convection",
             "coefficient": 25.0, "ambient": 20.0}
        ]
    })
}

fn thermal_study() -> SimulationStudy {
    serde_json::from_value(thermal_json()).unwrap()
}

/// A bar on three symmetry planes, heated.
fn stress_json() -> serde_json::Value {
    json!({
        "name": "Expansion",
        "kind": "thermal_stress",
        "bodies": [{"body": "F1.b0"}],
        "supports": [
            {"name": "X", "faces": ["F1:left"], "type": "frictionless"},
            {"name": "Y", "faces": ["F1:front"], "type": "frictionless"},
            {"name": "Z", "faces": ["F1:bottom"], "type": "frictionless"}
        ],
        "temperatures": {"uniform": 120.0}
    })
}

fn stress_study() -> SimulationStudy {
    serde_json::from_value(stress_json()).unwrap()
}

fn steel() -> Material {
    Material {
        name: "Steel".to_owned(),
        youngs_modulus: Some(210_000.0),
        poisson_ratio: Some(0.3),
        density: Some(7.85e-9),
        yield_strength: Some(250.0),
    }
}

fn body(size: [f64; 3], n: [usize; 3]) -> BodyInput {
    BodyInput {
        name: "Bar".to_owned(),
        material: steel(),
        mesh: BodyMesh {
            mesh: block(size, n),
            faces: FACES.iter().map(|f| f.parse().unwrap()).collect(),
            ..BodyMesh::default()
        },
    }
}

fn inputs(conductivity: Option<f64>, conditions: Vec<StudyThermal>) -> ThermalInputs {
    ThermalInputs {
        bodies: vec!["F1.b0".parse().unwrap()],
        materials: vec![ThermalMaterial {
            name: "Steel".to_owned(),
            conductivity,
        }],
        expansion: vec![Some(12e-6)],
        conditions,
        ..ThermalInputs::default()
    }
}

#[test]
fn the_file_form_reads_and_writes_back() {
    let study = thermal_study();
    assert_eq!(study.kind, StudyKind::Thermal);
    study.check().unwrap();
    match &study.thermal[1].kind {
        ThermalSpec::Convection {
            coefficient,
            ambient,
        } => assert_eq!((*coefficient, *ambient), (25.0, 20.0)),
        other => panic!("{other:?}"),
    }
    let written = serde_json::to_value(&study).unwrap();
    assert_eq!(written["kind"], "thermal");
    assert_eq!(written["thermal"], thermal_json()["thermal"]);
    let again: SimulationStudy = serde_json::from_value(written).unwrap();
    assert_eq!(again, study);
    // Every kind of condition.
    let all: SimulationStudy = serde_json::from_value(json!({
        "name": "All", "kind": "thermal", "bodies": [{"body": "F1.b0"}],
        "thermal": [
            {"name": "T", "edges": ["E{F1:left|F1:top}"], "type": "temperature", "temperature": 5.0},
            {"name": "Q", "faces": ["F1:top"], "type": "heat_flux", "flux": 1500.0},
            {"name": "G", "type": "heat_generation", "power": 1e6, "bodies": ["F1.b0"]},
            {"name": "R", "faces": ["F1:back"], "type": "radiation", "emissivity": 0.9, "ambient": 20.0}
        ]
    }))
    .unwrap();
    all.check().unwrap();
    assert_eq!(all.thermal[2].kind.type_name(), "heat_generation");
    assert_eq!(all.thermal[2].bodies.len(), 1);
    // A thermal stress study: the reference temperature 20 °C unless given.
    let stress = stress_study();
    stress.check().unwrap();
    let temperatures = stress.temperatures.as_ref().unwrap();
    assert_eq!(temperatures.reference, DEFAULT_REFERENCE);
    assert_eq!(temperatures.uniform, Some(120.0));
    let written = serde_json::to_value(&stress).unwrap();
    assert_eq!(written["kind"], "thermal_stress");
    assert_eq!(
        written["temperatures"],
        json!({"uniform": 120.0, "reference": 20.0})
    );
    // A static study's file form has no thermal parts.
    let plain = SimulationStudy::new("Plain", Vec::new());
    let written = serde_json::to_value(&plain).unwrap();
    assert!(written.get("thermal").is_none() && written.get("temperatures").is_none());
}

#[test]
fn checks_refuse_in_words() {
    let refused = |json: serde_json::Value| {
        let study: SimulationStudy = serde_json::from_value(json).unwrap();
        study.check().unwrap_err()
    };
    let mut with_support = thermal_json();
    with_support["supports"] = json!([{"name": "W", "faces": ["F1:left"], "type": "fixed"}]);
    assert_eq!(
        refused(with_support),
        "Heat: a thermal study takes no supports, loads or load cases"
    );
    let mut static_heat = thermal_json();
    static_heat["kind"] = json!("static");
    assert_eq!(
        refused(static_heat),
        "Heat: only a thermal study takes thermal conditions"
    );
    let mut without = stress_json();
    without.as_object_mut().unwrap().remove("temperatures");
    assert_eq!(
        refused(without),
        "Expansion: a thermal stress study needs its temperatures: a thermal study's or one for every body"
    );
    let mut both = stress_json();
    both["temperatures"] = json!({"uniform": 50.0, "study": "Heat"});
    assert_eq!(
        refused(both),
        "Expansion: the temperatures come either from a thermal study or are one for every body"
    );
    let mut itself = stress_json();
    itself["temperatures"] = json!({"study": "Expansion"});
    assert_eq!(
        refused(itself),
        "Expansion: a study cannot take the temperatures of itself"
    );
    let condition = |value: serde_json::Value| {
        let mut study = thermal_json();
        study["thermal"][1] = value;
        refused(study)
    };
    assert_eq!(
        condition(
            json!({"name": "Air", "faces": ["F1:right"], "type": "radiation",
                          "emissivity": 2.0, "ambient": 20.0})
        ),
        "Heat: Air: its emissivity must be above 0 and at most 1"
    );
    assert_eq!(
        condition(
            json!({"name": "Air", "edges": ["E{F1:right|F1:top}"], "type": "convection",
                          "coefficient": 25.0, "ambient": 20.0})
        ),
        "Heat: Air: it takes faces or bodies only"
    );
    assert_eq!(
        condition(json!({"name": "Air", "type": "radiation", "emissivity": 0.9, "ambient": 20.0})),
        "Heat: Air: it names no face or body"
    );
    assert_eq!(
        condition(
            json!({"name": "Air", "type": "convection", "coefficient": 25.0, "ambient": 20.0,
                          "bodies": ["F9.b0"]})
        ),
        "Heat: Air: it names a body that is not in the study"
    );
    assert_eq!(
        condition(
            json!({"name": "Air", "faces": ["F1:right"], "type": "heat_flux", "flux": 1.0,
                          "bodies": ["F1.b0"]})
        ),
        "Heat: Air: only a heat generation, a convection or a radiation names bodies"
    );
    assert_eq!(
        condition(
            json!({"name": "Air", "faces": ["F1:right"], "type": "heat_generation",
                          "power": 5.0})
        ),
        "Heat: Air: heat generation acts in bodies, not on faces"
    );
    assert_eq!(
        condition(
            json!({"name": "Air", "type": "heat_generation", "power": 5.0,
                          "bodies": ["F9.b0"]})
        ),
        "Heat: Air: it names a body that is not in the study"
    );
    assert_eq!(
        condition(json!({"name": "Hot", "faces": ["F1:right"], "type": "heat_flux", "flux": 1.0})),
        "Heat: thermal condition Hot is listed more than once"
    );
    assert_eq!(
        condition(
            json!({"name": "Air", "faces": ["F1:right"], "type": "convection",
                          "coefficient": 25.0, "ambient": -300.0})
        ),
        "Heat: Air: its ambient temperature must be above absolute zero"
    );
}

/// The wall of the solver's test in the model's units: 1 W/(m·K), 25
/// W/(m²·K): 1333.3 W/m² through it, 0.13333 W through its 100 mm².
#[test]
fn a_thermal_study_on_meshes_is_solved_in_watts() {
    let study = thermal_study();
    let results = solve_thermal_meshed(
        &study,
        "key".to_owned(),
        vec![body([20.0, 10.0, 10.0], [2, 1, 1])],
        String::new(),
        &inputs(Some(1.0), study.thermal.clone()),
        &Control::none(),
    )
    .expect("solves");
    assert!(results.solution.cases.is_empty());
    let thermal = results.thermal.as_ref().expect("thermal results");
    let flux = 80.0 / (20.0 / 1.0 + 1.0 / 0.025);
    for (x, t) in results.mesh.nodes.iter().zip(&thermal.temperature) {
        assert!((t - (100.0 - flux * x[0])).abs() < 1e-8, "{x:?} {t}");
    }
    let (_, largest) = thermal.max_flux(&results.mesh);
    assert!((largest * SOLVER_FLUX_TO_W_M2 - 1_333.333_333).abs() < 1e-3);
    let heat_in = thermal.heat[0].heat * SOLVER_HEAT_TO_W;
    assert!((heat_in - 0.133_333_333).abs() < 1e-8, "{heat_in}");
    assert!((thermal.heat[1].heat * SOLVER_HEAT_TO_W + heat_in).abs() < 1e-9);
    // Without the conductivity: refused in words.
    let refused = solve_thermal_meshed(
        &study,
        "key".to_owned(),
        vec![body([20.0, 10.0, 10.0], [2, 1, 1])],
        String::new(),
        &inputs(None, study.thermal.clone()),
        &Control::none(),
    )
    .unwrap_err();
    assert_eq!(refused, "thermal conductivity not given for Steel");
}

/// A bar heated evenly on three symmetry planes expands without stress;
/// heated through a thermal study's conditions (120 °C at both ends)
/// too, and its temperatures come with its results.
#[test]
fn a_thermal_stress_study_expands_its_bodies() {
    let study = stress_study();
    let results = solve_thermal_meshed(
        &study,
        "key".to_owned(),
        vec![body([100.0, 10.0, 10.0], [4, 1, 1])],
        String::new(),
        &inputs(None, Vec::new()),
        &Control::none(),
    )
    .expect("solves");
    assert!(results.thermal.is_none());
    let case = &results.solution.cases[0];
    let strain = 12e-6 * (120.0 - 20.0);
    for (x, u) in results.mesh.nodes.iter().zip(&case.displacement) {
        assert!((u[0] - strain * x[0]).abs() < 1e-10, "{x:?} {u:?}");
    }
    let (_, stress) = case.max_von_mises(&results.mesh);
    assert!(stress < 1e-6, "{stress}");

    let mut from_study = study.clone();
    from_study.temperatures = Some(StudyTemperatures {
        study: Some("Heat".to_owned()),
        uniform: None,
        time: None,
        reference: 20.0,
    });
    // Both ends at 120 °C: the thermal study's temperatures are 120 °C
    // everywhere, which the three symmetry planes leave free of stress (a
    // gradient along the bar would bend its cross-sections, which the
    // plane at its end keeps flat).
    let conditions: Vec<StudyThermal> = serde_json::from_value(json!([
        {"name": "Left", "faces": ["F1:left"], "type": "temperature", "temperature": 120.0},
        {"name": "Right", "faces": ["F1:right"], "type": "temperature", "temperature": 120.0}
    ]))
    .unwrap();
    let results = solve_thermal_meshed(
        &from_study,
        "key".to_owned(),
        vec![body([100.0, 10.0, 10.0], [4, 1, 1])],
        String::new(),
        &inputs(Some(50.0), conditions),
        &Control::none(),
    )
    .expect("solves");
    let thermal = results.thermal.as_ref().expect("its temperatures");
    let ((_, low), (_, high)) = thermal.temperature_range();
    assert!((low - 120.0).abs() < 1e-9 && (high - 120.0).abs() < 1e-9);
    let case = &results.solution.cases[0];
    for (x, u) in results.mesh.nodes.iter().zip(&case.displacement) {
        assert!((u[0] - strain * x[0]).abs() < 1e-9, "{x:?} {u:?}");
    }
    let (_, stress) = case.max_von_mises(&results.mesh);
    assert!(stress < 1e-5, "{stress}");
    // Without the expansion: refused in words.
    let mut no_expansion = inputs(None, Vec::new());
    no_expansion.expansion = vec![None];
    let refused = solve_thermal_meshed(
        &study,
        "key".to_owned(),
        vec![body([100.0, 10.0, 10.0], [1, 1, 1])],
        String::new(),
        &no_expansion,
        &Control::none(),
    )
    .unwrap_err();
    assert_eq!(
        refused,
        "coefficient of thermal expansion not given for Steel"
    );
}

#[test]
fn the_thermal_key_follows_its_inputs() {
    let base = "0123456789abcdef0123456789abcdef";
    let first = inputs(Some(1.0), thermal_study().thermal);
    let key = thermal_key(base, &first, None);
    assert_eq!(key.len(), 32);
    assert_eq!(key, thermal_key(base, &first, None));
    let mut other = first.clone();
    other.materials[0].conductivity = Some(2.0);
    assert_ne!(key, thermal_key(base, &other, None));
    let mut other = first.clone();
    other.expansion[0] = None;
    assert_ne!(key, thermal_key(base, &other, None));
    let mut other = first.clone();
    other.conditions.pop();
    assert_ne!(key, thermal_key(base, &other, None));
    assert_ne!(key, thermal_key(base, &first, Some("source")));
    assert_ne!(key, thermal_key("another", &first, None));
    // The contacts the heat crosses and their conductances (mitcad#3332).
    let mut other = first.clone();
    other.contacts = serde_json::from_value(json!([
        {"name": "Glue", "sides": [["F1:top"], ["F2:bottom"]], "conductance": 1000.0}
    ]))
    .unwrap();
    let bonded = thermal_key(base, &other, None);
    assert_ne!(key, bonded);
    other.contacts[0].conductance = Some(2000.0);
    assert_ne!(bonded, thermal_key(base, &other, None));
}

/// Two blocks 10 mm high stacked along z (each 10 × 10 mm across, the
/// upper one meshed finer), bonded where they meet: the lower one's bottom
/// at 0 °C, the upper one's top at 100 °C, conductivities 10 and 40
/// W/(m·K). Perfectly bonded they conduct in series, 80 000 W/m² (8 W
/// through 100 mm²); with a contact conductance of 4000 W/(m²·K) its
/// resistance adds, 66 667 W/m² (mitcad#3332).
#[test]
fn bonded_bodies_of_a_thermal_study_conduct_through_their_contact() {
    let study: SimulationStudy = serde_json::from_value(json!({
        "name": "Stack",
        "kind": "thermal",
        "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}],
        "thermal": [
            {"name": "Cold", "faces": ["F1:bottom"], "type": "temperature", "temperature": 0.0},
            {"name": "Hot", "faces": ["F2:top"], "type": "temperature", "temperature": 100.0}
        ],
        "contacts": [{"name": "Glue", "sides": [["F1:top"], ["F2:bottom"]]}]
    }))
    .unwrap();
    study.check().expect("valid");
    let stacked = |feature: &str, z: f64, n: [usize; 3]| {
        let mut mesh = block([10.0, 10.0, 10.0], n);
        for node in &mut mesh.nodes {
            node[2] += z;
        }
        BodyInput {
            name: feature.to_owned(),
            material: steel(),
            mesh: BodyMesh {
                mesh,
                faces: FACES
                    .iter()
                    .map(|f| f.replace("F1", feature).parse().unwrap())
                    .collect(),
                ..BodyMesh::default()
            },
        }
    };
    let solve = |study: &SimulationStudy| {
        let inputs = ThermalInputs {
            bodies: vec!["F1.b0".parse().unwrap(), "F2.b0".parse().unwrap()],
            materials: [10.0, 40.0]
                .map(|k| ThermalMaterial {
                    name: format!("Conductivity {k}"),
                    conductivity: Some(k),
                })
                .to_vec(),
            expansion: vec![None, None],
            conditions: study.thermal.clone(),
            contacts: study.contacts.clone(),
            contact_tolerance: study.contact_tolerance,
            ..ThermalInputs::default()
        };
        let results = solve_thermal_meshed(
            study,
            "key".to_owned(),
            vec![
                stacked("F1", 0.0, [2, 2, 2]),
                stacked("F2", 10.0, [3, 3, 2]),
            ],
            String::new(),
            &inputs,
            &Control::none(),
        )
        .expect("solves");
        let thermal = results.thermal.expect("thermal results");
        thermal.heat[1].heat * SOLVER_HEAT_TO_W
    };
    // 100 K over 10 mm / 10 W/(m·K) + 10 mm / 40 W/(m·K) through 1e-4 m².
    let perfect = 100.0 / (0.01 / 10.0 + 0.01 / 40.0) * 1e-4;
    let heat = solve(&study);
    assert!((heat - perfect).abs() < 1e-9 * perfect, "{heat} {perfect}");
    let mut resisting = study.clone();
    resisting.contacts[0].conductance = Some(4000.0);
    resisting.check().expect("valid");
    let series = 100.0 / (0.01 / 10.0 + 1.0 / 4000.0 + 0.01 / 40.0) * 1e-4;
    let heat = solve(&resisting);
    assert!((heat - series).abs() < 1e-9 * series, "{heat} {series}");
}

/// A contact conductance is a thermal study's and positive, else refused
/// in words.
#[test]
fn a_contact_conductance_is_checked_in_words() {
    let mut study = thermal_study();
    study
        .bodies
        .push(serde_json::from_value(json!({"body": "F2.b0"})).unwrap());
    study.contacts = serde_json::from_value(json!([
        {"name": "Glue", "sides": [["F1:top"], ["F2:bottom"]], "conductance": -1.0}
    ]))
    .unwrap();
    assert_eq!(
        study.check().unwrap_err(),
        "Heat: contact Glue: its contact conductance must be positive"
    );
    let mut stress = stress_study();
    stress.contacts = serde_json::from_value(json!([
        {"name": "Glue", "sides": [["F1:top"], ["F2:bottom"]], "conductance": 1000.0}
    ]))
    .unwrap();
    assert_eq!(
        stress.check().unwrap_err(),
        "Expansion: contact Glue: only a thermal study's contact takes a contact conductance"
    );
}

/// A whole body's convection or radiation (mitcad#5947) is that of every
/// outer face of it: the same temperatures and heat as its six faces
/// named, and the study keeps the body, not a list of faces.
#[test]
fn a_whole_body_convection_or_radiation_is_every_outer_face() {
    let solve = |air: serde_json::Value| {
        let study: SimulationStudy = serde_json::from_value(json!({
            "name": "Heat", "kind": "thermal", "bodies": [{"body": "F1.b0"}],
            "thermal": [
                {"name": "Hot", "faces": ["F1:left"], "type": "temperature", "temperature": 100.0},
                air
            ]
        }))
        .unwrap();
        study.check().unwrap();
        solve_thermal_meshed(
            &study,
            "key".to_owned(),
            vec![body([20.0, 10.0, 10.0], [2, 1, 1])],
            String::new(),
            &inputs(Some(1.0), study.thermal.clone()),
            &Control::none(),
        )
        .expect("solves")
    };
    for (kind, value) in [("convection", "coefficient"), ("radiation", "emissivity")] {
        let amount = if kind == "convection" { 25.0 } else { 0.8 };
        let mut named = json!({"name": "Air", "faces": FACES, "type": kind, "ambient": 20.0});
        named[value] = json!(amount);
        let mut body_wide =
            json!({"name": "Air", "bodies": ["F1.b0"], "type": kind, "ambient": 20.0});
        body_wide[value] = json!(amount);
        let (faces, whole) = (solve(named), solve(body_wide));
        let (faces, whole) = (faces.thermal.unwrap(), whole.thermal.unwrap());
        for (a, b) in faces.temperature.iter().zip(&whole.temperature) {
            assert!((a - b).abs() < 1e-9, "{kind}: {a} {b}");
        }
        let (a, b) = (faces.heat[1].heat, whole.heat[1].heat);
        assert!(
            (a - b).abs() <= 1e-9 * a.abs().max(1e-12),
            "{kind}: {a} {b}"
        );
        assert!(whole.heat[1].heat < 0.0, "{kind}: the body loses heat");
    }
    // The file form keeps the body.
    let study: SimulationStudy = serde_json::from_value(json!({
        "name": "Heat", "kind": "thermal", "bodies": [{"body": "F1.b0"}],
        "thermal": [{"name": "Air", "bodies": ["F1.b0"], "type": "radiation",
                     "emissivity": 0.8, "ambient": 20.0}]
    }))
    .unwrap();
    let written = serde_json::to_value(&study).unwrap();
    assert_eq!(written["thermal"][0]["bodies"], json!(["F1.b0"]));
    assert!(written["thermal"][0].get("faces").is_none());
}

/// A plate 10 mm thick that makes heat, its two faces held at 0 °C and its
/// edges so that it stays flat (mitcad#sim-mend-mesh): T = q z (t − z) / 2k,
/// 60 K in the middle and 40 K in the mean, which is its reference.
/// Timoshenko and Goodier's thermal stress in a plate,
/// E α (T_mean − T) / (1 − ν), is 144 MPa at the faces.
fn heated_plate() -> (serde_json::Value, ThermalInputs) {
    let study = json!({
        "name": "Plate",
        "kind": "thermal_stress",
        "bodies": [{"body": "F1.b0"}],
        "supports": [
            {"name": "Flat", "faces": ["F1:left", "F1:right", "F1:front", "F1:back", "F1:bottom"],
             "type": "frictionless"}
        ],
        "temperatures": {"study": "Heat", "reference": 40.0}
    });
    let conditions = serde_json::from_value(json!([
        {"name": "Cold", "faces": ["F1:bottom", "F1:top"], "type": "temperature",
         "temperature": 0.0},
        {"name": "Coil", "type": "heat_generation", "power": 2.4e8, "bodies": ["F1.b0"]}
    ]))
    .unwrap();
    (study, inputs(Some(50.0), conditions))
}

const PLATE_STRESS: f64 = 210_000.0 * 12e-6 * 40.0 / 0.7;

/// With one element through the plate the stress reads far too low, and the
/// results say so; with four it is right and they do not.
#[test]
fn a_thermal_stress_on_too_few_elements_says_so() {
    let (study, inputs) = heated_plate();
    let study: SimulationStudy = serde_json::from_value(study).unwrap();
    study.check().unwrap();
    let solved = |n: [usize; 3]| {
        let results = solve_thermal_meshed(
            &study,
            "k".to_owned(),
            vec![body([20.0, 20.0, 10.0], n)],
            String::new(),
            &inputs,
            &Control::none(),
        )
        .expect("solves");
        let stress = results.solution.cases[0].max_von_mises(&results.mesh).1;
        let info: serde_json::Value = serde_json::from_str(&results.mesh_info).unwrap_or_default();
        (stress, info["coarse_for_heat"].as_f64())
    };
    let (coarse, said) = solved([2, 2, 1]);
    assert!(coarse < 0.85 * PLATE_STRESS, "{coarse}");
    // What one element leaves out: E α 60 / (1 − ν) = 216 MPa.
    let left_out = 1.5 * PLATE_STRESS / coarse;
    assert!(
        said.is_some_and(|s| (s - left_out).abs() < 1e-3 * left_out),
        "{said:?} for {left_out}"
    );
    let (fine, said) = solved([8, 8, 4]);
    assert!((fine - PLATE_STRESS).abs() < 0.03 * PLATE_STRESS, "{fine}");
    assert_eq!(said, None);
}

/// The bolts' preload comes before the temperatures: however little it
/// stresses the parts, it does not make a fine mesh too coarse for the heat.
#[test]
fn the_bolts_preload_says_nothing_of_the_heat() {
    let (study, inputs) = heated_plate();
    let study: SimulationStudy = serde_json::from_value(study).unwrap();
    let settings = solver_settings(&study);
    let joined = join_bodies(vec![body([20.0, 20.0, 10.0], [8, 8, 4])]).unwrap();
    let control = Control::none();
    let (strain, _) = thermal_strain(&study, &joined, &inputs, &settings, &control).unwrap();
    let problem = static_problem(&study, joined).unwrap();
    let mut solution =
        solve_static_with_temperature(&problem, &strain, &settings, &control).unwrap();
    let mut preload = solution.cases[0].clone();
    for value in preload.stress.iter_mut().flatten().flat_map(|s| &mut s.0) {
        *value *= 0.01;
    }
    solution.cases.insert(0, preload);
    let coarse = |bolts| coarse_for_heat(&problem, &strain, &problem.mesh, &solution, bolts);
    assert!(coarse(false).is_some());
    assert_eq!(coarse(true), None);
}

/// Refine Until Settled on a thermal stress study: the temperatures solved
/// again on each mesh, the stress settling at the plate's 144 MPa.
#[test]
fn a_thermal_stress_study_refines_until_it_settles() {
    use crate::document::{JobBody, SimulationResults, SimulationSolveJob};
    let (mut study, inputs) = heated_plate();
    study["convergence"] = json!({"max_solves": 7});
    let study: SimulationStudy = serde_json::from_value(study).unwrap();
    study.check().unwrap();
    let job = SimulationSolveJob::with_bodies(
        study,
        "plate".to_owned(),
        vec![JobBody::ToMesh {
            name: "Bar".to_owned(),
            material: steel(),
            body: Box::new(super::super::tests::box_analysis([20.0, 20.0, 10.0], 10.0)),
            kept: None,
        }],
        None,
        std::sync::Arc::new(SimulationResults::default()),
    )
    .with_thermal(Some(inputs));
    let results = job.run().expect("meshes, solves and refines").results;
    let info: serde_json::Value = serde_json::from_str(&results.mesh_info).expect("JSON");
    let history = &info["convergence"];
    assert_eq!(history["converged"], json!(true), "{history}");
    let steps = history["steps"].as_array().expect("steps");
    let value = |step: &serde_json::Value| step["value"].as_f64().expect("a value");
    let last = steps.last().map(value).expect("solves");
    assert!(
        (last - PLATE_STRESS).abs() < 0.04 * PLATE_STRESS,
        "{history}"
    );
    // The heat is the last mesh's.
    let heat = results.thermal.as_ref().expect("the temperatures");
    assert_eq!(heat.temperature.len(), results.mesh.nodes.len());
    let hottest = heat.temperature.iter().copied().fold(0.0, f64::max);
    assert!((hottest - 60.0).abs() < 0.6, "{hottest}");
}
