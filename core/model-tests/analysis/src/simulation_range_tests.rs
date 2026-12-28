// SPDX-License-Identifier: MIT
//! A parameter's range of a flow study through the api on the mock kernel
//! (mitcad#6123): a block 20 mm wide and high and `D` long across a slow,
//! sticky wind on 8 cells, solved on the CPU. The steps' rows, their
//! failures and the best one, what is told before the start, the design left
//! as it was, and a range stopped on its way. A pump on the exact kernel is
//! the ctest `cli.simulation_kept_pump`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::{DocumentApi, prepare_simulation_range};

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

/// The block and its study, which lists `D`.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "D", "expression": "20 mm", "unit": "mm"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": "D", "width": 20, "height": 20, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "kind": "airflow", "bodies": ["F1.b0"],
               "airflow": {"direction": [0, 1, 0], "speed": 1, "cell_size": 2.4,
                           "fluid": {"density": 1.2, "viscosity": 2.5e-4}}}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_simulation_parameters", "name": "ExternalFlow1", "parameters": ["D"]}),
    );
    doc
}

fn range(first: &str, last: &str, steps: usize) -> Value {
    json!([{"parameter": "D", "first": first, "last": last, "steps": steps}])
}

fn row<'a>(columns: &'a Value, name: &str) -> &'a Value {
    columns
        .as_array()
        .unwrap()
        .iter()
        .find(|column| column["name"] == json!(name))
        .unwrap_or_else(|| panic!("no {name} in {columns}"))
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap_or(f64::NAN)
}

fn length(doc: &Document<MockKernel>) -> f64 {
    let parameters = doc.parameters();
    parameters.value(parameters.find("D").unwrap()).unwrap()
}

