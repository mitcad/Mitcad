// SPDX-License-Identifier: MIT
//! A configuration rule that warns without refusing (mitcad#2691): the
//! `warn` action allows the combination and reports its message in the
//! `configure` command's and query's answer, on the form, through the
//! design file and in Check Rules; it never narrows, never refuses and the
//! cascade ignores it.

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
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(error) => error.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn text(doc: &Document<MockKernel>, name: &str) -> String {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .and_then(|p| p["text"].as_str())
        .unwrap_or_else(|| panic!("no parameter {name}"))
        .to_owned()
}

const THIN: &str = "a wall this thin may break when the box is opened";

/// A cable box with two published options, Lid and Thickness: a wall
/// thinner than 1 mm is allowed with a warning, a hinged lid needs a wall
/// of at least 1.2 mm, and a warning for a wall above 5 mm never applies.
fn cable_box() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for step in [
        json!({"cmd": "add_parameter", "name": "Thickness", "expression": "2 mm",
               "values": ["0.8 mm", "1.2 mm", "2 mm"], "published": true}),
        json!({"cmd": "add_parameter", "name": "Lid", "expression": "'flat'",
               "values": ["'flat'", "'hinged'"], "published": true}),
        json!({"cmd": "set_configurations", "configurations": {
        "options": ["Lid", "Thickness"],
        "rules": [
            {"name": "Thin wall", "when": "Thickness < 1 mm", "then": [{"warn": THIN}]},
            {"name": "Hinge needs a wall", "when": "Lid = 'hinged'",
             "then": [{"option": "Thickness", "min": "1.2 mm"}]},
            {"name": "Too thick", "when": "Thickness > 5 mm",
             "then": [{"warn": "a wall this thick wastes material"}]}
        ]}}),
    ] {
        command(&mut doc, step);
    }
    doc
}

fn thin_warning() -> Value {
    json!([{"rule": "Thin wall", "message": THIN,
            "text": format!("the rule Thin wall: {THIN}"),
            "parameters": ["Thickness"]}])
}

#[test]
fn configure_allows_a_warned_combination_and_reports_the_warning() {
    let mut doc = cable_box();
    // The query: nothing moves, nothing is refused, the warning is apart
    // from the problems.
    let report = query(
        &doc,
        json!({"query": "configure", "values": {"Thickness": "0.8 mm"}}),
    );
    assert_eq!(report["refused"], Value::Null, "{report}");
    assert_eq!(report["moves"], json!([]));
    assert_eq!(report["problems"], json!([]));
    assert_eq!(report["warnings"], thin_warning());
    // The warning narrows nothing: Thickness keeps all of its values.
    let thickness = report["options"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["name"] == "Thickness")
        .unwrap();
    assert_eq!(thickness["allowed"]["values"].as_array().unwrap().len(), 3);
    assert_eq!(thickness["restricted_by"], json!([]));
    // Nothing was changed by the query.
    assert_eq!(text(&doc, "Thickness"), "2 mm");
    assert_eq!(
        query(&doc, json!({"query": "configure"}))["warnings"],
        json!([])
    );

    // The command: one undo step, the value kept, the warning answered.
    let answer = command(
        &mut doc,
        json!({"cmd": "configure", "values": {"Thickness": "0.8 mm"}}),
    );
    assert_eq!(answer["refused"], Value::Null, "{answer}");
    assert_eq!(answer["moves"], json!([]));
    assert_eq!(answer["changed"], json!(["Thickness"]));
    assert_eq!(answer["warnings"], thin_warning());
    assert_eq!(text(&doc, "Thickness"), "0.8 mm");
    // The same values again: still warned.
    let again = command(
        &mut doc,
        json!({"cmd": "configure", "values": {"Thickness": "0.8 mm"}}),
    );
    assert_eq!(again["warnings"], thin_warning());
    // A plain set_parameter is not refused either, and the cascade moves
    // nothing for a warning.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(text(&doc, "Thickness"), "2 mm");
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Thickness", "expression": "0.8 mm"}),
    );
    assert_eq!(text(&doc, "Thickness"), "0.8 mm");
    assert_eq!(text(&doc, "Lid"), "flat");
    // Another rule still moves as before, and the warning goes with the
    // value it was about.
    let hinged = command(
        &mut doc,
        json!({"cmd": "configure", "values": {"Lid": "hinged"}}),
    );
    assert_eq!(hinged["refused"], Value::Null, "{hinged}");
    assert_eq!(hinged["moves"][0]["option"], "Thickness");
    assert_eq!(hinged["moves"][0]["rule"], "Hinge needs a wall");
    assert_eq!(text(&doc, "Thickness"), "1.2 mm");
    assert_eq!(hinged["warnings"], json!([]));
}

#[test]
fn the_form_shows_the_warning_at_the_top_and_on_the_fields_its_rule_names() {
    let mut doc = cable_box();
    let form = query(&doc, json!({"query": "form"}));
    assert_eq!(form["warnings"], json!([]));
    command(
        &mut doc,
        json!({"cmd": "configure", "values": {"Thickness": "0.8 mm"}}),
    );
    let form = query(&doc, json!({"query": "form"}));
    assert_eq!(form["warnings"], thin_warning());
    assert_eq!(form["problems"], json!([]), "{form}");
    let field = |name: &str| {
        form["fields"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["name"] == name)
            .cloned()
            .unwrap_or_else(|| panic!("no field {name}: {form}"))
    };
    assert_eq!(field("Thickness")["warnings"], json!([THIN]));
    assert_eq!(field("Lid")["warnings"], json!([]));
}

#[test]
fn a_warning_rule_goes_through_the_design_file() {
    let mut doc = cable_box();
    command(
        &mut doc,
        json!({"cmd": "configure", "values": {"Thickness": "0.8 mm"}}),
    );
    let file = doc.to_json();
    assert!(file.contains("\"warn\""), "{file}");
    let reopened = Document::from_json(&file, MockKernel::default()).unwrap();
    assert_eq!(
        query(&reopened, json!({"query": "configure"}))["warnings"],
        thin_warning()
    );
    assert_eq!(
        query(&reopened, json!({"query": "form"}))["warnings"],
        thin_warning()
    );
}

#[test]
fn check_rules_finds_a_warning_rule_that_never_applies_and_allows_warned_values() {
    let doc = cable_box();
    let report = query(&doc, json!({"query": "check_rules"}));
    assert_eq!(report["combinations"], 6, "{report}");
    assert_eq!(report["never_applies"], json!(["Too thick"]));
    // A warning refuses nothing: 0.8 mm is allowed (with a flat lid).
    assert_eq!(report["never_allowed"], json!([]));
    assert_eq!(report["unrepairable"], json!([]));
    assert!(
        report["lines"]
            .as_array()
            .unwrap()
            .contains(&json!("the rule Too thick never applies")),
        "{report}"
    );
}

#[test]
fn a_warning_is_an_action_of_its_own() {
    let mut doc = cable_box();
    let e = refused(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Lid", "Thickness"],
            "rules": [{"name": "Both", "then": [{"warn": "thin", "forbid": "never"}]}]}}),
    );
    assert!(e.contains("an action has two kinds"), "{e}");
    assert!(e.contains("warn"), "{e}");
}
