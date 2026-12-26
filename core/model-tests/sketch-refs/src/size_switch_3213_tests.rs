// SPDX-License-Identifier: MIT
//! A placed radius made a diameter and back (mitcad#3213, GitHub
//! mitcad/Mitcad#792; `sketch.set_diameter`): the dimension keeps its id,
//! curve, text position and whether it drives; a driving expression gets
//! `2 * (…)` or `0.5 * (…)` in front, which switching back takes off again
//! (and only that one); what used its parameter keeps the value it had and
//! follows the dimension at its own scale; a shared user parameter is never
//! changed; a driven dimension measures the other size and its reference's
//! users keep theirs. One undo step each, and the design saved and opened
//! again switches back the same way.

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

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn parameter(doc: &Document<MockKernel>, name: &str) -> Option<Value> {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .cloned()
}

fn value(doc: &Document<MockKernel>, name: &str) -> f64 {
    parameter(doc, name).unwrap_or_else(|| panic!("no parameter {name}"))["value"]
        .as_f64()
        .unwrap()
}

fn expression(doc: &Document<MockKernel>, name: &str) -> String {
    parameter(doc, name).unwrap_or_else(|| panic!("no parameter {name}"))["expression"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "sketch", "uid": "F1"}))
}

fn dimension(doc: &Document<MockKernel>, id: &str) -> Value {
    let s = sketch(doc);
    assert!(s["error"].is_null(), "{s}");
    s["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

/// The solved radius of curve `id`.
fn radius(doc: &Document<MockKernel>, id: &str) -> f64 {
    sketch(doc)["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id}"))["geometry"]["radius"]
        .as_f64()
        .unwrap()
}

#[track_caller]
fn assert_close(got: f64, want: f64) {
    assert!((got - want).abs() < 1e-9, "{got} != {want}");
}

fn switch(doc: &mut Document<MockKernel>, id: &str, diameter: bool) -> Value {
    command(
        doc,
        json!({"cmd": "sketch.set_diameter", "sketch": "F1", "dimension": id, "diameter": diameter}),
    )
}

fn added(result: &Value) -> String {
    result["dimensions"][0].as_str().unwrap().to_owned()
}

/// Sketch1 (F1) with a circle (`arc` false) or a half circle arc of radius
/// 10 about the origin, and its curve's id.
fn with_curve(arc: bool) -> (Document<MockKernel>, String) {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let made = if arc {
        command(
            &mut d,
            json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "three_point",
                   "start": [10, 0], "through": [0, 10], "end": [-10, 0]}),
        )
    } else {
        command(
            &mut d,
            json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center",
                   "center": [0, 0], "radius": 10}),
        )
    };
    let curve = made["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|e| e.starts_with('c'))
        .unwrap()
        .to_owned();
    (d, curve)
}

fn add_dimension(
    doc: &mut Document<MockKernel>,
    kind: &str,
    curve: &str,
    value: Option<&str>,
) -> String {
    let mut cmd = json!({"cmd": "sketch.add_dimension", "sketch": "F1",
                         "dimension": {"type": kind, "curve": curve}, "text": [14, 9]});
    match value {
        Some(v) => cmd["value"] = json!(v),
        None => cmd["driven"] = json!(true),
    }
    added(&command(doc, cmd))
}

