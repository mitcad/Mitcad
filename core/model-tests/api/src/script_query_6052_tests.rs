// SPDX-License-Identifier: MIT
//! A script's step that asks a query (mitcad#6052): its answer is the
//! step's, of the document after the steps before it, so that one opening
//! of a design answers for several changes in turn.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::{DocumentApi, ScriptApi};

fn plane() -> Value {
    json!({"cmd": "add_feature", "uid": "F1",
           "def": {"type": "construction_plane",
                   "definition": {"type": "offset", "plane": "xy", "distance": 5}}})
}

fn feature_count(answer: &Option<Value>) -> usize {
    answer.as_ref().expect("an answer")["features"]
        .as_array()
        .expect("the timeline's features")
        .len()
}

#[test]
fn a_query_step_answers_for_the_document_after_the_steps_before_it() {
    let mut doc = Document::new(MockKernel::default());
    let timeline = json!({"query": {"query": "timeline"}});
    let script = json!([
        timeline,
        plane(),
        timeline,
        {"comment": "Taken back."},
        {"cmd": "undo"},
        timeline,
    ]);
    let mut times = String::new();
    let answers = doc
        .run_script_steps(&script.to_string(), Some(&mut times))
        .unwrap();
    assert_eq!(answers.len(), 6);
    assert_eq!(feature_count(&answers[0]), 0);
    assert_eq!(feature_count(&answers[2]), 1);
    assert!(answers[3].is_none());
    assert_eq!(feature_count(&answers[5]), 0);
    assert!(
        times.contains("Timing steps[2] query timeline: "),
        "{times}"
    );
}

#[test]
fn a_refused_query_step_fails_the_script() {
    let mut doc = Document::new(MockKernel::default());
    let script = json!([{"query": {"query": "no_such_query"}}]);
    let error = doc.run_script(&script.to_string()).unwrap_err().to_string();
    assert!(error.starts_with("steps[0]: "), "{error}");
}

#[test]
fn the_run_script_command_gives_a_query_step_s_answer() {
    let mut doc = Document::new(MockKernel::default());
    let command = json!({"cmd": "run_script",
                         "steps": [plane(), {"query": {"query": "timeline"}}]});
    let answer: Value = serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap();
    let results = answer["results"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[1]["features"].as_array().unwrap().len(), 1);
}
