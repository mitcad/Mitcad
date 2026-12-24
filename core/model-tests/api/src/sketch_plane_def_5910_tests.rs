// SPDX-License-Identifier: MIT
//! The `sketch_plane_def` query (mitcad#5910): where a 2D sketch lies, as
//! the `feature` query's `def` has it (its plane, its own frame, its origin
//! and its placement, a value that follows a parameter by the parameter's
//! name), without its entities; refused for a 3D sketch, for a feature that
//! is not a sketch and for one that does not exist.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|error| panic!("{value}: {error}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

/// The fields of where a sketch lies.
const PLANE_FIELDS: [&str; 5] = ["plane", "plane_link", "frame", "origin", "placement"];

/// A rectangle on `plane`.
fn sketch(plane: Value) -> Value {
    json!({"type": "sketch", "plane": plane, "entities": [
        {"id": "p1", "type": "point", "at": [0, 0]},
        {"id": "p2", "type": "point", "at": [100, 0]},
        {"id": "p3", "type": "point", "at": [100, 60]},
        {"id": "p4", "type": "point", "at": [0, 60]},
        {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
        {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
        {"id": "c7", "type": "line", "start": "p3", "end": "p4"},
        {"id": "c8", "type": "line", "start": "p4", "end": "p1"}]})
}

/// `sketch_plane_def`'s answer has each field of where the sketch lies as
/// the `feature` query's `def` has it, and nothing of its geometry.
fn assert_as_the_feature_query(doc: &Document<MockKernel>, uid: &str) -> Value {
    let answer = query(doc, json!({"query": "sketch_plane_def", "uid": uid}));
    let def = query(doc, json!({"query": "feature", "uid": uid}))["def"].clone();
    assert_eq!(answer["uid"], json!(uid), "{answer}");
    assert_eq!(answer["type"], json!("sketch"), "{answer}");
    for field in PLANE_FIELDS {
        assert_eq!(
            answer.get(field),
            def.get(field),
            "{field}: {answer} against {def}"
        );
    }
    for geometry in ["entities", "constraints", "dimensions", "steps"] {
        assert!(answer.get(geometry).is_none(), "{geometry}: {answer}");
    }
    answer
}

#[test]
fn where_a_sketch_lies_as_the_feature_query_has_it_without_its_geometry() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": sketch(json!("xz"))}),
    );
    let plain = assert_as_the_feature_query(&doc, "F1");
    assert_eq!(plain["plane"], json!("xz"), "{plain}");
    assert!(plain.get("placement").is_none(), "{plain}");

    // Placed by Redefine Sketch Plane, a value following a parameter.
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "gap", "expression": "3 mm"}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.redefine_plane", "sketch": "F1", "offset": "5 mm", "x": 10,
               "y": "gap * 2", "angle": "30 deg", "flip": true}),
    );
    let placed = assert_as_the_feature_query(&doc, "F1");
    let placement = &placed["placement"];
    for slot in ["offset", "x", "y", "angle"] {
        assert!(placement.get(slot).is_some(), "{slot}: {placed}");
    }
    assert_eq!(placement["flip"], json!(true), "{placed}");
}

#[test]
fn on_a_construction_plane() {
    let mut doc = Document::new(MockKernel::default());
    let plane = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 10}}}),
    );
    let datum = plane["uid"].as_str().unwrap().to_owned();
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": sketch(json!(datum))}),
    );
    let uid = added["uid"].as_str().unwrap().to_owned();
    let answer = assert_as_the_feature_query(&doc, &uid);
    assert_eq!(answer["plane"], json!(datum), "{answer}");
}

#[test]
fn refused_for_a_3d_sketch_another_feature_and_no_feature() {
    let mut doc = Document::new(MockKernel::default());
    let spatial = command(&mut doc, json!({"cmd": "sketch3d.create"}));
    let plane = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 10}}}),
    );
    for uid in [&spatial["uid"], &plane["uid"], &json!("F9")] {
        let refused = doc.query(&json!({"query": "sketch_plane_def", "uid": uid}).to_string());
        assert!(refused.is_err(), "{uid}: {refused:?}");
    }
}
