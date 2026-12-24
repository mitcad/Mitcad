// SPDX-License-Identifier: MIT
//! Airflow studies through the api on the mock kernel (mitcad#6076), whose
//! triangles of a box are the box's: a 20 mm cube on 10 cells in a slow,
//! sticky wind (a Reynolds number of 96), solved on the CPU. The exact
//! kernel's surfaces are the ctest `cli.simulation_airflow`; the solver's
//! own numbers `core.flow`.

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

/// The cube and its study, the wind along the design's Y.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 20, "width": 20, "height": 20, "operation": "new_body"}}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "kind": "airflow", "bodies": ["F1.b0"],
               "airflow": {"direction": [0, 3, 0], "speed": 1, "cell_size": 2,
                           "fluid": {"density": 1.2, "viscosity": 2.5e-4}}}),
    );
    assert_eq!(added["name"], json!("Airflow1"));
    doc
}

fn close(value: &Value, expected: f64, share: f64) {
    let value = value.as_f64().unwrap_or(f64::NAN);
    assert!(
        (value - expected).abs() <= share * expected.abs(),
        "{value} for {expected}"
    );
}

fn floats(value: &Value) -> Vec<f64> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect()
}

#[test]
fn a_cube_in_a_wind_is_estimated_solved_and_drawn() {
    let mut doc = design();
    let studies = query(&doc, json!({"query": "simulation_studies"}));
    assert_eq!(studies[0]["kind"], json!("airflow"));
    assert_eq!(studies[0]["airflow"]["temperature"], json!(15.0));
    let check = query(
        &doc,
        json!({"query": "simulation_check", "study": "Airflow1"}),
    );
    assert_eq!(check["ready"], json!(true), "{check}");

    let estimate = query(
        &doc,
        json!({"query": "simulation_airflow_estimate", "study": "Airflow1", "gpu": false}),
    );
    close(&estimate["reynolds"], 96.0, 1e-9);
    close(&estimate["frontal_area"], 400.0, 1e-3);
    close(&estimate["cells_across"], 10.0, 1e-9);
    assert_eq!(estimate["checked"], json!(true));
    assert_eq!(estimate["warning"], Value::Null);
    assert_eq!(estimate["device"], json!("CPU"));
    assert!(estimate["memory"].as_u64().unwrap() > estimate["cells"].as_u64().unwrap() * 100);

    // Another wind is estimated without the study taking it.
    let other = query(
        &doc,
        json!({"query": "simulation_airflow_estimate", "study": "Airflow1", "gpu": false,
               "airflow": {"speed": 2, "cell_size": 1, "fluid": {"density": 1.2, "viscosity": 2.5e-4}}}),
    );
    close(&other["reynolds"], 192.0, 1e-9);
    close(&other["cells_across"], 20.0, 1e-9);
    let studies = query(&doc, json!({"query": "simulation_studies"}));
    assert_eq!(studies[0]["airflow"]["speed"], json!(1.0));

    // Nothing to show before it is solved.
    for picture in [
        "simulation_results",
        "simulation_flow_lines",
        "simulation_vortices",
    ] {
        let answer = query(&doc, json!({"query": picture, "study": "Airflow1"}));
        assert_eq!(answer["solved"], json!(false), "{picture}");
    }

    let folder = unique_temp_dir("airflow-study");
    let cache = folder.join("results").to_string_lossy().into_owned();
    let vtk = folder.join("wind.vtm").to_string_lossy().into_owned();
    let report = folder.join("report.html").to_string_lossy().into_owned();
    std::fs::create_dir_all(&folder).unwrap();
    let solved = command(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "Airflow1", "gpu": false,
               "cache": cache, "vtk": vtk, "report": report}),
    );
    assert_eq!(solved["analysis"], json!("airflow"));
    assert_eq!(solved["from_cache"], json!(false));
    assert_eq!(solved["vtk_files"].as_array().unwrap().len(), 6);
    assert!(std::fs::metadata(&vtk).unwrap().len() > 100);
    let html = std::fs::read_to_string(&report).unwrap();
    assert!(html.contains("Drag coefficient") && html.contains("one density"));
    // Said wherever the numbers go: the solve's answer, the report, the file
    // for other programs and the results' query.
    let experimental = "MitCad Simulate is experimental: its results can be wrong.";
    let says = |answer: &Value| {
        answer["experimental"] == json!(true)
            && answer["experimental_notice"]
                .as_str()
                .is_some_and(|text| text.starts_with(experimental))
    };
    assert!(says(&solved), "{solved}");
    assert!(html.contains(experimental));
    assert!(
        std::fs::read_to_string(&vtk)
            .unwrap()
            .contains(experimental)
    );

    let results = query(
        &doc,
        json!({"query": "simulation_results", "study": "Airflow1", "at": [10, -15, 10]}),
    );
    assert_eq!(results["current"], json!(true));
    assert!(says(&results));
    let flow = &results["airflow"];
    // The drag is its coefficient on the cube's face (0.24 mN).
    let coefficient = flow["drag_coefficient"].as_f64().unwrap();
    assert!((0.7..1.6).contains(&coefficient), "{coefficient}");
    close(&flow["drag"], coefficient * 0.6 * 400e-6, 1e-3);
    close(&flow["force"][1], flow["drag"].as_f64().unwrap(), 1e-9);
    assert!(flow["lift_coefficient"].as_f64().unwrap().abs() < 0.05);
    assert_eq!(flow["settled"], json!(true));
    assert_eq!(flow["device"], json!("CPU"));
    assert_eq!(flow["limits"].as_array().unwrap().len(), 7);
    // The largest force across the wind at a moment is told beside the means.
    let across = flow["largest_across"].as_f64().unwrap();
    let mean = flow["lift"]
        .as_f64()
        .unwrap()
        .hypot(flow["side"].as_f64().unwrap());
    assert!(across >= mean * (1.0 - 1e-9) && across < flow["drag"].as_f64().unwrap());
    assert!(html.contains("Mean lift") && html.contains("Largest force across the wind"));
    assert_eq!(
        floats(&flow["history"]["time"]).len(),
        floats(&flow["history"]["drag"]).len()
    );
    // Ahead of the cube the air slows down and its pressure rises.
    let probe = &results["probe"];
    assert!(probe["air_speed"].as_f64().unwrap() < 1.0);
    assert!(probe["pressure"].as_f64().unwrap() > 0.0);

    let field = query(
        &doc,
        json!({"query": "simulation_field", "study": "Airflow1",
               "quantity": "pressure_coefficient",
               "section": {"normal": [0, 0, 1]},
               "probes": [{"name": "Ahead", "at": [10, -15, 10]},
                          {"name": "Inside", "at": [10, 10, 10]}]}),
    );
    let points = floats(&field["points"]);
    assert_eq!(points.len(), 3 * floats(&field["values"]).len());
    assert!(field["max"].as_f64().unwrap() > 0.8);
    assert!(field["min"].as_f64().unwrap() < 0.0);
    assert_eq!(field["unresolved"], json!(0));
    let from = field["section"]["from_triangle"].as_u64().unwrap();
    let cut = field["section"]["cut_triangles"].as_u64().unwrap();
    // The box of 4 mm cells around the cube and its near wake is 22 by 12 of
    // them, 528 triangles, less those over the cube.
    assert!((400..528).contains(&cut), "{cut}");
    assert_eq!(
        field["triangles"].as_array().unwrap().len() as u64,
        3 * (from + cut)
    );
    assert!(field["probes"][0]["value"].as_f64().unwrap() > 0.0);
    assert_eq!(field["probes"][1]["value"], Value::Null);

    let lines = query(
        &doc,
        json!({"query": "simulation_flow_lines", "study": "Airflow1", "count": 12}),
    );
    let lines = lines["lines"].as_array().unwrap();
    assert!(lines.len() >= 10);
    let first = floats(&lines[0]["points"]);
    assert_eq!(first.len(), 3 * floats(&lines[0]["speeds"]).len());
    // Down the wind, along Y.
    assert!(first[first.len() - 2] > first[1] + 20.0);

    let vortices = query(
        &doc,
        json!({"query": "simulation_vortices", "study": "Airflow1", "strength": 0.5}),
    );
    assert!(!vortices["triangles"].as_array().unwrap().is_empty());

    // Another design session takes the results from the folder.
    let other = design();
    let read = query(
        &other,
        json!({"query": "simulation_results", "study": "Airflow1", "cache": cache}),
    );
    assert_eq!(read["solved"], json!(true));
    assert_eq!(read["airflow"]["drag"], flow["drag"]);
    let size = query(&other, json!({"query": "simulation_cache", "cache": cache}));
    assert_eq!(size["files"], json!(1), "{size}");
    assert!(size["bytes"].as_u64().unwrap() > 1000, "{size}");

    // A faster wind makes them out of date.
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "Airflow1",
               "airflow": {"direction": [0, 1, 0], "speed": 2, "cell_size": 2,
                           "fluid": {"density": 1.2, "viscosity": 2.5e-4}}}),
    );
    let old = query(
        &doc,
        json!({"query": "simulation_results", "study": "Airflow1"}),
    );
    assert_eq!(old["current"], json!(false));
}

