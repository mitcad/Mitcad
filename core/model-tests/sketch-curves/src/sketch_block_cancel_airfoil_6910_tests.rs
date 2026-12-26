// SPDX-License-Identifier: MIT
//! Cancel Block and airfoils (mitcad#6910), through the JSON api: an airfoil
//! that the sketch had before the block was opened stays whole with the
//! values it has now, also when a change of them drew more of it meanwhile
//! (a trailing edge, control points); one drawn while the block was open
//! goes, whatever was deleted before it.

use serde_json::{Value, json};

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

/// The sketch F1, which must solve without a warning.
#[track_caller]
fn sketch(doc: &Document<MockKernel>) -> Value {
    let uid = "F1".parse().unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
    query(doc, json!({"query": "sketch", "uid": "F1"}))
}

/// The ids of the points and curves of `s`, in order.
fn ids(s: &Value) -> Vec<String> {
    let mut ids: Vec<String> = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect();
    ids.sort();
    ids
}

/// Sketch F1 with a line made block Rib, and the instance.
fn rib() -> (Document<MockKernel>, Value) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let line = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [2, -25], "end": [12, -25]}),
    )["made"][0]
        .clone();
    let instance = command(
        &mut doc,
        json!({"cmd": "add_sketch_block", "sketch": "F1", "items": [line], "name": "Rib"}),
    )["instance"]
        .clone();
    (doc, instance)
}

/// An airfoil in F1 with its pivot at `y`, as the command answers it.
fn airfoil(doc: &mut Document<MockKernel>, designation: &str, edge: &str, y: f64) -> Value {
    command(
        doc,
        json!({"cmd": "sketch.airfoil", "sketch": "F1", "designation": designation,
               "trailing_edge": {"type": edge}, "y": y}),
    )["airfoil"]
        .clone()
}

fn open(doc: &mut Document<MockKernel>, instance: &Value) {
    command(
        doc,
        json!({"cmd": "edit_sketch_block", "block": "Rib", "sketch": "F1", "instance": instance}),
    );
}

fn cancel(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "finish_sketch_block", "cancel": true}));
    assert_eq!(
        query(doc, json!({"query": "sketch_blocks"}))["open"],
        Value::Null
    );
}

#[test]
fn an_airfoil_beside_the_block_keeps_a_trailing_edge_made_while_it_was_open() {
    let (mut doc, instance) = rib();
    let id = airfoil(&mut doc, "2412", "sharp", 0.0)["id"].clone();
    open(&mut doc, &instance);
    let edited = command(
        &mut doc,
        json!({"cmd": "sketch.edit_airfoil", "sketch": "F1", "airfoil": id,
               "trailing_edge": {"type": "custom", "thickness": 1}}),
    );
    let edge = edited["airfoil"]["trailing_edge"].clone();
    assert!(edge.is_string(), "{edited}");
    let before = sketch(&doc);
    airfoil(&mut doc, "0012", "standard", 80.0);
    assert_eq!(sketch(&doc)["airfoils"].as_array().unwrap().len(), 2);

    cancel(&mut doc);
    let after = sketch(&doc);
    assert_eq!(after["airfoils"], before["airfoils"], "the older one alone");
    assert_eq!(after["airfoils"][0]["trailing_edge"], edge);
    assert_eq!(ids(&after), ids(&before), "nothing of the other is left");
    assert_eq!(after["regions"].as_array().unwrap().len(), 1);

    // Still one object that follows its values.
    command(
        &mut doc,
        json!({"cmd": "sketch.edit_airfoil", "sketch": "F1", "airfoil": id, "chord": 60}),
    );
    assert_eq!(
        sketch(&doc)["airfoils"][0]["values"]["placement"]["chord"],
        60.0
    );
}

/// Of two shapes that need different numbers of control points, one change
/// adds some and the other takes some away.
#[test]
fn an_airfoil_beside_the_block_keeps_control_points_made_while_it_was_open() {
    let mut grown = 0;
    for (from, to) in [("2412", "9221"), ("9221", "2412")] {
        let (mut doc, instance) = rib();
        let id = airfoil(&mut doc, from, "standard", 0.0)["id"].clone();
        let was = ids(&sketch(&doc)).len();
        open(&mut doc, &instance);
        command(
            &mut doc,
            json!({"cmd": "sketch.edit_airfoil", "sketch": "F1", "airfoil": id,
                   "designation": to}),
        );
        let before = sketch(&doc);
        if ids(&before).len() > was {
            grown += 1;
        }
        cancel(&mut doc);
        let after = sketch(&doc);
        assert_eq!(after["airfoils"], before["airfoils"], "{from} to {to}");
        assert_eq!(ids(&after), ids(&before), "{from} to {to}");
    }
    assert_eq!(grown, 1, "the case needs a change that adds control points");
}

/// The newest geometry deleted while the block is open: what is drawn next
/// is still told from what the sketch had.
#[test]
fn an_airfoil_drawn_after_a_deletion_in_the_open_block_goes() {
    let (mut doc, instance) = rib();
    let bare = ids(&sketch(&doc));
    let old = airfoil(&mut doc, "2412", "standard", 0.0);
    open(&mut doc, &instance);
    command(
        &mut doc,
        json!({"cmd": "sketch.remove", "sketch": "F1", "items": [old["upper"]]}),
    );
    airfoil(&mut doc, "2412", "sharp", 80.0);
    cancel(&mut doc);
    let after = sketch(&doc);
    assert_eq!(after.get("airfoils"), None);
    assert_eq!(ids(&after), bare);
}