#[test]
fn a_radius_expression_made_a_diameter_keeps_what_uses_it_at_its_scale() {
    let (mut d, c) = with_curve(false);
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "base", "value": "8 mm"}),
    );
    let k = add_dimension(&mut d, "radius", &c, Some("base + 2 mm"));
    assert_eq!(dimension(&d, &k)["value"], "d1");
    // Something that used the radius before the switch.
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "dep", "value": "d1 + 5 mm"}),
    );
    assert_close(value(&d, "dep"), 15.0);

    let result = switch(&mut d, &k, true);
    let dim = dimension(&d, &k);
    assert_eq!(dim["type"], "diameter", "{dim}");
    assert_eq!(dim["curve"], c.as_str(), "{dim}");
    assert_eq!(dim["text"], json!([14.0, 9.0]), "{dim}");
    assert!(dim.get("driven").is_none(), "{dim}");
    assert_eq!(dim["switched"], true, "{dim}");
    assert_eq!(dim["expression"], "2 * (base + 2 mm)", "{dim}");
    assert_close(dim["measured"].as_f64().unwrap(), 20.0);
    assert_close(radius(&d, &c), 10.0);
    // d1 is used: it keeps its value as half of the dimension's new
    // parameter, and what uses it still sees 10 mm.
    assert_eq!(dim["value"], "d2", "{dim}");
    assert_eq!(result["parameters"], json!(["d2"]), "{result}");
    assert_eq!(expression(&d, "d1"), "0.5 * d2");
    assert_close(value(&d, "d1"), 10.0);
    assert_close(value(&d, "dep"), 15.0);

    // A later change of its input: geometry and the use follow, each at
    // its own scale.
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "base", "value": "10 mm"}),
    );
    assert_close(dimension(&d, &k)["measured"].as_f64().unwrap(), 24.0);
    assert_close(radius(&d, &c), 12.0);
    assert_close(value(&d, "dep"), 17.0);

    // Undo and redo: one step.
    command(&mut d, json!({"cmd": "undo"}));
    command(&mut d, json!({"cmd": "undo"}));
    let dim = dimension(&d, &k);
    assert_eq!(dim["type"], "radius", "{dim}");
    assert_eq!(dim["value"], "d1", "{dim}");
    assert_eq!(expression(&d, "d1"), "base + 2 mm");
    assert!(parameter(&d, "d2").is_none());
    assert_close(value(&d, "dep"), 15.0);
    command(&mut d, json!({"cmd": "redo"}));
    command(&mut d, json!({"cmd": "redo"}));
    assert_eq!(dimension(&d, &k)["type"], "diameter");
    assert_close(value(&d, "dep"), 17.0);

    // Saved and opened again, then switched back: the factor comes off,
    // the dimension has d1 again and d2 goes.
    let mut d = Document::from_json(&d.to_json(), MockKernel::default()).unwrap();
    assert_eq!(dimension(&d, &k)["switched"], true);
    switch(&mut d, &k, false);
    let dim = dimension(&d, &k);
    assert_eq!(dim["type"], "radius", "{dim}");
    assert_eq!(dim["value"], "d1", "{dim}");
    assert_eq!(dim["expression"], "base + 2 mm", "{dim}");
    assert!(dim.get("switched").is_none(), "{dim}");
    assert_eq!(dim["text"], json!([14.0, 9.0]), "{dim}");
    assert!(parameter(&d, "d2").is_none());
    assert_close(radius(&d, &c), 12.0);
    assert_close(value(&d, "dep"), 17.0);
    // Switching to what it is already changes nothing.
    switch(&mut d, &k, false);
    assert_eq!(dimension(&d, &k)["expression"], "base + 2 mm");
}

#[test]
fn a_diameter_made_a_radius_and_back_does_not_stack_factors() {
    let (mut d, c) = with_curve(false);
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "w", "value": "16 mm"}),
    );
    let k = add_dimension(&mut d, "diameter", &c, Some("w + 4 mm"));
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "twice", "value": "d1 * 2"}),
    );
    assert_close(value(&d, "twice"), 40.0);
    for _ in 0..2 {
        switch(&mut d, &k, false);
        let dim = dimension(&d, &k);
        assert_eq!(dim["type"], "radius", "{dim}");
        assert_eq!(dim["expression"], "0.5 * (w + 4 mm)", "{dim}");
        assert_close(dim["measured"].as_f64().unwrap(), 10.0);
        assert_eq!(dim["value"], "d2", "{dim}");
        assert_eq!(expression(&d, "d1"), "2 * d2");
        assert_close(value(&d, "twice"), 40.0);
        switch(&mut d, &k, true);
        let dim = dimension(&d, &k);
        assert_eq!(dim["type"], "diameter", "{dim}");
        assert_eq!(dim["expression"], "w + 4 mm", "{dim}");
        assert_eq!(dim["value"], "d1", "{dim}");
        assert!(parameter(&d, "d2").is_none());
        assert_close(radius(&d, &c), 10.0);
        assert_close(value(&d, "twice"), 40.0);
    }
}

