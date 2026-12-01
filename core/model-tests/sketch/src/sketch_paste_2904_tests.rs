// SPDX-License-Identifier: MIT
//! Copy and paste of a planar sketch as a sketch of its own (mitcad#2904,
//! GitHub mitcad/Mitcad#798; `paste_sketch`): the copy has its own uid,
//! name and dimension parameters, the source's plane, placement, geometry,
//! constraints and dimensions; Redefine Sketch Plane moves it apart from
//! the source; editing or deleting it leaves the source and its extrude as
//! they are; the paste is one undo step; a reference that does not resolve
//! at the marker shows on the copy. With the mock kernel, whose
//! extrusions' bounds follow their sketches' frames.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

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

fn vector(value: &Value) -> [f64; 3] {
    std::array::from_fn(|i| {
        value[i]
            .as_f64()
            .unwrap_or_else(|| panic!("no vector: {value}"))
    })
}

/// A sketch's evaluated frame: origin, x and y axes.
fn frame(doc: &Document<MockKernel>, sketch: &str) -> [[f64; 3]; 3] {
    let frame = query(doc, json!({"query": "sketch", "uid": sketch}))["frame"].clone();
    [
        vector(&frame["origin"]),
        vector(&frame["x_axis"]),
        vector(&frame["y_axis"]),
    ]
}

/// A body's box: its lowest and highest corner.
fn bounds(doc: &Document<MockKernel>, feature: u64) -> [[f64; 3]; 2] {
    let shape = doc
        .body_shape(BodyUid::new(FeatureUid(feature), 0))
        .unwrap_or_else(|| panic!("no body of F{feature}"));
    let b = shape.bounds.expect("bounds");
    [b.min, b.max]
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() <= 1e-6)
}

#[track_caller]
fn assert_frame(got: [[f64; 3]; 3], origin: [f64; 3], x: [f64; 3], y: [f64; 3]) {
    assert!(
        near(got[0], origin) && near(got[1], x) && near(got[2], y),
        "frame {got:?}, expected origin {origin:?}, x {x:?}, y {y:?}"
    );
}

#[track_caller]
fn assert_same_frame(got: [[f64; 3]; 3], want: [[f64; 3]; 3]) {
    assert_frame(got, want[0], want[1], want[2]);
}

#[track_caller]
fn assert_bounds(got: [[f64; 3]; 2], min: [f64; 3], max: [f64; 3]) {
    assert!(
        near(got[0], min) && near(got[1], max),
        "bounds {got:?}, expected {min:?} to {max:?}"
    );
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// The feature query's answer.
fn feature(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))
}

/// The sketch's definition as the `feature` query gives it.
fn sketch_def(doc: &Document<MockKernel>, sketch: &str) -> Value {
    feature(doc, sketch)["def"].clone()
}

/// The design's parameters by name.
fn parameter_names(doc: &Document<MockKernel>) -> Vec<String> {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["name"].as_str().map(str::to_owned))
        .collect()
}

/// A parameter's expression by name.
fn expression(doc: &Document<MockKernel>, name: &Value) -> String {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == *name)
        .unwrap_or_else(|| panic!("no parameter {name}"))["expression"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The parameters of a sketch's dimensions, in their order.
fn dimension_parameters(doc: &Document<MockKernel>, sketch: &str) -> Vec<Value> {
    sketch_def(doc, sketch)["dimensions"]
        .as_array()
        .unwrap_or_else(|| panic!("{sketch} has no dimensions"))
        .iter()
        .map(|d| d["value"].clone())
        .collect()
}

/// A definition's dimensions without their parameters.
fn dimensions_without_parameters(def: &Value) -> Vec<Value> {
    def["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            let mut d = d.clone();
            d.as_object_mut().unwrap().remove("value");
            d
        })
        .collect()
}

