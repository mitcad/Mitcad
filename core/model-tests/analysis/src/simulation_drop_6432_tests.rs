// SPDX-License-Identifier: MIT
//! Drop studies through the api on the mock kernel (mitcad#6432): what the
//! check says, the time told before the solve, the results with their curves,
//! the field at a moment, the permanent shape, a ball's knock and the report.
//! The mock kernel's triangles of a box are the box's, so the solves are
//! real; the exact kernel's are the ctest `cli.simulation_drop`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(answer) => panic!("{command} was done: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A 10 mm block of a steel with a stress–strain curve and the study Drop1
/// of it, with nothing set yet.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy",
            "corner": [0, 0], "length": 10, "width": 10, "height": 10,
            "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "create_material", "id": "shop_steel", "name": "Shop steel",
            "density": 7.85, "class": "metal",
            "properties": {"youngs_modulus": 210000, "poissons_ratio": 0.3,
                "yield_strength": 250, "tensile_strength": 400,
                "stress_strain_curve": [[0.002, 250], [0.2, 400]]}}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "kind": "drop", "bodies": ["Body1"],
            "materials": [{"body": "Body1", "material": "shop_steel"}],
            "mesh": {"max_size": 5}}),
    );
    assert_eq!(added["name"], "Drop1");
    doc
}

fn set(doc: &mut Document<MockKernel>, drop: Value) {
    command(
        doc,
        json!({"cmd": "edit_simulation_study", "name": "Drop1", "drop": drop}),
    );
}

fn check(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "simulation_check", "study": "Drop1"}))
}

#[test]
fn the_check_says_what_a_fall_lacks_and_leaves_out() {
    let mut doc = design();
    assert_eq!(
        check(&doc)["problems"],
        json!(["give the height the bodies fall from, or their speed"])
    );
    set(&mut doc, json!({"height": 1000}));
    let answer = check(&doc);
    assert_eq!(answer["ready"], json!(true), "{answer}");
    let notes = answer["notes"].as_array().unwrap();
    assert_eq!(
        notes,
        &[
            json!("calculated without breaking: Body1. No strain at break is given"),
            json!(
                "the speed of straining, which makes most materials stronger, is left out: Body1"
            ),
        ]
    );
    // A face the body does not have.
    set(
        &mut doc,
        json!({"height": 1000, "first": {"faces": ["F9:top"]}}),
    );
    let problems = check(&doc)["problems"].to_string();
    assert!(
        problems.contains("what hits the floor first: face F9:top is on none"),
        "{problems}"
    );
    // The settings stay a drop study's own, and go with its kind.
    let why = refused(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "Drop1", "drop": {"height": -1}}),
    );
    assert!(why.contains("the height must be above 0"), "{why}");
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "Drop1", "kind": "static"}),
    );
    let studies = query(&doc, json!({"query": "simulation_studies"}));
    assert_eq!(studies[0]["drop"], Value::Null);
}

