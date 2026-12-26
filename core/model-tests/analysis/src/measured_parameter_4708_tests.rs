// SPDX-License-Identifier: MIT
//! Measured Parameter (mitcad#4708, GitHub #1590) with the mock kernel,
//! whose `measure` gives an edge's length (`measures_edge_lengths`; a
//! box's edges lie on its bounds, `box_edges`): the total length of a
//! box's edges kept in a reference parameter at the feature's place in the
//! timeline, used by name as an Extrude's Distance after it, which follows
//! when the box changes; a pick that is gone fails the feature and keeps
//! the last value; Undo takes the feature and its parameter away in one
//! step; a feature before it cannot use the name; the distance across two
//! parallel faces; refusals of picks that do not give the value. The real
//! kernel's lengths, areas and angles are `tools/cli/tests/measured_parameter.json`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, value: Value) -> String {
    match doc.command(&value.to_string()) {
        Ok(answer) => panic!("{value} was done: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    let answer = doc
        .query(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn parameter(doc: &Document<MockKernel>, name: &str) -> Option<Value> {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .cloned()
}

fn value_of(doc: &Document<MockKernel>, name: &str) -> f64 {
    let found = parameter(doc, name).unwrap_or_else(|| panic!("no parameter {name}"));
    found["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("{found} has no value"))
}

fn status(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))
}

/// The height of a body: its bounds along z.
fn height(doc: &Document<MockKernel>, body: &str) -> f64 {
    let shape = doc
        .body_shape(body.parse().unwrap())
        .unwrap_or_else(|| panic!("no body {body}"));
    let bounds = shape.bounds.expect("bounds");
    bounds.max[2] - bounds.min[2]
}

#[track_caller]
fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "{actual} instead of {expected}"
    );
}

/// A 60 x 40 x 20 box (Box1, F1, its length `L`), with a kernel that
/// measures edge lengths.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    doc.kernel().measures_selections.set(true);
    doc.kernel().measures_edge_lengths.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": "L = 60", "width": 40, "height": 20, "operation": "new_body"}}),
    );
    doc
}

fn edge(name: &str) -> Value {
    json!({"geometry": {"body": "F1.b0", "edge": name}})
}

/// The box's edges along x (60), y (40) and z (20), as Measure's
/// Selection 1 holds them.
fn three_edges() -> Value {
    json!([
        edge("E{F1:side0|F1:top}"),
        edge("E{F1:side1|F1:top}"),
        edge("E{F1:side0|F1:side1}")
    ])
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    let added = command(doc, json!({"cmd": "add_feature", "def": def}));
    added["uid"].as_str().unwrap().to_owned()
}

/// The measured parameter `total_length1` of the three edges, then a 10 x
/// 10 square at (100, 0) extruded by it: the measured parameter's uid
/// and the extrusion's body.
fn measured_and_extruded(doc: &mut Document<MockKernel>) -> (String, String) {
    let measured = add(
        doc,
        json!({"type": "measured_parameter", "parameter": "total_length1 = 120 mm",
               "value": "total_length", "picks": three_edges()}),
    );
    let sketch = command(doc, json!({"cmd": "sketch.create"}));
    let sketch = sketch["uid"].as_str().unwrap().to_owned();
    command(
        doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [100, 0],
               "width": 10, "height": 10}),
    );
    let extrude = add(
        doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
               "extent": {"type": "distance", "distance": "total_length1"},
               "operation": "new_body"}),
    );
    (measured, format!("{extrude}.b0"))
}

#[test]
fn a_total_length_drives_a_later_extrude_and_follows_the_edges() {
    let mut doc = block();
    let (measured, body) = measured_and_extruded(&mut doc);
    assert_eq!(
        status(&doc, &measured)["status"],
        "ok",
        "{}",
        status(&doc, &measured)
    );
    near(value_of(&doc, "total_length1"), 120.0);
    let kept = parameter(&doc, "total_length1").unwrap();
    assert_eq!(kept["kind"], "reference", "{kept}");
    near(height(&doc, &body), 120.0);
    // A longer box: its x edge is 80, the total 140, the extrusion 140.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "L", "value": 80}),
    );
    assert_eq!(status(&doc, &measured)["status"], "ok");
    near(value_of(&doc, "total_length1"), 140.0);
    near(height(&doc, &body), 140.0);
    // It is read-only, as a driven dimension's reference.
    let error = refused(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "total_length1", "value": 5}),
    );
    assert!(!error.is_empty());
    near(value_of(&doc, "total_length1"), 140.0);
}

