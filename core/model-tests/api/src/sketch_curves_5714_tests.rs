// SPDX-License-Identifier: MIT
//! The `sketch_curves` query (mitcad#5714): a sketch's curves alone, as the
//! Browser lists them under the sketch's row, the same ids, types and line
//! kinds as the `sketch` query's entities that have geometry, without points;
//! none for a sketch that is not evaluated; refused for a feature that does
//! not exist.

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

/// A rectangle with a construction diagonal, a centre line and a circle.
fn sketch() -> Value {
    json!({"type": "sketch", "plane": "xy", "entities": [
        {"id": "p1", "type": "point", "at": [0, 0]},
        {"id": "p2", "type": "point", "at": [100, 0]},
        {"id": "p3", "type": "point", "at": [100, 60]},
        {"id": "p4", "type": "point", "at": [0, 60]},
        {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
        {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
        {"id": "c7", "type": "line", "start": "p3", "end": "p4"},
        {"id": "c8", "type": "line", "start": "p4", "end": "p1"},
        {"id": "c9", "type": "line", "start": "p1", "end": "p3", "construction": true},
        {"id": "p10", "type": "point", "at": [50, -20]},
        {"id": "p11", "type": "point", "at": [50, 80]},
        {"id": "c12", "type": "line", "start": "p10", "end": "p11", "centerline": true},
        {"id": "p13", "type": "point", "at": [200, 30]},
        {"id": "c14", "type": "circle", "center": "p13", "radius": 10}]})
}

/// The `sketch` query's curves with geometry, as `sketch_curves` lists them.
fn from_sketch_query(doc: &Document<MockKernel>) -> Vec<Value> {
    let answer = query(doc, json!({"query": "sketch", "uid": "F1"}));
    answer["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] != "point" && e.get("axis").is_none() && e.get("geometry").is_some())
        .map(|e| {
            let mut curve = json!({"id": e["id"], "type": e["type"]});
            for flag in ["construction", "centerline"] {
                if e[flag] == json!(true) {
                    curve[flag] = json!(true);
                }
            }
            curve
        })
        .collect()
}

#[test]
fn the_curves_alone_as_the_sketch_query_has_them() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_feature", "def": sketch()}));
    let answer = query(&doc, json!({"query": "sketch_curves", "uid": "F1"}));
    assert_eq!(answer["uid"], json!("F1"));
    let curves = answer["curves"].as_array().unwrap().clone();
    assert_eq!(
        curves,
        vec![
            json!({"id": "c5", "type": "line"}),
            json!({"id": "c6", "type": "line"}),
            json!({"id": "c7", "type": "line"}),
            json!({"id": "c8", "type": "line"}),
            json!({"id": "c9", "type": "line", "construction": true}),
            json!({"id": "c12", "type": "line", "centerline": true}),
            json!({"id": "c14", "type": "circle"}),
        ]
    );
    assert_eq!(curves, from_sketch_query(&doc));
}

#[test]
fn none_for_a_sketch_not_evaluated_and_refused_for_no_feature() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_feature", "def": sketch()}));
    // Rolled back before the sketch: not evaluated, no curves.
    command(&mut doc, json!({"cmd": "set_marker", "position": 0}));
    assert_eq!(
        query(&doc, json!({"query": "sketch_curves", "uid": "F1"}))["curves"],
        json!([])
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(
        query(&doc, json!({"query": "sketch_curves", "uid": "F1"}))["curves"]
            .as_array()
            .unwrap()
            .len(),
        7
    );
    // F9 does not exist.
    let refused = doc.query(&json!({"query": "sketch_curves", "uid": "F9"}).to_string());
    assert!(refused.is_err(), "{refused:?}");
}