#[test]
fn a_fall_is_told_solved_shown_and_reported() {
    let mut doc = design();
    // A corner first, 20 µs: through a thousandth of a second is too much
    // for a test.
    set(
        &mut doc,
        json!({"speed": 40, "time": 2e-5, "frames": 4,
            "first": {"vertices": ["V{F1:bottom|F1:side0|F1:side3}"]}}),
    );
    let studies = query(&doc, json!({"query": "simulation_studies"}));
    assert_eq!(studies[0]["drop_bodies"][0]["law"], "curve");
    assert_eq!(studies[0]["drop_bodies"][0]["name"], "Body1");
    // The time a solve takes, before there is a mesh.
    let told = query(
        &doc,
        json!({"query": "simulation_mesh_estimate", "study": "Drop1"}),
    );
    assert_eq!(told["solve"]["end"], json!(2e-5), "{told}");
    assert!(told["solve"]["steps"].as_u64().unwrap() > 10, "{told}");
    assert!(told["solve"]["seconds"].as_f64().unwrap() > 0.0);

    let solved = command(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "Drop1"}),
    );
    assert_eq!(solved["analysis"], "drop");
    assert_eq!(solved["solver"]["method"], "explicit");
    let drop = &solved["drop"];
    assert_eq!(drop["times"].as_array().unwrap().len(), 5);
    let body = &drop["bodies"][0];
    // 7.85 g.
    let mass = body["mass"].as_f64().unwrap();
    assert!((mass - 7.85e-3).abs() < 1e-8, "{mass}");
    assert_eq!(body["passes_yield_strength"], json!(true));
    assert!(body["plastic_strain"]["value"].as_f64().unwrap() > 0.0);
    assert!(body["deceleration"]["value"].as_f64().unwrap() > 1000.0);
    assert!(drop["floor_force"]["value"].as_f64().unwrap() > 0.0);
    assert_eq!(drop["ball_force"], Value::Null);
    assert!(drop["energy_error"].as_f64().unwrap() < 0.05, "{drop}");
    let points = drop["curves"]["times"].as_array().unwrap().len();
    assert_eq!(
        drop["curves"]["decelerations"][0]["values"]
            .as_array()
            .unwrap()
            .len(),
        points
    );
    assert_eq!(
        drop["curves"]["energies"]["motion"]
            .as_array()
            .unwrap()
            .len(),
        points
    );

    // At a moment, as it moves; the whole time's highest without one.
    let field = |more: Value| {
        let mut request =
            json!({"query": "simulation_field", "study": "Drop1", "quantity": "von_mises"});
        for (key, value) in more.as_object().unwrap() {
            request[key] = value.clone();
        }
        query(&doc, request)
    };
    let highest = field(json!({}));
    assert_eq!(highest["load_case"], "Highest stress");
    assert_eq!(highest["scale"], json!(1.0));
    let start = field(json!({"time": 0}));
    assert_eq!((&start["time"], &start["max"]), (&json!(0.0), &json!(0.0)));
    let later = field(json!({"time": 1.1e-5}));
    let time = later["time"].as_f64().unwrap();
    assert!((time - 1e-5).abs() < 2e-6, "the nearest kept: {time}");
    assert!(later["max"].as_f64().unwrap() <= highest["max"].as_f64().unwrap() + 1e-3);
    let strain = field(json!({"quantity": "plastic_strain", "time": 2e-5}));
    assert!(strain["max"].as_f64().unwrap() > 0.0);
    let left = field(json!({"quantity": "permanent_displacement"}));
    assert!(left["max"].as_f64().unwrap() > 0.0);
    let late = doc
        .query(&json!({"query": "simulation_field", "study": "Drop1", "time": 1}).to_string())
        .unwrap_err()
        .to_string();
    assert!(late.contains("choose a time between them"), "{late}");

    // A place over time, and one moment in brief.
    let probed = query(
        &doc,
        json!({"query": "simulation_results", "study": "Drop1", "at": [1, 1, 1], "time": 1e-5}),
    );
    let curve = probed["probe"]["over_time"].as_array().unwrap();
    assert_eq!(curve.len(), 5);
    assert_eq!(curve[0]["von_mises"], json!(0.0));
    assert!(
        probed["drop"]["moment"]["max_von_mises"]["value"]
            .as_f64()
            .unwrap()
            > 0.0
    );

    let report = query(
        &doc,
        json!({"query": "simulation_report", "study": "Drop1", "units": "inch"}),
    );
    let html = report["html"].as_str().unwrap();
    for text in [
        "Drop: the bodies fall on a hard floor",
        "a picked corner first",
        "ft/s",
        "Largest force on the floor",
        "Forces over time",
        "Deceleration of Body1",
    ] {
        assert!(html.contains(text), "the report has no {text}");
    }
    // Another height, other results.
    set(&mut doc, json!({"speed": 41, "time": 2e-5}));
    let after = query(
        &doc,
        json!({"query": "simulation_results", "study": "Drop1"}),
    );
    assert_eq!(after["current"], json!(false));
}

#[test]
fn a_ball_strikes_a_held_block() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "Drop1",
            "supports": [{"name": "Table", "faces": ["F1:bottom"], "type": "fixed"}],
            "drop": {"height": 500, "time": 1e-5, "frames": 2,
                "ball": {"mass": 0.01, "at": {"faces": ["F1:top"]}}}}),
    );
    let answer = check(&doc);
    assert_eq!(answer["ready"], json!(true), "{answer}");
    let solved = command(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "Drop1"}),
    );
    let drop = &solved["drop"];
    assert!(
        drop["ball_force"]["value"].as_f64().unwrap() > 0.0,
        "{drop}"
    );
    assert_eq!(drop["floor_force"], Value::Null);
    // Finer under the ball than the study's 5 mm.
    assert!(
        solved["mesh"]["elements"].as_u64().unwrap() > 60,
        "{solved}"
    );
}