/// Sketch1 (F1) on XY with a 30 x 20 rectangle at the origin (two driving
/// dimensions, horizontal and vertical constraints) and Extrude1 (F2) 10
/// up: Body1 (F2.b0) from (0, 0, 0) to (30, 20, 10).
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": R}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}),
    );
    assert_bounds(bounds(&doc, 2), [0.0, 0.0, 0.0], [30.0, 20.0, 10.0]);
    doc
}

#[test]
fn a_pasted_sketch_is_a_sketch_of_its_own_with_the_source_s_definition() {
    let mut doc = block();
    let source = sketch_def(&doc, "F1");
    let source_dimensions = dimension_parameters(&doc, "F1");
    assert_eq!(source_dimensions.len(), 2, "{source}");
    let result = command(&mut doc, json!({"cmd": "paste_sketch", "sketch": "F1"}));
    // Its own identity, at the marker after Extrude1.
    assert_eq!(result["uid"], "F3", "{result}");
    assert_eq!(result["name"], "Sketch2", "{result}");
    assert_eq!(result["status"], "ok", "{result}");
    // Every command's answer has `error`: null when nothing failed.
    assert!(result["error"].is_null(), "{result}");
    assert_eq!(undo_label(&doc), "Paste Sketch2");
    assert_eq!(feature(&doc, "F3")["type"], "sketch");
    // The same plane, geometry and constraints; the dimensions the same
    // but for their parameters, which are the copy's own with the same
    // expressions.
    let copy = sketch_def(&doc, "F3");
    assert_eq!(copy["plane"], source["plane"]);
    assert_eq!(copy["entities"], source["entities"]);
    assert_eq!(copy["constraints"], source["constraints"]);
    assert_eq!(
        dimensions_without_parameters(&copy),
        dimensions_without_parameters(&source)
    );
    let copied = dimension_parameters(&doc, "F3");
    assert_eq!(copied.len(), 2, "{copy}");
    for (made, original) in copied.iter().zip(&source_dimensions) {
        assert_ne!(made, original, "the copy shares {original}");
        assert_eq!(expression(&doc, made), expression(&doc, original));
    }
    let sorted = |values: &[Value]| {
        let mut names: Vec<String> = values
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        names.sort();
        names
    };
    assert_eq!(
        sorted(result["parameters"].as_array().unwrap()),
        sorted(&copied),
        "{result}"
    );
    // Where the source is.
    assert_frame(
        frame(&doc, "F3"),
        [0.0; 3],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
    );
    // The source is unchanged.
    assert_eq!(sketch_def(&doc, "F1"), source);
    assert_bounds(bounds(&doc, 2), [0.0, 0.0, 0.0], [30.0, 20.0, 10.0]);
}

#[test]
fn a_placed_source_gives_its_placement_with_parameters_of_the_copy() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "sketch.redefine_plane", "sketch": "F1",
               "offset": 5, "x": 10, "angle": "90 deg"}),
    );
    let placement = sketch_def(&doc, "F1")["placement"].clone();
    command(&mut doc, json!({"cmd": "paste_sketch", "sketch": "F1"}));
    let copied = sketch_def(&doc, "F3")["placement"].clone();
    for key in ["offset", "x", "angle"] {
        assert_ne!(copied[key], placement[key], "{key} is shared: {copied}");
        assert_eq!(
            expression(&doc, &copied[key]),
            expression(&doc, &placement[key])
        );
    }
    assert_same_frame(frame(&doc, "F3"), frame(&doc, "F1"));
    // Moved apart: the source stays.
    command(
        &mut doc,
        json!({"cmd": "sketch.redefine_plane", "sketch": "F3", "x": 0}),
    );
    assert_frame(
        frame(&doc, "F1"),
        [10.0, 0.0, 5.0],
        [0.0, 1.0, 0.0],
        [-1.0, 0.0, 0.0],
    );
    assert_frame(
        frame(&doc, "F3"),
        [0.0, 0.0, 5.0],
        [0.0, 1.0, 0.0],
        [-1.0, 0.0, 0.0],
    );
}

