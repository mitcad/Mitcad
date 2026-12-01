// SPDX-License-Identifier: MIT
//! The Expression and Value cells of the parameters table (mitcad#2672):
//! the `parameters` query's `shown_expression`, `number_text` and
//! `unclamped_number_text` leave out the unit the Unit column says; the
//! expression itself stays as saved and evaluates as before when the unit
//! changes.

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

fn parameter(doc: &Document<MockKernel>, name: &str) -> Value {
    let all: Value = serde_json::from_str(
        &doc.query(&json!({"query": "parameters"}).to_string())
            .unwrap(),
    )
    .unwrap();
    all.as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .cloned()
        .unwrap_or_else(|| panic!("no parameter {name}"))
}

/// What the Expression and Value cells show, and the saved expression.
fn cells(doc: &Document<MockKernel>, name: &str) -> (String, String, String) {
    let p = parameter(doc, name);
    (
        p["shown_expression"].as_str().unwrap().to_owned(),
        p["number_text"].as_str().unwrap().to_owned(),
        p["expression"].as_str().unwrap().to_owned(),
    )
}

fn owned(shown: &str, value: &str, saved: &str) -> (String, String, String) {
    (shown.to_owned(), value.to_owned(), saved.to_owned())
}

#[test]
fn bare_and_explicit_millimetres_show_the_same_number() {
    let mut doc = Document::new(MockKernel::default());
    // The reported case: a bare 10 (as an older design or a script has
    // it) and 10 mm, both in millimetres.
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "bare", "expression": "10", "unit": "mm"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "explicit", "expression": "10 mm", "unit": "mm"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "imperial", "expression": "1 in", "unit": "mm"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "formula", "expression": "explicit * 2 + 1 mm", "unit": "mm"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "label", "expression": "'10 mm'", "unit": "Text"}),
    );
    assert_eq!(cells(&doc, "bare"), owned("10", "10", "10"));
    assert_eq!(cells(&doc, "explicit"), owned("10", "10", "10 mm"));
    assert_eq!(cells(&doc, "imperial"), owned("1 in", "25.4", "1 in"));
    assert_eq!(
        cells(&doc, "formula"),
        owned("explicit * 2 + 1 mm", "21", "explicit * 2 + 1 mm")
    );
    assert_eq!(cells(&doc, "label"), owned("'10 mm'", "10 mm", "'10 mm'"));
    // The model's own texts keep their units.
    assert_eq!(parameter(&doc, "explicit")["text"], "10 mm");

    // A unit change: each expression as saved, evaluated as before.
    for name in ["bare", "explicit"] {
        command(
            &mut doc,
            json!({"cmd": "set_parameter", "name": name, "unit": "in"}),
        );
    }
    assert_eq!(parameter(&doc, "bare")["value"], 254.0);
    assert_eq!(cells(&doc, "bare"), owned("10", "10", "10"));
    assert_eq!(parameter(&doc, "explicit")["value"], 10.0);
    assert_eq!(cells(&doc, "explicit"), owned("10 mm", "0.393701", "10 mm"));
}

#[test]
fn a_limited_value_has_both_numbers_without_the_unit() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "width", "expression": "372 mm", "max": 300}),
    );
    let width = parameter(&doc, "width");
    assert_eq!(width["limited"], "max");
    assert_eq!(width["unclamped_text"], "372 mm");
    assert_eq!(width["unclamped_number_text"], "372");
    assert_eq!(width["text"], "300 mm");
    assert_eq!(width["number_text"], "300");
    assert_eq!(width["shown_expression"], "372");
}
