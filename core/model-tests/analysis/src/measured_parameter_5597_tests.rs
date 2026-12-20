// SPDX-License-Identifier: MIT
//! Measured Parameter of Measure's Axis distance and Maximum distance
//! (mitcad#5597, after mitcad#5531's Main Distance), with the mock kernel:
//! two upright round bodies stand for two parallel 8.5 mm holes, the second
//! at `pitch` along X. The mock describes their round faces as cylinders
//! (`surfaces`) and answers points on them (`cylinder_points`), so the
//! test moves the second cylinder's surface with `pitch` as the real
//! kernel's geometry would move. `axis_distance` keeps the axes' distance
//! and `maximum_distance` the farthest points across the axes, the values
//! the `measure` query gives the same picks, and both follow when the hole
//! moves; picks without them fail the feature and say why. The real
//! kernel's holes are `tools/cli/tests/measured_parameter.json`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The holes' radius: 8.5 mm across.
const RADIUS: f64 = 4.25;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    let answer = doc
        .query(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn value_of(doc: &Document<MockKernel>, name: &str) -> f64 {
    let found = query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .cloned()
        .unwrap_or_else(|| panic!("no parameter {name}"));
    found["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("{found} has no value"))
}

fn status(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))
}

#[track_caller]
fn ok(doc: &Document<MockKernel>, uid: &str) {
    let found = status(doc, uid);
    assert_eq!(found["status"], "ok", "{found}");
}

#[track_caller]
fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "{actual} instead of {expected}"
    );
}

/// The round face `face` of a cylinder made at (x, 0): an upright cylinder
/// of the holes' radius about its axis, as the mock describes it.
fn round_at(doc: &Document<MockKernel>, face: &str, x: f64) {
    doc.kernel().surfaces.borrow_mut().insert(
        face.to_owned(),
        SurfaceGeometry::Cylinder {
            origin: [x, 0.0, 5.0],
            axis: [0.0, 0.0, 1.0],
            radius: RADIUS,
        },
    );
}

fn wall(feature: &str) -> Value {
    json!({"geometry": {"body": format!("{feature}.b0"), "face": format!("{feature}:side0")}})
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    let added = command(doc, json!({"cmd": "add_feature", "def": def}));
    added["uid"].as_str().unwrap().to_owned()
}

/// The two holes' walls: F1 at (0, 0), F2 at (`pitch`, 0) with `pitch`
/// 35 mm, both 10 high, 8.5 across.
fn two_holes() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures_selections.set(true);
    doc.kernel().cylinder_points.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "pitch", "value": "35 mm"}),
    );
    for center in [json!([0, 0]), json!(["pitch", 0])] {
        add(
            &mut doc,
            json!({"type": "cylinder", "plane": {"type": "origin", "plane": "xy"},
                   "center": center, "diameter": 8.5, "height": 10, "operation": "new_body"}),
        );
    }
    round_at(&doc, "F1:side0", 0.0);
    round_at(&doc, "F2:side0", 35.0);
    doc
}

/// The two walls' Axis distance (F3) and Maximum distance (F4), as Make
/// Parameter… on Measure's rows adds them.
fn both_parameters(doc: &mut Document<MockKernel>) -> (String, String) {
    let axis = add(
        doc,
        json!({"type": "measured_parameter", "parameter": "axis_distance1 = 1 mm",
               "value": "axis_distance", "picks": [wall("F1")], "second": [wall("F2")]}),
    );
    let maximum = add(
        doc,
        json!({"type": "measured_parameter", "parameter": "maximum_distance1 = 1 mm",
               "value": "maximum_distance", "picks": [wall("F1")], "second": [wall("F2")]}),
    );
    (axis, maximum)
}

/// What the `measure` query gives the two walls between them.
fn measured(doc: &Document<MockKernel>) -> Value {
    query(
        doc,
        json!({"query": "measure", "a": {"body": "F1.b0", "face": "F1:side0"},
               "b": {"body": "F2.b0", "face": "F2:side0"}}),
    )["between"]
        .clone()
}