#[test]
fn the_copy_is_moved_edited_and_deleted_apart_from_the_source() {
    let mut doc = block();
    command(&mut doc, json!({"cmd": "paste_sketch", "sketch": "F1"}));
    let source = sketch_def(&doc, "F1");
    let source_dimensions = dimension_parameters(&doc, "F1");
    let source_expressions: Vec<String> = source_dimensions
        .iter()
        .map(|p| expression(&doc, p))
        .collect();
    let copied = dimension_parameters(&doc, "F3");

    // A dimension of the copy changed: the source and Body1 stay.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": copied[0], "expression": "50 mm"}),
    );
    assert_eq!(expression(&doc, &copied[0]), "50 mm");
    for (p, e) in source_dimensions.iter().zip(&source_expressions) {
        assert_eq!(&expression(&doc, p), e);
    }
    assert_bounds(bounds(&doc, 2), [0.0, 0.0, 0.0], [30.0, 20.0, 10.0]);

    // Redefine Sketch Plane: the copy onto XZ, the source stays on XY.
    command(
        &mut doc,
        json!({"cmd": "sketch.redefine_plane", "sketch": "F3", "plane": "xz"}),
    );
    assert_eq!(undo_label(&doc), "Redefine Plane of Sketch2");
    assert_frame(
        frame(&doc, "F3"),
        [0.0; 3],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, -1.0],
    );
    assert_frame(
        frame(&doc, "F1"),
        [0.0; 3],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
    );
    assert_bounds(bounds(&doc, 2), [0.0, 0.0, 0.0], [30.0, 20.0, 10.0]);

    // The copy comes after Extrude1: Body1's top face is a plane it can
    // lie on, which the source cannot.
    let top = format!("F2:end({R})");
    command(
        &mut doc,
        json!({"cmd": "sketch.redefine_plane", "sketch": "F3",
               "plane": {"face": top, "body": "F2.b0"}}),
    );
    assert_eq!(sketch_def(&doc, "F3")["plane"]["face"], top.as_str());
    assert!(near(frame(&doc, "F3")[0], [0.0, 0.0, 10.0]));
    assert_eq!(sketch_def(&doc, "F1")["plane"], "xy");
    assert_eq!(feature(&doc, "F2")["status"], "ok");

    // Deleted: its parameters go, the source and Body1 stay.
    command(&mut doc, json!({"cmd": "delete_feature", "uid": "F3"}));
    let names = parameter_names(&doc);
    for p in &copied {
        assert!(!names.contains(&p.as_str().unwrap().to_owned()), "{p}");
    }
    for p in &source_dimensions {
        assert!(names.contains(&p.as_str().unwrap().to_owned()), "{p}");
    }
    assert_eq!(sketch_def(&doc, "F1"), source);
    assert_eq!(feature(&doc, "F2")["status"], "ok");
    assert_bounds(bounds(&doc, 2), [0.0, 0.0, 0.0], [30.0, 20.0, 10.0]);
}

#[test]
fn undo_and_redo_take_the_paste_as_one_step() {
    let mut doc = block();
    let before = undo_label(&doc);
    let parameters = parameter_names(&doc);
    let result = command(&mut doc, json!({"cmd": "paste_sketch", "sketch": "F1"}));
    let copy = sketch_def(&doc, "F3");
    let undone = command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(undone["label"], "Paste Sketch2", "{undone}");
    assert_eq!(undo_label(&doc), before);
    assert!(
        doc.query(&json!({"query": "feature", "uid": "F3"}).to_string())
            .is_err(),
        "the copy stays after the undo"
    );
    assert_eq!(parameter_names(&doc), parameters);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(undo_label(&doc), "Paste Sketch2");
    assert_eq!(feature(&doc, "F3")["name"], result["name"]);
    assert_eq!(sketch_def(&doc, "F3"), copy);
}

