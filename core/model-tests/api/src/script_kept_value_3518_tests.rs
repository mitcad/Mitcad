// SPDX-License-Identifier: MIT
//! A number of a query's answer kept by a script and compared later with
//! what was added to it (mitcad#3518): `"at"` with `"keep"` and
//! `"value_kept"`, and `"added"` (also beside `"volume_kept"`). A reported
//! design's Flat Pattern area or DXF entity count is checked that way when
//! its own value is not written in the script.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::ScriptApi;

fn doc() -> Document<MockKernel> {
    Document::new(MockKernel::default())
}

fn run(doc: &mut Document<MockKernel>, script: Value) -> Result<String, String> {
    doc.run_script(&script.to_string())
        .map_err(|e| e.to_string())
}

#[test]
fn a_kept_number_of_an_answer_compares_with_what_was_added() {
    let mut doc = doc();
    let document = json!({"query": "document"});
    run(
        &mut doc,
        json!([
            {"expect": {"query": document, "at": "features", "keep": "count"}},
            {"cmd": "sketch.create"},
            {"expect": {"query": document, "at": "features", "value_kept": "count", "added": 1}},
            {"comment": "kept again, then nothing added"},
            {"expect": {"query": document, "at": "features", "keep": "count"}},
            {"expect": {"query": document, "at": "features", "value_kept": "count"}},
        ]),
    )
    .unwrap();

    // Another amount added fails, naming both numbers.
    let error = run(
        &mut doc,
        json!([
            {"expect": {"query": document, "at": "features", "keep": "count"}},
            {"cmd": "sketch.create"},
            {"expect": {"query": document, "at": "features", "value_kept": "count", "added": 2}},
        ]),
    )
    .unwrap_err();
    assert!(
        error.starts_with("steps[2]: expected features of"),
        "{error}"
    );
    assert!(
        error.ends_with("to be the value kept as count plus 2, 3, got 2"),
        "{error}"
    );
}

#[test]
fn a_kept_number_needs_its_query_path_and_name() {
    let mut doc = doc();
    let document = json!({"query": "document"});
    let mut failing = |step: Value| run(&mut doc, json!([step])).unwrap_err();
    assert_eq!(
        failing(json!({"expect": {"query": document, "at": "features", "value_kept": "none"}})),
        "steps[0]: expected a value kept as none by an earlier step"
    );
    assert_eq!(
        failing(json!({"expect": {"query": document, "at": "features"}})),
        "steps[0]: expected \"keep\" or \"value_kept\" beside \"at\""
    );
    assert_eq!(
        failing(json!({"expect": {"at": "features", "keep": "count"}})),
        "steps[0]: expected \"query\" and \"at\" to keep or compare a number of"
    );
    let missing = failing(json!({"expect": {"query": document, "at": "no.such", "keep": "x"}}));
    assert!(
        missing.starts_with("steps[0]: expected a number at no.such in the answer to"),
        "{missing}"
    );
    assert_eq!(
        failing(json!({"expect": {"added": 1}})),
        "steps[0]: expected \"added\" beside \"volume_kept\" or \"value_kept\""
    );
}
