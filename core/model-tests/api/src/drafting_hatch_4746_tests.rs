// SPDX-License-Identifier: MIT
//! Hatches of 2D drafting (mitcad#4746) through the JSON commands: Hatch
//! typed on `drafting_command_line` fills the area around a picked point
//! with its island as one undo step, and the associative hatch follows its
//! boundary when `drafting_modify` stretches it, in the same undo step.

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

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn typed(doc: &mut Document<MockKernel>, text: &str) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "text", "text": text}}),
    )
}

fn enter(doc: &mut Document<MockKernel>) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "enter"}}),
    )
}

/// The model space's hatches.
fn hatches(doc: &Document<MockKernel>) -> Vec<Value> {
    query(
        doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-1000, -1000], [1000, 1000]], "crossing": true}),
    )["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "HATCH")
        .cloned()
        .collect()
}

/// The entity at a point, within a hair.
fn picked(doc: &Document<MockKernel>, at: [f64; 2]) -> Value {
    query(
        doc,
        json!({"query": "drafting_pick", "drawing": "D1", "at": at, "tolerance": 0.01}),
    )["entity"]
        .clone()
}

/// A drawing with a rectangle of four lines (0..100 by 0..60) and a circle
/// in it; the lines' handles, bottom, right, top, left.
fn rectangle_with_a_hole() -> (Document<MockKernel>, Vec<Value>) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let added = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [100, 0]},
            {"type": "LINE", "start": [100, 0], "end": [100, 60]},
            {"type": "LINE", "start": [100, 60], "end": [0, 60]},
            {"type": "LINE", "start": [0, 60], "end": [0, 0]},
            {"type": "CIRCLE", "center": [50, 30], "radius": 10}
        ]}),
    );
    let handles = added["handles"].as_array().unwrap()[..4].to_vec();
    (doc, handles)
}

#[test]
fn hatch_fills_around_a_picked_point_as_one_undo_step() {
    let (mut doc, _) = rectangle_with_a_hole();
    let before = undo_label(&doc);
    let r = typed(&mut doc, "h");
    assert_eq!(r["command"], "hatch", "{r}");
    assert_eq!(r["prompt"]["prompt"], "Pick an internal point", "{r}");
    // Outside everything: refused in words, the request stays.
    let r = typed(&mut doc, "500,500");
    assert!(
        r["message"]
            .as_str()
            .is_some_and(|m| m.contains("not inside an area")),
        "{r}"
    );
    let r = typed(&mut doc, "10,10");
    assert!(r.get("message").is_none(), "{r}");
    let r = enter(&mut doc);
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(undo_label(&doc), "Hatch in the model space of Drawing1");
    let all = hatches(&doc);
    assert_eq!(all.len(), 1, "{all:?}");
    let h = &all[0];
    assert_eq!(h["pattern"], "ANSI31", "{h}");
    assert_eq!(h["associative"], true, "{h}");
    assert_eq!(h["loops"].as_array().unwrap().len(), 2, "{h}");
    // The area is filled, the circle's inside not.
    assert_eq!(picked(&doc, [10.0, 30.0])["type"], "HATCH");
    assert!(picked(&doc, [50.0, 30.0]).is_null());
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(hatches(&doc).is_empty(), "one undo takes the hatch back");
    assert_eq!(undo_label(&doc), before);
}

#[test]
fn an_associative_hatch_follows_a_stretch_of_its_boundary() {
    let (mut doc, lines) = rectangle_with_a_hole();
    typed(&mut doc, "hatch");
    typed(&mut doc, "10,10");
    enter(&mut doc);
    assert!(picked(&doc, [140.0, 30.0]).is_null());
    // The right side stretched to x = 150, the ends of the bottom and the
    // top with it.
    command(
        &mut doc,
        json!({"cmd": "drafting_modify", "drawing": "D1", "entities": [
            {"handle": lines[0], "type": "LINE", "start": [0, 0], "end": [150, 0]},
            {"handle": lines[1], "type": "LINE", "start": [150, 0], "end": [150, 60]},
            {"handle": lines[2], "type": "LINE", "start": [150, 60], "end": [0, 60]}
        ]}),
    );
    assert_eq!(picked(&doc, [140.0, 30.0])["type"], "HATCH");
    assert!(picked(&doc, [50.0, 30.0]).is_null(), "the island stays");
    let h = &hatches(&doc)[0];
    assert_eq!(h["associative"], true, "{h}");
    // The hatch followed in the stretch's own undo step.
    assert_eq!(
        undo_label(&doc),
        "Edit 3 entities of the model space of Drawing1"
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(picked(&doc, [140.0, 30.0]).is_null());
    assert_eq!(picked(&doc, [10.0, 30.0])["type"], "HATCH");
}
