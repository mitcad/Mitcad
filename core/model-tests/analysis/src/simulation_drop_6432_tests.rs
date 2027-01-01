// SPDX-License-Identifier: MIT
//! Drop studies through the api on the mock kernel (mitcad#6432): the time
//! told before the solve, the results with their curves, the field at a
//! moment, the permanent shape, a ball's knock and the report. The mock
//! kernel's triangles of a box are the box's, so the solves are real.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A 10 mm block of a steel with a stress–strain curve and the study DropTest1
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
    assert_eq!(added["name"], "DropTest1");
    doc
}

fn set(doc: &mut Document<MockKernel>, drop: Value) {
    command(
        doc,
        json!({"cmd": "edit_simulation_study", "name": "DropTest1", "drop": drop}),
    );
}

fn check(doc: &Document<MockKernel>) -> Value {
    query(
        doc,
        json!({"query": "simulation_check", "study": "DropTest1"}),
    )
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
        json!({"query": "simulation_mesh_estimate", "study": "DropTest1"}),
    );
    assert_eq!(told["solve"]["end"], json!(2e-5), "{told}");
    assert!(told["solve"]["steps"].as_u64().unwrap() > 10, "{told}");
    assert!(told["solve"]["seconds"].as_f64().unwrap() > 0.0);

    let solved = command(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "DropTest1"}),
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
    // By a moment kept, and never at the start (mitcad#7011).
    let by = &body["yielded_by"];
    assert!(by.as_f64().unwrap() > 0.0, "{by}");
    assert!(drop["times"].as_array().unwrap().contains(by), "{by}");
    let moved = &drop["largest_displacement"];
    assert!(moved["value"].as_f64().unwrap() > 0.0, "{moved}");
    assert!(
        drop["times"].as_array().unwrap().contains(&moved["time"]),
        "{moved}"
    );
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
            json!({"query": "simulation_field", "study": "DropTest1", "quantity": "von_mises"});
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
        .query(&json!({"query": "simulation_field", "study": "DropTest1", "time": 1}).to_string())
        .unwrap_err()
        .to_string();
    assert!(late.contains("choose a time between them"), "{late}");

    // A place over time, and one moment in brief.
    let probed = query(
        &doc,
        json!({"query": "simulation_results", "study": "DropTest1", "at": [1, 1, 1], "time": 1e-5}),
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
        json!({"query": "simulation_report", "study": "DropTest1", "units": "inch"}),
    );
    let html = report["html"].as_str().unwrap();
    for text in [
        "Drop Test: the bodies fall on a hard floor",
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
        json!({"query": "simulation_results", "study": "DropTest1"}),
    );
    assert_eq!(after["current"], json!(false));
}

/// The 30 mm cube of mitcad#8063 with the drop study D from one meter.
fn cube(material: &str, mesh: Value) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    for step in [
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy",
            "corner": [0, 0], "length": 30, "width": 30, "height": 30,
            "operation": "new_body"}}),
        json!({"cmd": "set_body_material", "uid": "F1.b0", "material": material}),
        json!({"cmd": "add_simulation_study", "name": "D", "kind": "drop",
            "bodies": ["F1.b0"], "mesh": mesh, "drop": {"height": 1000}}),
    ] {
        command(&mut doc, step);
    }
    doc
}

/// What is told of D's solve before it is meshed.
fn forecast(doc: &Document<MockKernel>) -> Value {
    query(
        doc,
        json!({"query": "simulation_mesh_estimate", "study": "D"}),
    )["solve"]
        .clone()
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap_or_else(|| panic!("{value}"))
}

/// The cube at 8 mm (mitcad#8063): what is told is the whole planned time,
/// says so, and stays that after the solve, whose own numbers are smaller.
#[test]
fn a_forecast_is_of_the_whole_planned_time() {
    let mut doc = cube("abs", json!({"max_size": 8}));
    let before = forecast(&doc);
    assert_eq!(before["automatic"], json!(true), "{before}");
    let words = before["in_words"].as_str().unwrap();
    assert!(
        words.ends_with("if the whole planned time is solved"),
        "{words}"
    );

    command(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "D"}),
    );
    let results = query(&doc, json!({"query": "simulation_results", "study": "D"}));
    let drop = &results["drop"];
    assert_eq!(drop["automatic"], json!(true));
    let planned = number(&before["end"]);
    assert!(
        (number(&drop["planned"]) / planned - 1.0).abs() < 0.01,
        "{planned} {}",
        drop["planned"]
    );
    assert!(number(&drop["end"]) < planned, "{}", drop["end"]);
    assert!(
        number(&drop["steps"]) < number(&before["steps"]),
        "{} {before}",
        drop["steps"]
    );
    let pieces = number(&before["linear_elements"]) / number(&drop["linear_elements"]);
    assert!((0.6..1.7).contains(&pieces), "{pieces}");
    assert_eq!(forecast(&doc), before, "the same after the solve");
}

