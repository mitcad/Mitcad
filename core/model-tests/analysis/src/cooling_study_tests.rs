// SPDX-License-Identifier: MIT
//! Cooling studies through the api on the mock kernel (mitcad#6431), whose
//! triangles of a box are the box's: a 20 mm steel cube that makes 1 W on 10
//! cells in a slow wind, solved on the CPU. The exact kernel's surfaces are the
//! ctest `cli.simulation_cooling`; the solver's own numbers `core.flow`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::{DocumentApi, prepare_simulation_solve};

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

fn query_error(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap_or(f64::NAN)
}

fn floats(value: &Value) -> Vec<f64> {
    value.as_array().unwrap().iter().map(number).collect()
}

fn close(value: &Value, expected: f64, share: f64) {
    let value = number(value);
    assert!(
        (value - expected).abs() <= share * expected.abs(),
        "{value} for {expected}"
    );
}

/// The cube, its cooling study with a wind along the design's Y, and a thermal
/// study of it that still needs its air.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 20, "width": 20, "height": 20, "operation": "new_body"}}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "kind": "cooling", "bodies": ["F1.b0"],
               "cooling": {"ambient": 25, "wind": {"direction": [0, 3, 0], "speed": 0.5},
                           "heat": [{"body": "F1.b0", "power": 1}], "cell_size": 2}}),
    );
    assert_eq!(added["name"], json!("Cooling1"));
    command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "name": "Heat", "kind": "thermal", "bodies": ["F1.b0"],
               "thermal": [{"name": "Chip", "bodies": ["F1.b0"], "type": "heat_generation",
                            "power": 125000}]}),
    );
    doc
}

fn thermal(doc: &Document<MockKernel>) -> Vec<Value> {
    let studies = query(doc, json!({"query": "simulation_studies"}));
    studies[1]["thermal"].as_array().unwrap().clone()
}

