// SPDX-License-Identifier: MIT
//! Constraints and dimensions on Fit Point Spline tangent handles
//! (mitcad#3619, cloud report #1259) through the command interface: a
//! spline with fixed fit points is fully constrained by a level start
//! handle, its length, an inner handle's angle to it and its other side's
//! length, without construction lines; the solved tangents are written as
//! the fit points' own; undo, redo, a changed value and a saved and
//! reopened design keep it; handles a spline does not have are refused in
//! words.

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

fn rejected(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|r| panic!("{command} must fail, got {r}"))
        .unwrap_err()
        .to_string()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn entity<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

/// The measured value of the dimension of `kind` on `handle`.
fn measured(s: &Value, kind: &str, handle: &str) -> f64 {
    s["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["type"] == kind && d["handle"] == handle)
        .unwrap_or_else(|| panic!("no {kind} on {handle} in {s}"))["measured"]
        .as_f64()
        .unwrap()
}

fn assert_close(actual: f64, expected: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= 1e-6,
        "{what}: {actual} vs {expected}"
    );
}

/// A sketch with a fit point spline through four fixed points. Returns the
/// document, the spline and its fit points.
fn spline() -> (Document<MockKernel>, String, Vec<String>) {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let made = command(
        &mut d,
        json!({"cmd": "sketch.spline", "sketch": "F1",
               "points": [[0, 0], [10, 10], [20, 0], [30, 10]]}),
    );
    let curve = made["made"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|e| e.starts_with('c'))
        .unwrap()
        .to_owned();
    let s = sketch(&d);
    let points: Vec<String> = entity(&s, &curve)["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(points.len(), 4);
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": points}),
    );
    assert_eq!(sketch(&d)["dof"], 0, "fixed fit points hold the spline");
    (d, curve, points)
}

fn assert_full(s: &Value, start: &str, inner_after: &str, inner_before: &str, length: f64) {
    assert_eq!(s["dof"], 0, "fully constrained: {s}");
    assert!(s["conflicts"].as_array().unwrap().is_empty(), "{s}");
    assert_close(measured(s, "handle_length", start), length, "start length");
    assert_close(
        measured(s, "handle_length", inner_before),
        4.0,
        "inner length",
    );
    assert_close(
        measured(s, "handle_angle", inner_after),
        60f64.to_radians(),
        "inner angle",
    );
}

#[test]
fn a_spline_is_fully_constrained_by_its_handles_through_undo_redo_and_reopening() {
    let (mut d, c, p) = spline();
    let start = format!("{c}:{}:after", p[0]);
    let inner_after = format!("{c}:{}:after", p[2]);
    let inner_before = format!("{c}:{}:before", p[2]);
    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "handle_horizontal", "handle": start}}),
    );
    assert_eq!(sketch(&d)["dof"], 1, "a free tangent, its direction taken");
    let length = command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "handle_length", "handle": start}, "value": 5}),
    )["dimensions"][0]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "handle_angle", "handle": inner_after, "to": start},
               "value": "60 deg"}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "handle_length", "handle": inner_before}, "value": 4}),
    );
    assert_full(&sketch(&d), &start, &inner_after, &inner_before, 5.0);

    // The solved tangents are the fit points' own now.
    let s = sketch(&d);
    let own: Vec<&str> = entity(&s, &c)["tangents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["point"].as_str().unwrap())
        .collect();
    assert!(
        own.contains(&p[0].as_str()) && own.contains(&p[2].as_str()),
        "{own:?}"
    );

    // Undo takes the last length back, redo brings it again.
    command(&mut d, json!({"cmd": "undo"}));
    assert_eq!(sketch(&d)["dof"], 1);
    command(&mut d, json!({"cmd": "redo"}));
    assert_full(&sketch(&d), &start, &inner_after, &inner_before, 5.0);

    // A changed value moves the handle.
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": length,
               "value": 8}),
    );
    assert_full(&sketch(&d), &start, &inner_after, &inner_before, 8.0);

    // Saved and opened again: the same relations and handles.
    let json = d.to_json();
    let file: Value = serde_json::from_str(&json).unwrap();
    let written = &file["features"][0];
    assert!(
        written["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["type"] == "handle_horizontal" && w["handle"] == start.as_str()),
        "{written}"
    );
    assert!(
        written["dimensions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["type"] == "handle_angle" && w["to"] == start.as_str()),
        "{written}"
    );
    let mut opened = Document::from_json(&json, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(opened.to_json(), json, "saving again");
    assert_full(&sketch(&opened), &start, &inner_after, &inner_before, 8.0);
}

#[test]
fn handles_a_spline_does_not_have_are_refused_in_words() {
    let (mut d, c, p) = spline();
    let add =
        |kind: Value| json!({"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": kind});
    let e = rejected(
        &mut d,
        add(json!({"type": "handle_horizontal", "handle": format!("{c}:{}:before", p[0])})),
    );
    assert!(e.contains("no handle before its start"), "{e}");
    let e = rejected(
        &mut d,
        add(
            json!({"type": "handle_equal", "a": format!("{c}:{}:before", p[1]),
                   "b": format!("{c}:{}:after", p[1])}),
        ),
    );
    assert!(e.contains("share one tangent"), "{e}");
    let e = rejected(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "handle_length", "handle": format!("{c}:{}:after", p[3])},
               "value": 5}),
    );
    assert!(e.contains("no handle after its end"), "{e}");
    let e = rejected(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "handle_length", "handle": format!("{c}:{}:after", p[1])},
               "value": -5}),
    );
    assert!(e.contains("must be greater than zero"), "{e}");
    // Nothing was added.
    let s = sketch(&d);
    let none = |v: &Value| v.as_array().is_none_or(|a| a.is_empty());
    assert!(none(&s["constraints"]), "{s}");
    assert!(none(&s["dimensions"]), "{s}");
    assert_eq!(s["dof"], 0);
}
