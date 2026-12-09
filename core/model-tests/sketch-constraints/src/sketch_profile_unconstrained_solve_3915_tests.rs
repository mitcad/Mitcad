// SPDX-License-Identifier: MIT
//! What Show Unconstrained Profile Curves reads of a sketch whose
//! constraints conflict or whose solve failed (mitcad#3915, a follow-up of
//! mitcad#3859): the `sketch` query's `solved`, `error` and `conflicts`, and
//! the profile curves' `fully_constrained` flags. Neither sketch says that
//! its profile curves are fully constrained: `solved` is false with an
//! error, a conflict has its `conflicts` and a failed solve none, and no
//! profile curve is flagged fully constrained. The app's messages for these
//! flags are the app.unit test `sketch_profile_verdict`.
//!
//! The sketch edits refuse a change that makes a sketch conflict or fail,
//! so the designs are opened from a file whose parameter was changed
//! elsewhere, as a design written by another version or by hand may be.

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

fn sketch(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn first(result: &Value, key: &str) -> String {
    result[key][0]
        .as_str()
        .unwrap_or_else(|| panic!("no {key} in {result}"))
        .to_owned()
}

fn entities(s: &Value) -> &Vec<Value> {
    s["entities"].as_array().unwrap()
}

/// A field of an entity of the sketch (a line's `end`).
fn field(s: &Value, id: &str, key: &str) -> String {
    entities(s)
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))[key]
        .as_str()
        .unwrap()
        .to_owned()
}

fn is_profile_curve(e: &Value) -> bool {
    e["type"] != json!("point") && e["construction"] != json!(true) && e["axis"].is_null()
}

/// The profile curves, as the app's SketchController::profileCurves takes
/// them: curves that are not construction geometry and not the axes.
fn profile_curves(s: &Value) -> Vec<String> {
    let mut ids: Vec<String> = entities(s)
        .iter()
        .filter(|e| is_profile_curve(e))
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect();
    ids.sort();
    ids
}

/// The profile curves whose `fully_constrained` flag is false: what Show
/// Unconstrained Profile Curves selects.
fn free_profile_curves(s: &Value) -> Vec<String> {
    let mut ids: Vec<String> = entities(s)
        .iter()
        .filter(|e| is_profile_curve(e) && e["fully_constrained"] != json!(true))
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect();
    ids.sort();
    ids
}

/// The ids of the query's conflict sets, all in one list.
fn conflict_items(s: &Value) -> Vec<String> {
    s["conflicts"]
        .as_array()
        .unwrap_or_else(|| panic!("no conflicts in {s}"))
        .iter()
        .flat_map(|set| set.as_array().cloned().unwrap_or_default())
        .filter_map(|id| id.as_str().map(str::to_owned))
        .collect()
}

/// Sketch1 (F1): a V of two profile lines from the fixed point (0, 0) up
/// to (16, 12) and down to the fixed point (25, 0), 20 and 15 mm long by
/// two length dimensions, so that both lines are fully constrained.
/// Returns the document, the two lines (sorted), the first length's
/// dimension and its parameter.
fn fixed_vee() -> (Document<MockKernel>, Vec<String>, String, String) {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let left = first(
        &command(
            &mut d,
            json!({"cmd": "sketch.add_point", "sketch": "F1", "at": [0, 0], "fixed": true}),
        ),
        "entities",
    );
    let right = first(
        &command(
            &mut d,
            json!({"cmd": "sketch.add_point", "sketch": "F1", "at": [25, 0], "fixed": true}),
        ),
        "entities",
    );
    let up = first(
        &command(
            &mut d,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": left, "end": [16, 12]}),
        ),
        "made",
    );
    let apex = field(&sketch(&d), &up, "end");
    let down = first(
        &command(
            &mut d,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": apex, "end": right}),
        ),
        "made",
    );
    let added = command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "length", "line": up}, "value": 20}),
    );
    let (dimension, parameter) = (first(&added, "dimensions"), first(&added, "parameters"));
    command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "length", "line": down}, "value": 15}),
    );
    let mut lines = vec![up, down];
    lines.sort();
    (d, lines, dimension, parameter)
}

/// The design saved as `d`, with the expression of parameter `name`
/// replaced, as a file written elsewhere may have it, opened and
/// recomputed.
fn opened_with(d: &Document<MockKernel>, name: &str, expression: &str) -> Document<MockKernel> {
    let mut file: Value = serde_json::from_str(&d.to_json()).unwrap();
    let parameter = file["parameters"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("no parameter {name} in the file"));
    parameter["expression"] = json!(expression);
    let mut opened = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    opened.recompute();
    opened
}

/// What the sketch with both lines in place says: solved, every profile
/// curve fully constrained, nothing to select.
fn assert_solved_and_fixed(s: &Value, lines: &[String]) {
    assert_eq!(s["solved"], true, "{s}");
    assert!(s["error"].is_null(), "{s}");
    assert!(conflict_items(s).is_empty(), "{s}");
    assert_eq!(s["dof"], 0, "{s}");
    assert_eq!(profile_curves(s), lines, "{s}");
    assert!(free_profile_curves(s).is_empty(), "{s}");
}

/// Neither line fully constrained, so that Show Unconstrained Profile
/// Curves selects both and never says that the profile curves are fully
/// constrained.
fn assert_no_profile_curve_confirmed(s: &Value, lines: &[String]) {
    assert_eq!(s["solved"], false, "{s}");
    assert!(s["error"].as_str().is_some_and(|e| !e.is_empty()), "{s}");
    assert_eq!(profile_curves(s), lines, "{s}");
    assert_eq!(free_profile_curves(s), lines, "{s}");
}

#[test]
fn lengths_that_no_longer_reach_conflict_and_confirm_no_profile_curve() {
    let (d, lines, dimension, parameter) = fixed_vee();
    assert_solved_and_fixed(&sketch(&d), &lines);
    // The first line 5 mm long: 5 + 15 mm cannot span the 25 mm between
    // the fixed ends, the lengths contradict each other.
    let opened = opened_with(&d, &parameter, "5");
    let s = sketch(&opened);
    assert_no_profile_curve_confirmed(&s, &lines);
    let items = conflict_items(&s);
    assert!(!items.is_empty(), "the conflict's sets: {s}");
    assert!(
        items.contains(&dimension),
        "{dimension} in the conflict: {s}"
    );
    // Back in reach: solved again, both lines fully constrained.
    let reopened = opened_with(&opened, &parameter, "20");
    assert_solved_and_fixed(&sketch(&reopened), &lines);
}

#[test]
fn a_length_below_zero_fails_the_solve_without_conflicts() {
    let (d, lines, _, parameter) = fixed_vee();
    // A length below zero: the dimension's value is refused by the solve,
    // which is no conflict of constraints.
    let opened = opened_with(&d, &parameter, "-5");
    let s = sketch(&opened);
    assert_no_profile_curve_confirmed(&s, &lines);
    assert!(conflict_items(&s).is_empty(), "{s}");
    let error = s["error"].as_str().unwrap();
    assert!(error.contains("must be greater than zero"), "{error}");
}