#[test]
fn a_range_is_solved_on_copies_of_the_design() {
    let mut doc = design();
    let cache = unique_temp_dir("simulation-range").join("results");
    let cache = cache.to_string_lossy().into_owned();
    // Told before the start: an airflow's time from its cells.
    let estimate = |doc: &Document<MockKernel>, steps: usize| {
        query(
            doc,
            json!({"query": "simulation_range_estimate", "study": "ExternalFlow1", "gpu": false,
                   "parameters": range("20 mm", "24 mm", steps)}),
        )
    };
    let (two, six) = (estimate(&doc, 2), estimate(&doc, 6));
    assert_eq!((&two["steps"], &six["steps"]), (&json!(2), &json!(6)));

    // The design as it is, solved by itself and kept.
    command(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "ExternalFlow1", "gpu": false, "cache": cache}),
    );
    command(
        &mut doc,
        json!({"cmd": "keep_simulation_result", "name": "ExternalFlow1", "result": "As drawn"}),
    );
    let undo = doc.undo_label().map(str::to_owned);
    let file = doc.to_json();
    let compared = query(
        &doc,
        json!({"query": "simulation_comparison", "study": "ExternalFlow1"}),
    );
    let alone = number(&row(&compared["numbers"], "drag")["values"][0]);
    assert!(alone > 0.0);

    let answer = command(
        &mut doc,
        json!({"cmd": "solve_simulation_range", "name": "ExternalFlow1", "gpu": false, "cache": cache,
               "parameters": range("20 mm", "24 mm", 2)}),
    );
    assert_eq!(answer["ended"], json!("done"));
    assert_eq!(answer["experimental"], json!(true));
    assert_eq!(compared["experimental"], json!(true));
    let solved = query(
        &doc,
        json!({"query": "simulation_range", "study": "ExternalFlow1", "best_by": "drag", "goal": "lowest"}),
    );
    assert_eq!(solved["current"], json!(true));
    assert_eq!(solved["rows"][1]["values"], json!({"D": 24.0}));
    assert_eq!(solved["rows"][1]["texts"], json!({"D": "24 mm"}));
    let area = &row(&solved["numbers"], "frontal_area")["values"];
    assert!((number(&area[0]) - 400.0).abs() < 1.0 && (number(&area[1]) - 480.0).abs() < 1.0);
    let drag = &row(&solved["numbers"], "drag")["values"];
    assert!((number(&drag[0]) - alone).abs() <= 1e-12 * alone);
    assert!(number(&drag[1]) > alone);
    assert_eq!(solved["best"]["step"], json!(1));
    let lines = row(&solved["curves"], "drag")["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 2);

    // Nothing of the design changed: its file, its undo steps, its result.
    assert_eq!(doc.to_json(), file);
    assert_eq!(doc.undo_label().map(str::to_owned), undo);
    let compared = query(
        &doc,
        json!({"query": "simulation_comparison", "study": "ExternalFlow1"}),
    );
    assert_eq!(compared["present"], json!("current"));
    // An airflow's numbers, curves and settings with their units.
    let drag = row(&compared["numbers"], "drag_coefficient");
    assert_eq!(drag["unit"], json!(""));
    assert_eq!(row(&compared["numbers"], "drag")["unit"], json!("N"));
    let curve = row(&compared["curves"], "drag");
    assert_eq!(
        (&curve["unit"], &curve["over"], &curve["over_unit"]),
        (&json!("N"), &json!("time"), &json!("s"))
    );
    let speed = row(&compared["settings"], "speed");
    assert_eq!(speed["unit"], json!("m/s"));
    assert_eq!(speed["differs"], json!(false));

    // The design takes a step's values, and the kept result's back.
    command(
        &mut doc,
        json!({"cmd": "use_simulation_values", "name": "ExternalFlow1", "step": 2}),
    );
    assert_eq!(length(&doc), 24.0);
    let compared = query(
        &doc,
        json!({"query": "simulation_comparison", "study": "ExternalFlow1"}),
    );
    assert_eq!(compared["present"], json!("out_of_date"));
    command(
        &mut doc,
        json!({"cmd": "use_simulation_values", "name": "ExternalFlow1", "result": "As drawn"}),
    );
    assert_eq!(length(&doc), 20.0);

    // A step whose design fails is a row with why. The other is the design as
    // it is: without a results folder too it takes the result the study has in
    // this session and is not solved again (mitcad#6541), unlike the 24 mm one
    // above.
    let took = |solved: &Value| number(&solved["rows"][1]["seconds"]);
    let one_solve = took(&solved);
    command(
        &mut doc,
        json!({"cmd": "solve_simulation_range", "name": "ExternalFlow1", "gpu": false,
               "parameters": range("0 mm", "20 mm", 2)}),
    );
    let solved = query(
        &doc,
        json!({"query": "simulation_range", "study": "ExternalFlow1", "best_by": "drag"}),
    );
    assert_eq!(solved["ended"], json!("done"));
    let again = took(&solved);
    assert!(again < 0.5 * one_solve, "{again} s after {one_solve} s");
    let why = solved["rows"][0]["failure"].as_str().unwrap();
    assert!(why.starts_with("Box1 fails: "), "{why}");
    let drag = &row(&solved["numbers"], "drag")["values"];
    assert_eq!(drag[0], Value::Null);
    assert!((number(&drag[1]) - alone).abs() <= 1e-12 * alone);
    assert_eq!(solved["best"]["step"], json!(2));
    let said = refused(
        &mut doc,
        json!({"cmd": "use_simulation_values", "name": "ExternalFlow1", "step": 1}),
    );
    assert!(said.contains("has no result: Box1 fails"), "{said}");

    // A study made again under the name has no range of the deleted one's
    // (mitcad#7414).
    command(
        &mut doc,
        json!({"cmd": "delete_simulation_study", "name": "ExternalFlow1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "kind": "airflow", "bodies": ["F1.b0"]}),
    );
    let state = json!({"query": "simulation_range", "study": "ExternalFlow1"});
    assert_eq!(query(&doc, state)["solved"], json!(false));

    a_range_stopped_on_its_way_keeps_its_finished_steps(&cache, alone);
}

/// Stopped from another thread once a step is finished: the design as it is,
/// whose result (its drag `alone`) is in the folder `cache`. An airflow is
/// these tests' whole cost, so the finished step is not solved once more
/// (mitcad#6558); the one stopped is a solve on its way.
fn a_range_stopped_on_its_way_keeps_its_finished_steps(cache: &str, alone: f64) {
    let doc = design();
    let request = json!({"cmd": "solve_simulation_range", "name": "ExternalFlow1", "gpu": false,
                         "cache": cache, "parameters": range("20 mm", "24 mm", 5)})
    .to_string();
    let job = prepare_simulation_range(&doc, &request).expect("a job");
    let answer = std::thread::scope(|scope| {
        let solving = scope.spawn(|| job.run());
        while job.progress()["done"] == json!(0) && !solving.is_finished() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        job.cancel();
        solving.join().unwrap()
    })
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(answer["ended"], json!("cancelled"));
    let rows = answer["rows"].as_array().unwrap().len();
    assert!((1..5).contains(&rows), "{rows}");
    assert_eq!(answer["steps"], json!(5));
    let kept = query(
        &doc,
        json!({"query": "simulation_range", "study": "ExternalFlow1"}),
    );
    assert_eq!(kept["rows"].as_array().unwrap().len(), rows);
    let drag = number(&row(&kept["numbers"], "drag")["values"][0]);
    assert!((drag - alone).abs() <= 1e-12 * alone, "{drag} for {alone}");
    assert_eq!(length(&doc), 20.0);
}

#[test]
fn a_range_that_cannot_be_is_refused_in_words() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "H", "expression": "20 mm", "unit": "mm"}),
    );
    let mut said = |parameters: Value| {
        refused(
            &mut doc,
            json!({"cmd": "solve_simulation_range", "name": "ExternalFlow1", "parameters": parameters}),
        )
    };
    for (parameters, words) in [
        (json!([]), "a range has one or two parameters"),
        (
            json!([{"parameter": "H", "first": 1, "last": 2, "steps": 2}]),
            "H is not one of ExternalFlow1's parameters",
        ),
        (
            json!([{"parameter": "X", "first": 1, "last": 2, "steps": 2}]),
            "there is no parameter X",
        ),
        (
            range("20 mm", "24 mm", 1),
            "the steps of D must be from 2 to 50",
        ),
        (
            range("20 mm", "20 mm", 2),
            "the first and the last value of D must be two different numbers",
        ),
    ] {
        let said = said(parameters);
        assert!(said.contains(words), "{said}");
    }
    // At most 200 steps in all.
    command(
        &mut doc,
        json!({"cmd": "set_simulation_parameters", "name": "ExternalFlow1", "parameters": ["D", "H"]}),
    );
    let many = json!([{"parameter": "D", "first": 20, "last": 24, "steps": 15},
                      {"parameter": "H", "first": 20, "last": 24, "steps": 14}]);
    let said = refused(
        &mut doc,
        json!({"cmd": "solve_simulation_range", "name": "ExternalFlow1", "parameters": many}),
    );
    assert!(said.contains("the range has 210 steps"), "{said}");
    let answer = query(
        &doc,
        json!({"query": "simulation_range", "study": "ExternalFlow1"}),
    );
    assert_eq!(answer["solved"], json!(false));
}

#[test]
fn a_range_stopped_before_it_began_keeps_nothing() {
    let doc = design();
    // The first step's block has no length: a finished row at once, with why.
    let request = json!({"cmd": "solve_simulation_range", "name": "ExternalFlow1", "gpu": false,
                         "parameters": range("0 mm", "24 mm", 5)})
    .to_string();
    let job = prepare_simulation_range(&doc, &request).expect("a job");
    assert_eq!(job.progress()["steps"], json!(5));
    job.cancel();
    let said = match job.run() {
        Ok(answer) => panic!("not cancelled: {answer}"),
        Err(e) => e.to_string(),
    };
    assert_eq!(said, "ExternalFlow1: the analysis was canceled");
    let state = query(
        &doc,
        json!({"query": "simulation_range", "study": "ExternalFlow1"}),
    );
    assert_eq!(state["solved"], json!(false));
    assert_eq!(length(&doc), 20.0);
}