#[test]
fn a_leading_factor_of_the_users_own_stays_through_the_switches() {
    let (mut d, c) = with_curve(false);
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "w", "value": "6 mm"}),
    );
    let k = add_dimension(&mut d, "radius", &c, Some("2 * (w)"));
    switch(&mut d, &k, true);
    assert_eq!(dimension(&d, &k)["expression"], "2 * (2 * (w))");
    assert_close(radius(&d, &c), 12.0);
    switch(&mut d, &k, false);
    assert_eq!(dimension(&d, &k)["expression"], "2 * (w)");
    // A factor that is the switch's own inverse, typed by the user, is not
    // taken off: the switch adds its own.
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": k, "value": "0.5 * (w)"}),
    );
    switch(&mut d, &k, true);
    assert_eq!(dimension(&d, &k)["expression"], "2 * (0.5 * (w))");
    assert_close(radius(&d, &c), 3.0);
    switch(&mut d, &k, false);
    assert_eq!(dimension(&d, &k)["expression"], "0.5 * (w)");
    // A value typed after a switch is the user's: switching back puts the
    // factor in front of it.
    switch(&mut d, &k, true);
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": k, "value": "2 * (w + 1 mm)"}),
    );
    assert!(dimension(&d, &k).get("switched").is_none());
    switch(&mut d, &k, false);
    assert_eq!(dimension(&d, &k)["expression"], "0.5 * (2 * (w + 1 mm))");
    assert_close(radius(&d, &c), 7.0);
    // A plain number is scaled.
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": k, "value": "7.25"}),
    );
    switch(&mut d, &k, true);
    let dim = dimension(&d, &k);
    assert_close(dim["measured"].as_f64().unwrap(), 14.5);
    assert!(dim.get("switched").is_none(), "{dim}");
    switch(&mut d, &k, false);
    assert_close(dimension(&d, &k)["measured"].as_f64().unwrap(), 7.25);
    assert_close(radius(&d, &c), 7.25);
}

#[test]
fn a_shared_user_parameter_keeps_its_value_for_its_other_users() {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "r", "value": "6 mm"}),
    );
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "other", "value": "r * 3"}),
    );
    // The circles' ids, as their commands made them.
    let circles: Vec<String> = [0, 50]
        .iter()
        .map(|center| {
            let made = command(
                &mut d,
                json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center",
                       "center": [center, 0], "radius": 5}),
            );
            made["entities"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .find(|e| e.starts_with('c'))
                .unwrap()
                .to_owned()
        })
        .collect();
    let (c1, c2) = (circles[0].as_str(), circles[1].as_str());
    let k1 = add_dimension(&mut d, "radius", c1, Some("r"));
    let k2 = add_dimension(&mut d, "radius", c2, Some("r"));
    assert_eq!(dimension(&d, &k1)["value"], "r");

    switch(&mut d, &k1, true);
    let dim = dimension(&d, &k1);
    assert_eq!(dim["type"], "diameter", "{dim}");
    assert_eq!(dim["expression"], "2 * r", "{dim}");
    assert_ne!(dim["value"], "r", "{dim}");
    assert_close(dim["measured"].as_f64().unwrap(), 12.0);
    assert_eq!(expression(&d, "r"), "6 mm");
    assert_eq!(dimension(&d, &k2)["value"], "r");

    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "r", "value": "9 mm"}),
    );
    assert_close(dimension(&d, &k1)["measured"].as_f64().unwrap(), 18.0);
    assert_close(radius(&d, c1), 9.0);
    assert_close(radius(&d, c2), 9.0);
    assert_close(value(&d, "other"), 27.0);

    // Back: the dimension uses r itself again.
    switch(&mut d, &k1, false);
    let dim = dimension(&d, &k1);
    assert_eq!(dim["type"], "radius", "{dim}");
    assert_eq!(dim["value"], "r", "{dim}");
    assert_close(radius(&d, c1), 9.0);
    assert_close(value(&d, "other"), 27.0);
}