#[test]
fn the_copy_s_expressions_use_its_own_dimensions_and_the_design_s_parameters() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Width", "expression": "40 mm", "unit": "mm"}),
    );
    let source = dimension_parameters(&doc, "F1");
    let (first, second) = (source[0].as_str().unwrap(), source[1].as_str().unwrap());
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": first, "expression": "Width"}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": second, "expression": format!("{first} / 2")}),
    );
    command(&mut doc, json!({"cmd": "paste_sketch", "sketch": "F1"}));
    let copied = dimension_parameters(&doc, "F3");
    let own_first = copied[0].as_str().unwrap();
    // The design's parameter is shared, the source's own one is the
    // copy's.
    assert_eq!(expression(&doc, &copied[0]), "Width");
    assert_eq!(expression(&doc, &copied[1]), format!("{own_first} / 2"));
    // The copy's first dimension changed: the source's second follows its
    // own first only.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": own_first, "expression": "10 mm"}),
    );
    assert_eq!(expression(&doc, &source[0]), "Width");
    assert_eq!(expression(&doc, &source[1]), format!("{first} / 2"));
}

#[test]
fn a_face_sketch_copy_keeps_its_face_and_frame() {
    let mut doc = block();
    let top = format!("F2:end({R})");
    command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": {"face": top, "body": "F2.b0"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [5, 5], "width": 10, "height": 6}),
    );
    let result = command(&mut doc, json!({"cmd": "paste_sketch", "sketch": "F3"}));
    assert_eq!(result["uid"], "F4", "{result}");
    assert_eq!(result["status"], "ok", "{result}");
    assert_eq!(
        sketch_def(&doc, "F4")["plane"],
        sketch_def(&doc, "F3")["plane"]
    );
    assert_same_frame(frame(&doc, "F4"), frame(&doc, "F3"));
    // On the face, 10 up.
    assert!((frame(&doc, "F4")[0][2] - 10.0).abs() <= 1e-6);
}

#[test]
fn a_face_gone_at_the_marker_shows_on_the_copy() {
    let mut doc = block();
    let top = format!("F2:end({R})");
    command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": {"face": top, "body": "F2.b0"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [5, 5], "width": 10, "height": 6}),
    );
    // Body1 taken away after the sketch: at the marker its face is gone.
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "remove_body", "bodies": ["F2.b0"]}}),
    );
    let result = command(&mut doc, json!({"cmd": "paste_sketch", "sketch": "F3"}));
    assert_eq!(result["uid"], "F5", "{result}");
    assert_ne!(result["status"], "ok", "{result}");
    assert!(
        !result["error"].is_null() || result.get("warnings").is_some(),
        "{result}"
    );
    assert_eq!(feature(&doc, "F5")["status"], result["status"]);
    // The source is as it was.
    assert_eq!(feature(&doc, "F3")["status"], "ok");
}

#[test]
fn what_is_no_planar_sketch_before_the_marker_is_refused_in_words() {
    let mut doc = block();
    let error = rejected(&mut doc, json!({"cmd": "paste_sketch", "sketch": "F2"}));
    assert!(
        error.contains("only a sketch can be pasted as a new sketch"),
        "{error}"
    );
    assert!(
        doc.command(&json!({"cmd": "paste_sketch", "sketch": "F9"}).to_string())
            .is_err()
    );
    command(&mut doc, json!({"cmd": "sketch3d.create"}));
    let error = rejected(&mut doc, json!({"cmd": "paste_sketch", "sketch": "F3"}));
    assert!(error.contains("only a planar sketch can"), "{error}");
    command(&mut doc, json!({"cmd": "set_marker", "position": 0}));
    let error = rejected(&mut doc, json!({"cmd": "paste_sketch", "sketch": "F1"}));
    assert!(
        error.contains("the copied sketch is after the timeline marker"),
        "{error}"
    );
    // Nothing was pasted.
    command(&mut doc, json!({"cmd": "set_marker", "position": 3}));
    assert!(
        doc.query(&json!({"query": "feature", "uid": "F4"}).to_string())
            .is_err()
    );
}