#[test]
fn a_gone_pick_fails_the_feature_and_keeps_the_last_value() {
    let mut doc = block();
    let (measured, body) = measured_and_extruded(&mut doc);
    near(value_of(&doc, "total_length1"), 120.0);
    command(&mut doc, json!({"cmd": "suppress_feature", "uid": "F1"}));
    let failed = status(&doc, &measured);
    assert_eq!(failed["status"], "error", "{failed}");
    let error = failed["error"].as_str().unwrap_or_default().to_owned();
    assert!(error.contains("to measure is gone"), "{error}");
    // The last value stays, and so does what uses it.
    near(value_of(&doc, "total_length1"), 120.0);
    near(height(&doc, &body), 120.0);
}

#[test]
fn undo_takes_the_feature_and_its_parameter_away_in_one_step() {
    let mut doc = block();
    let before = query(&doc, json!({"query": "timeline"}));
    let measured = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "total_length1 = 120 mm",
               "value": "total_length", "picks": three_edges()}),
    );
    assert_eq!(status(&doc, &measured)["status"], "ok");
    assert!(parameter(&doc, "total_length1").is_some());
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(parameter(&doc, "total_length1").is_none());
    assert_eq!(query(&doc, json!({"query": "timeline"})), before);
}

#[test]
fn a_feature_before_it_cannot_use_the_name() {
    let mut doc = block();
    let (_, _) = measured_and_extruded(&mut doc);
    let error = refused(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "L", "expression": "total_length1 / 2"}),
    );
    assert!(
        error.contains("total_length1 is what MeasuredParameter1 measures")
            && error.contains("Box1, before MeasuredParameter1 in the timeline"),
        "{error}"
    );
}

#[test]
fn the_distance_across_two_parallel_faces() {
    let mut doc = block();
    let measured = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "distance1 = 40 mm",
               "value": "distance",
               "picks": [{"geometry": {"body": "F1.b0", "face": "F1:side0"}}],
               "second": [{"geometry": {"body": "F1.b0", "face": "F1:side2"}}]}),
    );
    assert_eq!(
        status(&doc, &measured)["status"],
        "ok",
        "{}",
        status(&doc, &measured)
    );
    near(value_of(&doc, "distance1"), 40.0);
}

#[test]
fn picks_that_do_not_give_the_value_are_refused() {
    let mut doc = block();
    // A distance needs a second pick.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "measured_parameter",
               "parameter": "distance1 = 1 mm", "value": "distance", "picks": three_edges()}}),
    );
    assert!(
        error.contains("between one pick and one second pick"),
        "{error}"
    );
    // One length is of one pick.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "measured_parameter",
               "parameter": "length1 = 1 mm", "value": "length", "picks": three_edges()}}),
    );
    assert!(error.contains("measured on one pick"), "{error}");
    // A face has no length of an edge: the feature fails and says so.
    let measured = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "length1 = 1 mm", "value": "length",
               "picks": [{"geometry": {"body": "F1.b0", "face": "F1:top"}}]}),
    );
    let failed = status(&doc, &measured);
    assert_eq!(failed["status"], "error", "{failed}");
    assert!(
        failed["error"]
            .as_str()
            .unwrap_or_default()
            .contains("has no length"),
        "{failed}"
    );
}

/// mitcad#6560 (GitHub mitcad/Mitcad#1916): the measured value named
/// `Pattern Extent` is refused for its space, nothing is added;
/// `PatternExtent` is taken.
#[test]
fn a_name_with_a_space_is_refused_for_the_space() {
    let mut doc = block();
    let named = |name: &str| {
        json!({"cmd": "add_feature", "def": {"type": "measured_parameter",
               "parameter": format!("{name} = 120 mm"), "value": "total_length",
               "picks": three_edges()}})
    };
    let before = query(&doc, json!({"query": "parameters"}));
    let error = refused(&mut doc, named("Pattern Extent"));
    assert!(
        error.contains(
            "Pattern Extent is not a parameter name: a name has no spaces, \
             use letters, digits and _"
        ),
        "{error}"
    );
    assert!(!error.contains("compare"), "{error}");
    assert_eq!(query(&doc, json!({"query": "parameters"})), before);
    command(&mut doc, named("PatternExtent"));
    near(value_of(&doc, "PatternExtent"), 120.0);
}
