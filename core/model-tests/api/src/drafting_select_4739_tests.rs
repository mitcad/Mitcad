// SPDX-License-Identifier: MIT
//! Selection and grips in a drawing's spaces (mitcad#4739):
//! `drafting_select` by window, crossing, click (cycling through
//! overlapping lines) and all, by MitCad's and the classic click rule,
//! never an entity on a locked layer, and no undo step; the selection
//! taken by a command started (noun-verb) and gathered at its selection
//! prompt (verb-noun); a grip stretched by a typed distance as one undo
//! step; `drafting_selection` with grips and a highlight.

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

/// D1 with the lines a (0,0)-(100,0) and b (0,50)-(100,50), c
/// (0,10)-(100,10) on the locked layer Locked, and d over a's first half;
/// their handles in that order.
fn drawing() -> (Document<MockKernel>, Vec<Value>) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Locked"}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [100, 0]},
            {"type": "LINE", "start": [0, 50], "end": [100, 50]},
            {"type": "LINE", "start": [0, 10], "end": [100, 10], "layer": "Locked"},
            {"type": "LINE", "start": [0, 0.2], "end": [50, 0.2]}
        ]}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "Locked", "locked": true}),
    );
    let handles = added["handles"].as_array().unwrap().clone();
    (doc, handles)
}

fn select(doc: &mut Document<MockKernel>, mut fields: Value) -> Value {
    fields["cmd"] = json!("drafting_select");
    fields["drawing"] = json!("D1");
    command(doc, fields)
}

fn selected(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "drafting_selection", "drawing": "D1"}))["handles"]
        .as_array()
        .unwrap()
        .clone()
}

#[test]
fn windows_crossings_and_clicks_select_by_the_rule_never_a_locked_layer() {
    let (mut doc, h) = drawing();
    let before = undo_label(&doc);
    // A window around a (and d): from left to right, wholly inside.
    let r = select(
        &mut doc,
        json!({"how": "window", "corners": [[-1, -1], [101, 1]]}),
    );
    assert_eq!(r["kind"], "window", "{r}");
    assert_eq!(r["count"], 2, "{r}");
    // A crossing from right to left over the locked line and b: b only.
    let r = select(
        &mut doc,
        json!({"how": "window", "corners": [[60, 60], [40, 5]]}),
    );
    assert_eq!(r["kind"], "crossing", "{r}");
    assert_eq!(selected(&doc), vec![h[1].clone()]);
    // Shift with a window adds (MitCad's rule).
    select(
        &mut doc,
        json!({"how": "window", "corners": [[-1, -1], [101, 1]], "shift": true}),
    );
    assert_eq!(selected(&doc).len(), 3);
    // A click replaces; the next of the overlapping lines by cycle.
    let r = select(
        &mut doc,
        json!({"how": "click", "at": [20, 0.05], "tolerance": 0.5}),
    );
    assert_eq!(r["under"], 2, "{r}");
    assert_eq!(r["picked"], h[0], "{r}");
    let r = select(
        &mut doc,
        json!({"how": "click", "at": [20, 0.05], "tolerance": 0.5, "cycle": 1,
               "replacing": h[0]}),
    );
    assert_eq!(r["picked"], h[3], "{r}");
    assert_eq!(selected(&doc), vec![h[3].clone()]);
    // The locked line is not taken by a click, nor by all.
    let r = select(
        &mut doc,
        json!({"how": "click", "at": [20, 10], "tolerance": 0.5}),
    );
    assert!(r["picked"].is_null(), "{r}");
    assert_eq!(r["count"], 0, "{r}");
    let r = select(&mut doc, json!({"how": "all"}));
    assert_eq!(r["count"], 3, "{r}");
    // The classic rule: a click adds, Shift + click takes out.
    select(&mut doc, json!({"how": "clear"}));
    for at in [[20.0, 0.05], [20.0, 50.0]] {
        select(
            &mut doc,
            json!({"how": "click", "at": at, "tolerance": 0.5, "rule": "classic"}),
        );
    }
    assert_eq!(selected(&doc).len(), 2);
    select(
        &mut doc,
        json!({"how": "click", "at": [20, 50], "tolerance": 0.5, "rule": "classic",
               "shift": true}),
    );
    assert_eq!(selected(&doc), vec![h[0].clone()]);
    // A window adds too; with Shift it takes out.
    select(
        &mut doc,
        json!({"how": "click", "at": [20, 50], "tolerance": 0.5, "rule": "classic"}),
    );
    let mut window = json!({"how": "window", "corners": [[-1, -1], [101, 1]], "rule": "classic"});
    select(&mut doc, window.clone());
    assert_eq!(selected(&doc).len(), 3);
    window["shift"] = json!(true);
    select(&mut doc, window);
    assert_eq!(selected(&doc), vec![h[1].clone()]);
    // Selecting makes no undo step.
    assert_eq!(undo_label(&doc), before);
}