#[test]
fn a_warm_cube_in_a_wind_is_estimated_solved_and_its_coefficients_used() {
    let mut doc = design();
    let studies = query(&doc, json!({"query": "simulation_studies"}));
    assert_eq!(studies[0]["kind"], json!("cooling"));
    assert_eq!(studies[0]["cooling"]["down"], json!([0.0, 0.0, -1.0]));
    assert!(studies[0].get("cooling_results").is_none());
    let check = query(
        &doc,
        json!({"query": "simulation_check", "study": "Cooling1"}),
    );
    assert_eq!(check["ready"], json!(true), "{check}");

    let estimate = query(
        &doc,
        json!({"query": "simulation_cooling_estimate", "study": "Cooling1", "gpu": false}),
    );
    close(&estimate["cells_across"], 10.0, 1e-9);
    close(&estimate["power"], 1.0, 1e-9);
    close(&estimate["area"], 2400.0, 1e-3);
    assert_eq!(estimate["device"], json!("CPU"));
    assert!(number(&estimate["expected_warmth"]) > 5.0, "{estimate}");
    assert!(estimate["memory"].as_u64().unwrap() > estimate["cells"].as_u64().unwrap() * 100);
    // Other values are estimated without the study taking them, the body named
    // as a person sees it.
    let name = studies[0]["body_names"][0].clone();
    let other = query(
        &doc,
        json!({"query": "simulation_cooling_estimate", "study": "Cooling1", "gpu": false,
               "cooling": {"heat": [{"body": name, "power": 3}], "cell_size": 1}}),
    );
    close(&other["power"], 3.0, 1e-9);
    close(&other["cells_across"], 20.0, 1e-9);
    let studies = query(&doc, json!({"query": "simulation_studies"}));
    assert_eq!(studies[0]["cooling"]["cell_size"], json!(2.0));

    // Nothing to show or to give on before it is solved.
    for picture in [
        "simulation_results",
        "simulation_field",
        "simulation_flow_lines",
    ] {
        let answer = query(&doc, json!({"query": picture, "study": "Cooling1"}));
        assert_eq!(answer["solved"], json!(false), "{picture}");
    }
    let give = json!({"cmd": "use_simulation_cooling", "name": "Cooling1", "thermal": "Heat"});
    let said = refused(&mut doc, give.clone());
    assert!(said.contains("solve it first"), "{said}");

    let folder = unique_temp_dir("cooling-study");
    let cache = folder.join("results").to_string_lossy().into_owned();
    let vtk = folder.join("warm.vtm").to_string_lossy().into_owned();
    let report = folder.join("report.html").to_string_lossy().into_owned();
    std::fs::create_dir_all(&folder).unwrap();
    let solved = command(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "Cooling1", "gpu": false,
               "cache": cache, "vtk": vtk, "report": report}),
    );
    assert_eq!(solved["analysis"], json!("cooling"));
    assert_eq!(solved["from_cache"], json!(false));
    assert_eq!(solved["experimental"], json!(true));
    assert_eq!(solved["vtk_files"].as_array().unwrap().len(), 6);
    assert!(std::fs::read_to_string(&vtk).unwrap().contains("cooling"));
    let html = std::fs::read_to_string(&report).unwrap();
    for words in ["Thermal resistance", "Heat to the air", "Surrounding air"] {
        assert!(html.contains(words), "the report without {words}");
    }

    let results = query(
        &doc,
        json!({"query": "simulation_results", "study": "Cooling1", "at": [10, 10, 10]}),
    );
    assert_eq!(results["current"], json!(true));
    let cooling = &results["cooling"];
    let body = &cooling["bodies"][0];
    // 2400 mm² that give 1 W at 8 to 60 W/(m² K).
    let warmth = number(&body["highest"]) - 25.0;
    assert!((7.0..52.0).contains(&warmth), "{warmth}");
    close(&cooling["thermal_resistance"], warmth, 0.02);
    assert!(number(&cooling["balance"]).abs() < 0.01, "{cooling}");
    let given = number(&body["to_air"]) + number(&body["radiated"]);
    close(&body["power"], given, 0.01);
    assert_eq!(body["heated"], json!("power"));
    // No measured case is written down yet, so nothing says it is checked.
    assert_eq!(cooling["checked"], json!(false));
    assert!(!results["warnings"].as_array().unwrap().is_empty());
    let history = &cooling["history"];
    assert_eq!(
        floats(&history["travel"]).len(),
        floats(&history["highest"]).len()
    );
    let faces = cooling["faces"].as_array().unwrap();
    assert!(!faces.is_empty());
    for face in faces {
        assert!(face["face"].as_str().unwrap().starts_with("F1:"), "{face}");
        let air = number(&face["coefficient"]);
        let both = number(&face["coefficient_with_radiation"]);
        assert!(0.0 < air && air < both && both < 100.0, "{face}");
    }
    // In the middle of the cube, and in the air ahead of it.
    close(&results["probe"]["temperature"], 25.0 + warmth, 0.05);
    let ahead = query(
        &doc,
        json!({"query": "simulation_results", "study": "Cooling1", "at": [10, -15, 10]}),
    );
    close(&ahead["probe"]["temperature"], 25.0, 0.04);
    assert!(number(&ahead["probe"]["velocity"][1]) > 0.1, "{ahead}");

    let field = query(
        &doc,
        json!({"query": "simulation_field", "study": "Cooling1",
               "section": {"normal": [1, 0, 0]},
               "probes": [{"name": "Core", "at": [10, 10, 10]}]}),
    );
    assert_eq!(field["quantity"], json!("temperature"));
    assert_eq!(field["unit"], json!("°C"));
    assert_eq!(
        floats(&field["points"]).len(),
        3 * floats(&field["values"]).len()
    );
    assert!(number(&field["min"]) > 24.0);
    close(&field["max"], 25.0 + warmth, 0.05);
    assert!(field["section"]["cut_triangles"].as_u64().unwrap() > 0);
    close(&field["probes"][0]["value"], 25.0 + warmth, 0.05);
    let speeds = query(
        &doc,
        json!({"query": "simulation_field", "study": "Cooling1", "quantity": "air_speed"}),
    );
    assert_eq!(speeds["unit"], json!("m/s"));

    let lines = query(
        &doc,
        json!({"query": "simulation_flow_lines", "study": "Cooling1", "count": 12}),
    );
    let lines = lines["lines"].as_array().unwrap();
    assert!(!lines.is_empty());
    let temperatures = floats(&lines[0]["temperatures"]);
    assert_eq!(temperatures.len(), floats(&lines[0]["speeds"]).len());

    // Its coefficients as the thermal study's air; a second use replaces the
    // first, what the study has of its own stays.
    let used = command(&mut doc, give.clone());
    assert_eq!(used["study"], json!("Heat"));
    assert_eq!(used["conditions"], json!(faces.len()));
    assert_eq!(used["replaced"], json!(0));
    let conditions = thermal(&doc);
    assert_eq!(conditions.len(), faces.len() + 1);
    assert_eq!(conditions[0]["name"], json!("Chip"));
    assert_eq!(conditions[1]["name"], json!("Cooling1 air 1"));
    assert_eq!(conditions[1]["type"], json!("convection"));
    assert_eq!(conditions[1]["ambient"], json!(25.0));
    close(
        &conditions[1]["coefficient"],
        number(&faces[0]["coefficient_with_radiation"]),
        1e-6,
    );
    let check = query(&doc, json!({"query": "simulation_check", "study": "Heat"}));
    assert_eq!(check["ready"], json!(true), "{check}");
    let mut without = give.clone();
    without["radiation"] = json!(false);
    let used = command(&mut doc, without);
    assert_eq!(used["replaced"], json!(faces.len()));
    let conditions = thermal(&doc);
    assert_eq!(conditions.len(), faces.len() + 1);
    close(
        &conditions[1]["coefficient"],
        number(&faces[0]["coefficient"]),
        1e-6,
    );
    command(&mut doc, json!({"cmd": "undo"}));
    close(
        &thermal(&doc)[1]["coefficient"],
        number(&faces[0]["coefficient_with_radiation"]),
        1e-6,
    );

    // The solve of the same study in another design takes the results from the
    // folder, which has no results of its own before (mitcad#7414).
    let mut other = design();
    let results = json!({"query": "simulation_results", "study": "Cooling1", "cache": cache});
    assert_eq!(query(&other, results.clone())["solved"], json!(false));
    let taken = command(
        &mut other,
        json!({"cmd": "solve_simulation_study", "name": "Cooling1", "gpu": false,
               "cache": cache}),
    );
    assert_eq!(taken["from_cache"], json!(true));
    let read = query(&other, results);
    assert_eq!(read["solved"], json!(true));
    assert_eq!(read["cooling"]["highest"], cooling["highest"]);
    let studies = query(&other, json!({"query": "simulation_studies"}));
    assert_eq!(studies[0]["cooling_results"]["current"], json!(true));
    let size = query(&other, json!({"query": "simulation_cache", "cache": cache}));
    assert_eq!(size["files"], json!(1), "{size}");

    // More heat makes them out of date, and not to be given on.
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "Cooling1",
               "cooling": {"heat": [{"body": "F1.b0", "power": 2}], "cell_size": 2}}),
    );
    let old = query(
        &doc,
        json!({"query": "simulation_results", "study": "Cooling1"}),
    );
    assert_eq!(old["current"], json!(false));
    let said = refused(&mut doc, give);
    assert!(said.contains("out of date"), "{said}");
}