/// The step told before the mesh is near the one its mesh starts with: for
/// the four cases of mitcad#8063, whose steps were 10 to 20 times too short,
/// and for a mesh that is really finer on one face.
#[test]
fn a_forecasts_step_is_near_its_meshs() {
    // The first moments: the steps are still the mesh's own.
    const STEPS: f64 = 20.0;
    let near = |doc: &mut Document<MockKernel>, case: &str| {
        let told = forecast(doc);
        let (step, end) = (number(&told["step"]), number(&told["end"]));
        let whole = number(&told["steps"]) - end / step;
        assert!((-1e-6..1.0 + 1e-6).contains(&whole), "{case}: {told}");
        let time = STEPS * step;
        command(
            doc,
            json!({"cmd": "edit_simulation_study", "name": "D",
                "drop": {"height": 1000, "time": time, "frames": 1}}),
        );
        // The time given is the one told, and no longer a bound.
        let given = forecast(doc);
        assert_eq!(given["automatic"], json!(false), "{case}");
        assert!((number(&given["end"]) / time - 1.0).abs() < 1e-9, "{case}");
        assert_eq!(given["step"], told["step"], "{case}");
        assert!(
            !given["in_words"].as_str().unwrap().contains("planned"),
            "{case}: {given}"
        );
        let solved = command(doc, json!({"cmd": "solve_simulation_study", "name": "D"}));
        let made = time / number(&solved["drop"]["steps"]);
        assert!(
            step < 3.0 * made && made < 3.0 * step,
            "{case}: {step} s told, {made} s made"
        );
        command(
            doc,
            json!({"cmd": "edit_simulation_study", "name": "D", "drop": {"height": 1000}}),
        );
        told
    };
    let resize = |doc: &mut Document<MockKernel>, mesh: Value| {
        command(
            doc,
            json!({"cmd": "edit_simulation_study", "name": "D", "mesh": mesh}),
        );
    };
    let mut doc = cube("abs", json!({"max_size": 8}));
    let coarse = near(&mut doc, "ABS 8 mm");
    resize(
        &mut doc,
        json!({"max_size": 8, "local": [{"faces": ["F1:top"], "size": 2}]}),
    );
    let refined = near(&mut doc, "ABS 8 mm, 2 mm on the top");
    assert!(
        number(&refined["step"]) < 0.5 * number(&coarse["step"]),
        "{refined} {coarse}"
    );
    resize(&mut doc, json!({"max_size": 3}));
    near(&mut doc, "ABS 3 mm");
    resize(&mut doc, json!({"max_size": 5}));
    let abs = near(&mut doc, "ABS 5 mm");
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F1.b0", "material": "steel"}),
    );
    let steel = near(&mut doc, "Steel 5 mm");

    // The clock follows the work: the same elements at the same pace, which
    // is measured once in a process.
    assert_eq!(steel["linear_elements"], abs["linear_elements"]);
    let ratio = |key: &str| number(&steel[key]) / number(&abs[key]);
    assert!(
        (ratio("seconds") / ratio("steps") - 1.0).abs() < 1e-9,
        "{steel} {abs}"
    );
    // Heavier elements: the step asked for.
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "D",
            "drop": {"height": 1000, "mass_scaling": 1e-6}}),
    );
    let scaled = forecast(&doc);
    assert_eq!(scaled["step"], json!(1e-6), "{scaled}");
    let whole = number(&scaled["steps"]) - number(&scaled["end"]) / 1e-6;
    assert!((-1e-6..1.0 + 1e-6).contains(&whole), "{scaled}");
}

/// A design saved with a Drop1 (mitcad#7166) opens with that name and its
/// results current; a new study beside it is DropTest1.
#[test]
fn a_study_with_the_former_name_opens_with_its_results() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "DropTest1", "new_name": "Drop1",
            "drop": {"speed": 40, "time": 1e-5, "frames": 2}}),
    );
    let folder = unique_temp_dir("drop-former-name");
    let cache = folder.to_string_lossy();
    let solved = command(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "Drop1", "cache": cache}),
    );
    let saved = doc.to_json();
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    opened.kernel().box_faces.set(true);
    opened.kernel().box_face_outlines.set(true);
    assert_eq!(opened.to_json(), saved);
    command(&mut opened, json!({"cmd": "recompute"}));
    let read = query(
        &opened,
        json!({"query": "simulation_results", "study": "Drop1", "cache": cache}),
    );
    assert_eq!(
        (&read["solved"], &read["current"]),
        (&json!(true), &json!(true)),
        "{read}"
    );
    assert_eq!(read["drop"]["floor_force"], solved["drop"]["floor_force"]);
    let added = command(
        &mut opened,
        json!({"cmd": "add_simulation_study", "kind": "drop", "bodies": ["Body1"]}),
    );
    assert_eq!(added["name"], "DropTest1");
}

#[test]
fn a_ball_strikes_a_held_block() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "DropTest1",
            "supports": [{"name": "Table", "faces": ["F1:bottom"], "type": "fixed"}],
            "drop": {"height": 500, "time": 1e-5, "frames": 2,
                "ball": {"mass": 0.01, "at": {"faces": ["F1:top"]}}}}),
    );
    let answer = check(&doc);
    assert_eq!(answer["ready"], json!(true), "{answer}");
    let solved = command(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "DropTest1"}),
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

/// What Edit Study sends (mitcad#7011): the name and the bodies, nothing of
/// the fall.
#[test]
fn a_new_name_and_the_bodies_keep_the_fall() {
    let mut doc = design();
    let fall = json!({"height": 1000.0, "first": {"faces": ["F1:bottom"]}, "friction": 0.25,
        "time": 0.002, "mass_scaling": 1e-7, "frames": 12,
        "bodies": [{"body": "F1.b0", "elastic": true}]});
    set(&mut doc, fall.clone());
    let before = query(&doc, json!({"query": "simulation_studies"}))[0].clone();
    assert_eq!(before["drop"], fall);
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "DropTest1", "new_name": "Corner fall",
            "bodies": ["F1.b0"]}),
    );
    let after = query(&doc, json!({"query": "simulation_studies"}))[0].clone();
    assert_eq!(after["name"], "Corner fall");
    for part in ["kind", "bodies", "materials", "mesh", "drop"] {
        assert_eq!(after[part], before[part], "{part}");
    }
}