#[test]
fn a_driven_dimension_measures_the_other_size_and_its_users_keep_their_scale() {
    for arc in [false, true] {
        let (mut d, c) = with_curve(arc);
        // What drives the curve's size, and the driven radius beside it.
        let driving = add_dimension(&mut d, "radius", &c, Some("10"));
        let k = add_dimension(&mut d, "radius", &c, None);
        let dim = dimension(&d, &k);
        assert_eq!(dim["reference"], "d2", "{dim}");
        command(
            &mut d,
            json!({"cmd": "add_parameter", "name": "dep", "value": "d2 + 1 mm"}),
        );
        assert_close(value(&d, "dep"), 11.0);

        switch(&mut d, &k, true);
        let dim = dimension(&d, &k);
        assert_eq!(dim["type"], "diameter", "{arc} {dim}");
        assert_eq!(dim["driven"], true, "{arc} {dim}");
        assert_eq!(dim["text"], json!([14.0, 9.0]), "{dim}");
        assert_close(dim["measured"].as_f64().unwrap(), 20.0);
        assert_eq!(dim["reference"], "d3", "{arc} {dim}");
        assert_eq!(parameter(&d, "d3").unwrap()["kind"], "reference");
        assert_close(value(&d, "d3"), 20.0);
        assert_eq!(expression(&d, "d2"), "0.5 * d3");
        assert_close(value(&d, "dep"), 11.0);

        // The curve changes: the measure and its users follow, each at its
        // own scale.
        command(
            &mut d,
            json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": driving, "value": "15"}),
        );
        assert_close(dimension(&d, &k)["measured"].as_f64().unwrap(), 30.0);
        assert_close(value(&d, "d3"), 30.0);
        assert_close(value(&d, "dep"), 16.0);

        // Undo and redo.
        command(&mut d, json!({"cmd": "undo"}));
        command(&mut d, json!({"cmd": "undo"}));
        assert_eq!(dimension(&d, &k)["type"], "radius");
        assert_close(value(&d, "dep"), 11.0);
        command(&mut d, json!({"cmd": "redo"}));
        command(&mut d, json!({"cmd": "redo"}));
        assert_close(value(&d, "dep"), 16.0);

        // Saved, opened again and switched back: d2 measures again.
        let mut d = Document::from_json(&d.to_json(), MockKernel::default()).unwrap();
        switch(&mut d, &k, false);
        let dim = dimension(&d, &k);
        assert_eq!(dim["type"], "radius", "{arc} {dim}");
        assert_eq!(dim["driven"], true, "{arc} {dim}");
        assert_eq!(dim["reference"], "d2", "{arc} {dim}");
        assert_close(dim["measured"].as_f64().unwrap(), 15.0);
        assert_eq!(parameter(&d, "d2").unwrap()["kind"], "reference");
        assert!(parameter(&d, "d3").is_none());
        assert_close(value(&d, "dep"), 16.0);
    }
}

#[test]
fn a_driven_dimension_nothing_uses_keeps_its_reference() {
    let (mut d, c) = with_curve(true);
    add_dimension(&mut d, "radius", &c, Some("10"));
    let k = add_dimension(&mut d, "diameter", &c, None);
    assert_eq!(dimension(&d, &k)["reference"], "d2");
    switch(&mut d, &k, false);
    let dim = dimension(&d, &k);
    assert_eq!(dim["type"], "radius", "{dim}");
    assert_eq!(dim["reference"], "d2", "{dim}");
    assert_eq!(dim["comment"], "Sketch1 radius (driven)", "{dim}");
    assert_close(dim["measured"].as_f64().unwrap(), 10.0);
    assert_close(value(&d, "d2"), 10.0);
}

#[test]
fn only_radii_and_diameters_switch() {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [10, 0]}),
    );
    let k = added(&command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1", "driven": true,
               "dimension": {"type": "length", "line": "c1"}}),
    ));
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.set_diameter", "sketch": "F1", "dimension": k}),
    );
    assert!(error.contains("not a radius or a diameter"), "{error}");
}

/// mitcad#6697: an Equation Curve that uses the radius keeps its value, as
/// another parameter's formula does.
#[test]
fn an_equation_curve_that_uses_the_radius_keeps_its_value() {
    let (mut d, c) = with_curve(false);
    let k = add_dimension(&mut d, "radius", &c, Some("10 mm"));
    assert_eq!(dimension(&d, &k)["value"], "d1");
    command(
        &mut d,
        json!({"cmd": "sketch.equation_curve", "sketch": "F1", "y": "d1 * x / 10",
               "start": "20 mm", "end": "30 mm"}),
    );
    switch(&mut d, &k, true);
    let dim = dimension(&d, &k);
    assert_eq!(dim["type"], "diameter", "{dim}");
    assert_eq!(dim["value"], "d2", "{dim}");
    assert_eq!(expression(&d, "d1"), "0.5 * d2");
    assert_close(value(&d, "d1"), 10.0);
    assert_eq!(sketch(&d)["equations"][0]["y"], "d1 * x / 10");
}