#[test]
fn axis_and_maximum_distances_follow_a_moved_hole() {
    let mut doc = two_holes();
    let (axis, maximum) = both_parameters(&mut doc);
    ok(&doc, &axis);
    ok(&doc, &maximum);
    // The axes 35 apart; the farthest points 35 + 4.25 + 4.25 apart, as
    // Measure's Axis and Maximum distance rows show them.
    near(value_of(&doc, "axis_distance1"), 35.0);
    near(value_of(&doc, "maximum_distance1"), 43.5);
    let between = measured(&doc);
    near(
        value_of(&doc, "axis_distance1"),
        between["axis_distance"].as_f64().unwrap(),
    );
    near(
        value_of(&doc, "maximum_distance1"),
        between["max_distance"].as_f64().unwrap(),
    );
    // The kinds and their unit: lengths of the document's unit.
    let def = status(&doc, &axis)["def"].clone();
    assert_eq!(def["value"], "axis_distance", "{def}");
    let def = status(&doc, &maximum)["def"].clone();
    assert_eq!(def["value"], "maximum_distance", "{def}");

    // The second hole moved to 50 along X: both follow.
    round_at(&doc, "F2:side0", 50.0);
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "pitch", "value": 50}),
    );
    ok(&doc, &axis);
    ok(&doc, &maximum);
    near(value_of(&doc, "axis_distance1"), 50.0);
    near(value_of(&doc, "maximum_distance1"), 58.5);
    let between = measured(&doc);
    near(between["axis_distance"].as_f64().unwrap(), 50.0);
    near(between["max_distance"].as_f64().unwrap(), 58.5);

    // The Minimum distance's parameter is as before: the closest points.
    let minimum = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "minimum_distance1 = 1 mm",
               "value": "minimum_distance", "picks": [wall("F1")], "second": [wall("F2")]}),
    );
    ok(&doc, &minimum);
    near(
        value_of(&doc, "minimum_distance1"),
        measured(&doc)["distance"].as_f64().unwrap(),
    );
}

#[test]
fn picks_without_the_distance_fail_the_feature_and_say_why() {
    let mut doc = two_holes();
    let (axis, maximum) = both_parameters(&mut doc);
    // A wall only half round, the half facing the other hole: its
    // farthest point is not on it, so the pair has no Maximum distance
    // (nothing approximated); the Axis distance stays.
    // Moved to 36 so that both are measured again.
    doc.kernel()
        .half_cylinders
        .borrow_mut()
        .insert("F2:side0".to_owned(), [-1.0, 0.0, 0.0]);
    round_at(&doc, "F2:side0", 36.0);
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "pitch", "value": 36}),
    );
    ok(&doc, &axis);
    near(value_of(&doc, "axis_distance1"), 36.0);
    let failed = status(&doc, &maximum);
    assert_eq!(failed["status"], "error", "{failed}");
    assert!(
        failed
            .to_string()
            .contains("the picks have no maximum distance"),
        "{failed}"
    );
    // The parameter keeps its last value.
    near(value_of(&doc, "maximum_distance1"), 43.5);
    assert!(measured(&doc).get("max_distance").is_none());

    // A wall against the XY plane, square to its axis: no axis distance.
    let across = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "axis_distance2 = 1 mm",
               "value": "axis_distance", "picks": [wall("F1")], "second": [{"geometry": "xy"}]}),
    );
    let failed = status(&doc, &across);
    assert_eq!(failed["status"], "error", "{failed}");
    assert!(
        failed
            .to_string()
            .contains("the picks have no axis distance"),
        "{failed}"
    );
    // A wall against the XZ plane, along its axis: the axis 0 from it.
    let along = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "axis_distance3 = 1 mm",
               "value": "axis_distance", "picks": [wall("F2")], "second": [{"geometry": "xz"}]}),
    );
    ok(&doc, &along);
    near(value_of(&doc, "axis_distance3"), 0.0);
    // A plane has no Maximum distance with a wall.
    let plane = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "maximum_distance2 = 1 mm",
               "value": "maximum_distance", "picks": [wall("F1")], "second": [{"geometry": "xz"}]}),
    );
    assert_eq!(status(&doc, &plane)["status"], "error");
    // Both are measured between two picks.
    let error = doc
        .command(
            &json!({"cmd": "add_feature", "def": {"type": "measured_parameter",
                   "parameter": "axis_distance4 = 1 mm", "value": "axis_distance",
                   "picks": [wall("F1")]}})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("between one pick and one second pick"),
        "{error}"
    );
}
