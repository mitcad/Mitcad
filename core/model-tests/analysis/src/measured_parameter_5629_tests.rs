// SPDX-License-Identifier: MIT
//! Measured Parameter of several faces' boundary and of a sheet's Flat
//! Pattern (mitcad#5629, GitHub mitcad/Mitcad#1772), with the mock
//! kernel: the boundary of two faces of a box (`face_set_edges` of a box's
//! faces), its outer loop and its holes' loops, following the box's
//! length; faces that are gone fail the feature and keep the last value;
//! a sheet plate's Flat Pattern boundary length, outer and inner, following
//! the plate's width; a body that is no sheet fails the feature; picks
//! that do not give the value are refused. The real kernel's bracket with
//! two bends and a hole is `tools/cli/tests/measured_parameter_boundary.json`;
//! the rules the boundary is worked out by are
//! `core/model-leaves/src/features/measured_parameter/boundary_tests.rs`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap_or(Value::Null)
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
fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "{actual} instead of {expected}"
    );
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    let added = command(doc, json!({"cmd": "add_feature", "def": def}));
    added["uid"].as_str().unwrap().to_owned()
}

/// A 60 x 40 x 20 box (Box1, F1, its length `L`), with a kernel that
/// gives a box's edges on its bounds.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    doc.kernel().measures_selections.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": "L = 60", "width": 40, "height": 20, "operation": "new_body"}}),
    );
    doc
}

fn face(name: &str) -> Value {
    json!({"geometry": {"body": "F1.b0", "face": name}})
}

/// The box's top and its low y side, as Measure's Selection 1 holds them:
/// their boundary the top's other three edges (40 + 60 + 40), the side's
/// bottom edge (60) and its two upright ones (20 + 20), without the edge
/// they share: one loop of 240 mm.
fn top_and_side() -> Value {
    json!([face("F1:top"), face("F1:side0")])
}

#[test]
fn the_boundary_of_two_faces_follows_the_box() {
    let mut doc = block();
    let total = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "boundary_length1 = 240 mm",
               "value": "boundary_length", "picks": top_and_side()}),
    );
    let outer = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "outer_boundary1 = 240 mm",
               "value": "outer_boundary", "picks": top_and_side()}),
    );
    let inner = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "inner_boundary1 = 0 mm",
               "value": "inner_boundary", "picks": top_and_side()}),
    );
    for uid in [&total, &outer, &inner] {
        assert_eq!(status(&doc, uid)["status"], "ok", "{}", status(&doc, uid));
    }
    near(value_of(&doc, "boundary_length1"), 240.0);
    near(value_of(&doc, "outer_boundary1"), 240.0);
    near(value_of(&doc, "inner_boundary1"), 0.0);
    // The box 80 long: the top's and the side's edges along x with it.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "L", "value": 80}),
    );
    near(value_of(&doc, "boundary_length1"), 280.0);
    near(value_of(&doc, "outer_boundary1"), 280.0);
    near(value_of(&doc, "inner_boundary1"), 0.0);
}

#[test]
fn faces_that_are_gone_fail_the_feature_and_keep_the_last_value() {
    let mut doc = block();
    let measured = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "boundary_length1 = 240 mm",
               "value": "boundary_length", "picks": top_and_side()}),
    );
    near(value_of(&doc, "boundary_length1"), 240.0);
    command(&mut doc, json!({"cmd": "suppress_feature", "uid": "F1"}));
    let failed = status(&doc, &measured);
    assert_eq!(failed["status"], "error", "{failed}");
    let error = failed["error"].as_str().unwrap_or_default().to_owned();
    assert!(error.contains("to measure is gone"), "{error}");
    near(value_of(&doc, "boundary_length1"), 240.0);
}

/// Sheet rules F1, Sketch F2 with a `w` x 20 rectangle (`w` 40), the sheet
/// Face F3 (F3.b0) on it, and a 10 x 10 x 10 block F5 (F5.b0) beside it,
/// which is no sheet.
fn plate() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures_selections.set(true);
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "w", "value": 40},
            {"cmd": "add_feature", "def": {"type": "sheet_rules", "thickness": 1, "bend_radius": 2,
              "allowance": {"type": "k_factor", "k": 0.4}, "reference_side": "front",
              "bend_relief": {"type": "round", "width": 1, "depth": 3},
              "corner_relief": {"type": "rectangular", "width": 1, "depth": 3}}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": "w", "height": 20},
            {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1",
              "profiles": [{"sketch": "F2", "region": R}]}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [100, 0], "width": 10, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F4", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
        ]),
    );
    doc
}

fn body(uid: &str) -> Value {
    json!([{"geometry": {"body": uid}}])
}

#[test]
fn a_sheets_flat_pattern_boundary_follows_the_plate() {
    let mut doc = plate();
    // The Flat Pattern as the measure query gives it: a 40 x 20 blank.
    let measured = query(&doc, json!({"query": "measure", "a": {"body": "F3.b0"}}));
    near(
        measured["a"]["flat_pattern"]["outer_boundary_length"]
            .as_f64()
            .unwrap(),
        120.0,
    );
    let outer = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "flat_outer1 = 120 mm",
               "value": "flat_outer", "picks": body("F3.b0")}),
    );
    let total = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "flat_total1 = 120 mm",
               "value": "flat_total", "picks": body("F3.b0")}),
    );
    let inner = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "flat_inner1 = 0 mm",
               "value": "flat_inner", "picks": body("F3.b0")}),
    );
    for uid in [&outer, &total, &inner] {
        assert_eq!(status(&doc, uid)["status"], "ok", "{}", status(&doc, uid));
    }
    near(value_of(&doc, "flat_outer1"), 120.0);
    near(value_of(&doc, "flat_total1"), 120.0);
    near(value_of(&doc, "flat_inner1"), 0.0);
    // The plate 50 wide: the blank's outline with it.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "w", "value": 50}),
    );
    near(value_of(&doc, "flat_outer1"), 140.0);
    near(value_of(&doc, "flat_total1"), 140.0);
    near(value_of(&doc, "flat_inner1"), 0.0);
}

#[test]
fn a_body_that_is_no_sheet_fails_and_keeps_the_last_value() {
    let mut doc = plate();
    let measured = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "flat_outer1 = 5 mm",
               "value": "flat_outer", "picks": body("F5.b0")}),
    );
    let failed = status(&doc, &measured);
    assert_eq!(failed["status"], "error", "{failed}");
    let error = failed["error"].as_str().unwrap_or_default().to_owned();
    assert!(error.contains("not a sheet-metal body"), "{error}");
    near(value_of(&doc, "flat_outer1"), 5.0);
}

#[test]
fn picks_that_do_not_give_the_value_are_refused() {
    let mut doc = block();
    // A boundary of faces, not of a body.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "measured_parameter",
               "parameter": "boundary_length1 = 1 mm", "value": "boundary_length",
               "picks": [{"geometry": {"body": "F1.b0"}}]}}),
    );
    assert!(
        error.contains("has no boundary length: pick faces"),
        "{error}"
    );
    // A Flat Pattern of a body, not of a face, and of one body.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "measured_parameter",
               "parameter": "flat_outer1 = 1 mm", "value": "flat_outer",
               "picks": [face("F1:top")]}}),
    );
    assert!(
        error.contains("has no Flat Pattern outer boundary length: pick a sheet-metal body"),
        "{error}"
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "measured_parameter",
               "parameter": "flat_outer1 = 1 mm", "value": "flat_outer",
               "picks": [{"geometry": {"body": "F1.b0"}}, face("F1:top")]}}),
    );
    assert!(error.contains("is measured on one pick"), "{error}");
}