#[test]
fn a_grip_stretched_by_a_typed_distance_is_one_undo_step() {
    let (mut doc, h) = drawing();
    select(
        &mut doc,
        json!({"how": "click", "at": [80, 0], "tolerance": 0.5}),
    );
    let s = query(
        &doc,
        json!({"query": "drafting_selection", "drawing": "D1",
               "window": [[-10, -10], [200, 100]], "pixel": 0.5}),
    );
    assert_eq!(s["count"], 1, "{s}");
    assert_eq!(s["grips"].as_array().unwrap().len(), 3, "{s}");
    assert_eq!(s["grips"][2]["at"], json!([100.0, 0.0]), "{s}");
    assert_eq!(s["drawn"], 1, "{s}");
    assert!(
        !s["highlight"]["lines"].as_array().unwrap().is_empty(),
        "{s}"
    );

    // Noun-verb: Grip Edit takes the selection; the end grip, then 10
    // towards the pointer.
    let line = |doc: &mut Document<MockKernel>, input: Value| {
        command(
            doc,
            json!({"cmd": "drafting_command_line", "drawing": "D1", "input": input}),
        )
    };
    let r = line(&mut doc, json!({"input": "text", "text": "grip_edit"}));
    assert_eq!(r["prompt"]["prompt"], "Hot grip", "{r}");
    let r = line(&mut doc, json!({"input": "point", "at": [100.0, 0.0]}));
    assert_eq!(r["prompt"]["prompt"], "Stretch to point", "{r}");
    let r = line(
        &mut doc,
        json!({"input": "text", "text": "10", "cursor": [150.0, 0.0]}),
    );
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(r["undo"], "Grip Edit in the model space of Drawing1", "{r}");
    let picked = query(
        &doc,
        json!({"query": "drafting_pick", "drawing": "D1", "at": [109, 0], "tolerance": 0.5}),
    );
    assert_eq!(picked["entity"]["handle"], h[0], "{picked}");
    assert_eq!(picked["entity"]["end"], json!([110.0, 0.0]), "{picked}");
    // The selection stays after a grip edit.
    assert_eq!(selected(&doc), vec![h[0].clone()]);
}

#[test]
fn a_selection_prompt_gathers_clicks_and_enter_gives_them() {
    let (mut doc, h) = drawing();
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "text", "text": "grip_edit"}}),
    );
    assert_eq!(r["prompt"]["ask"], "selection", "{r}");
    // MitCad's rule would replace; at a selection prompt clicks add.
    for at in [[80.0, 0.0], [80.0, 50.0]] {
        let r = select(
            &mut doc,
            json!({"how": "click", "at": at, "tolerance": 0.5}),
        );
        assert_eq!(r["selecting"], true, "{r}");
    }
    assert_eq!(selected(&doc), vec![h[0].clone(), h[1].clone()]);
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "enter"}}),
    );
    assert_eq!(r["prompt"]["prompt"], "Hot grip", "{r}");
    // Esc ends the command, a second clears the selection.
    for _ in 0..2 {
        command(
            &mut doc,
            json!({"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "cancel"}}),
        );
    }
    assert!(selected(&doc).is_empty());
}