#[test]
fn what_a_cooling_does_not_take_is_refused_in_words() {
    let mut doc = design();
    let said = refused(
        &mut doc,
        json!({"cmd": "add_simulation_study", "name": "Plain", "bodies": ["F1.b0"],
               "cooling": {"ambient": 30}}),
    );
    assert!(said.contains("only a cooling study takes heat"), "{said}");
    let said = refused(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "Cooling1", "load_case": "Service"}),
    );
    assert!(said.contains("no load cases"), "{said}");
    let said = query_error(
        &doc,
        json!({"query": "simulation_cooling_estimate", "study": "Heat"}),
    );
    assert!(said.contains("not a cooling study"), "{said}");
    let said = refused(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "Cooling1",
               "cooling": {"heat": [{"body": "F7.b0", "power": 1}]}}),
    );
    assert!(said.contains("body"), "{said}");

    // What a body is made of must conduct, a fan needs its face, and something
    // must be warm: the check says each, and the solve.
    command(
        &mut doc,
        json!({"cmd": "create_material", "id": "plain_iron", "name": "Plain iron",
               "density": 7.87, "class": "metal"}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F1.b0", "material": "plain_iron"}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "Cooling1",
               "cooling": {"fans": [{"name": "Blower", "face": "F9:top", "curve": [[0, 20], [10, 0]]}]}}),
    );
    let check = query(
        &doc,
        json!({"query": "simulation_check", "study": "Cooling1"}),
    );
    assert_eq!(check["ready"], json!(false));
    let problems = check["problems"].to_string();
    for words in [
        "thermal conductivity not given for Plain iron",
        "Blower: its face is on none of the study's bodies",
        "nothing heats the bodies",
    ] {
        assert!(problems.contains(words), "{problems} without {words}");
    }
    let said = refused(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "Cooling1"}),
    );
    assert!(said.contains("Plain iron"), "{said}");

    // Another kind of study drops the heat.
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "Cooling1", "kind": "static"}),
    );
    let studies = query(&doc, json!({"query": "simulation_studies"}));
    assert!(studies[0].get("cooling").is_none());
}

#[test]
fn a_prepared_cooling_runs_beside_the_document_and_stops() {
    let doc = design();
    let request = r#"{"cmd": "solve_simulation_study", "name": "Cooling1", "gpu": false}"#;
    let solve = prepare_simulation_solve(&doc, request).expect("a job");
    assert_eq!(solve.progress()["fraction"], json!(0.0));
    solve.cancel();
    let said = match solve.run() {
        Ok(answer) => panic!("not cancelled: {answer}"),
        Err(e) => e.to_string(),
    };
    assert!(said.contains("canceled"), "{said}");
    let answer = query(
        &doc,
        json!({"query": "simulation_results", "study": "Cooling1"}),
    );
    assert_eq!(answer["solved"], json!(false));
}