#[test]
fn what_an_airflow_does_not_take_is_refused_in_words() {
    let mut doc = design();
    let said = refused(
        &mut doc,
        json!({"cmd": "add_simulation_study", "name": "Plain", "bodies": ["F1.b0"],
               "airflow": {"speed": 5}}),
    );
    assert!(
        said.contains("only an airflow study takes a wind"),
        "{said}"
    );
    let said = refused(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "Airflow1", "load_case": "Service"}),
    );
    assert!(said.contains("no load cases"), "{said}");
    let said = query_error(
        &doc,
        json!({"query": "simulation_field", "study": "Airflow1", "quantity": "von_mises"}),
    );
    assert!(said.contains("no quantity"), "{said}");
    let said = query_error(
        &doc,
        json!({"query": "simulation_flow_lines", "study": "Airflow1", "count": 0}),
    );
    assert!(said.contains("from 1 to 2000"), "{said}");
    // Too fast for air of one density: the check says so, and the solve.
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "Airflow1", "airflow": {"speed": 200}}),
    );
    let check = query(
        &doc,
        json!({"query": "simulation_check", "study": "Airflow1"}),
    );
    assert_eq!(check["ready"], json!(false));
    let said = refused(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "Airflow1"}),
    );
    assert!(said.contains("one density"), "{said}");
    // Another kind of study drops the wind.
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "Airflow1", "kind": "static"}),
    );
    let studies = query(&doc, json!({"query": "simulation_studies"}));
    assert!(studies[0].get("airflow").is_none());
    let said = query_error(
        &doc,
        json!({"query": "simulation_vortices", "study": "Airflow1"}),
    );
    assert!(said.contains("not an airflow study"), "{said}");
}

#[test]
fn a_prepared_solve_runs_beside_the_document_and_stops() {
    let doc = design();
    let request = r#"{"cmd": "solve_simulation_study", "name": "Airflow1", "gpu": false}"#;
    let solve = prepare_simulation_solve(&doc, request).expect("a job");
    assert_eq!(solve.progress()["fraction"], json!(0.0));
    solve.cancel();
    let said = match solve.run() {
        Ok(answer) => panic!("not cancelled: {answer}"),
        Err(e) => e.to_string(),
    };
    assert!(said.contains("cancelled"), "{said}");
    let answer = query(
        &doc,
        json!({"query": "simulation_results", "study": "Airflow1"}),
    );
    assert_eq!(answer["solved"], json!(false));
}
