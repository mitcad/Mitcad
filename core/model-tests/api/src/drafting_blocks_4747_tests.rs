// SPDX-License-Identifier: MIT
//! Blocks of 2D drafting (mitcad#4747): a block defined of a line and an
//! attribute definition made at the command line, a hundred references
//! keeping one definition, their values set, the block edited in place
//! through a reference and every reference following, undone, a reference
//! exploded, and the refusals; each command one undo step.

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

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} ran: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn typed(doc: &mut Document<MockKernel>, text: &str) -> Value {
    let r = command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "text", "text": text}}),
    );
    assert!(r.get("message").is_none(), "{text}: {r}");
    r
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// The entities of D1's model space in a window.
fn inside(doc: &Document<MockKernel>, min: [f64; 2], max: [f64; 2]) -> Vec<Value> {
    query(
        doc,
        json!({"query": "drafting_query", "drawing": "D1", "window": [min, max]}),
    )["entities"]
        .as_array()
        .unwrap()
        .clone()
}

/// The topmost entity of D1's model space at a point.
fn picked(doc: &Document<MockKernel>, at: [f64; 2]) -> Value {
    query(
        doc,
        json!({"query": "drafting_pick", "drawing": "D1", "at": at, "tolerance": 0.01}),
    )["entity"]
        .clone()
}

/// A design with D1 holding the block "Door": a line (0,0)-(10,0) and
/// the attribute NUMBER (default D1), its originals removed.
fn door() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [10, 0]}
        ]}),
    );
    for text in ["ATT", "NUMBER", "Door number", "D1", "1,1", "2"] {
        typed(&mut doc, text);
    }
    let handles: Vec<Value> = inside(&doc, [-1.0, -1.0], [20.0, 5.0])
        .iter()
        .map(|e| e["handle"].clone())
        .collect();
    assert_eq!(handles.len(), 2);
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_define_block", "drawing": "D1", "name": "Door",
               "base": [0, 0], "handles": handles, "originals": "delete"}),
    );
    assert!(r["reference"].is_null(), "{r}");
    assert_eq!(undo_label(&doc), "Define the block Door in Drawing1");
    assert!(inside(&doc, [-1.0, -1.0], [20.0, 5.0]).is_empty());
    doc
}

#[test]
fn a_hundred_references_keep_one_definition_with_their_values() {
    let mut doc = door();
    let mut references = Vec::new();
    for i in 0..100 {
        let at = [f64::from(i % 10) * 50.0, f64::from(i / 10) * 50.0];
        let r = command(
            &mut doc,
            json!({"cmd": "drafting_insert_block", "drawing": "D1", "block": "door",
                   "at": at, "values": {"number": format!("D{i}")}}),
        );
        references.push(r["handle"].clone());
    }
    let blocks = query(&doc, json!({"query": "drafting_blocks", "drawing": "D1"}));
    let list = blocks["blocks"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{blocks}");
    assert_eq!(list[0]["name"], "Door");
    assert_eq!(list[0]["entities"], 2);
    assert_eq!(list[0]["attributes"][0]["tag"], "NUMBER");
    assert_eq!(list[0]["attributes"][0]["prompt"], "Door number");
    assert_eq!(list[0]["attributes"][0]["default"], "D1");
    assert!(blocks["editing"].is_null());

    // Each reference keeps its value, placed with it.
    let e = picked(&doc, [55.0, 0.0]);
    assert_eq!(e["type"], "INSERT", "{e}");
    assert_eq!(e["handle"], references[1]);
    assert_eq!(e["attributes"][0]["text"], "D1");
    assert_eq!(e["attributes"][0]["at"], json!([51.0, 1.0]));

    command(
        &mut doc,
        json!({"cmd": "drafting_set_attributes", "drawing": "D1",
               "handle": references[1], "values": {"NUMBER": "D101"}}),
    );
    assert_eq!(picked(&doc, [55.0, 0.0])["attributes"][0]["text"], "D101");
    assert!(
        refused(
            &mut doc,
            json!({"cmd": "drafting_set_attributes", "drawing": "D1",
                   "handle": references[1], "values": {"WIDTH": "9"}}),
        )
        .contains("no attribute")
    );
    // A taken name, an unknown block.
    let line = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 900], "end": [10, 900]}
        ]}),
    )["handles"][0]
        .clone();
    refused(
        &mut doc,
        json!({"cmd": "drafting_define_block", "drawing": "D1", "name": "DOOR",
               "base": [0, 0], "handles": [line]}),
    );
    refused(
        &mut doc,
        json!({"cmd": "drafting_insert_block", "drawing": "D1", "block": "Window",
               "at": [0, 0]}),
    );
}

#[test]
fn a_block_edited_in_place_changes_every_reference() {
    let mut doc = door();
    let mut references = Vec::new();
    for at in [[0.0, 0.0], [100.0, 0.0]] {
        let r = command(
            &mut doc,
            json!({"cmd": "drafting_insert_block", "drawing": "D1", "block": "Door",
                   "at": at, "scale": 2, "values": {"NUMBER": "D7"}}),
        );
        references.push(r["handle"].clone());
    }
    // Where the block will reach: nothing yet.
    assert!(picked(&doc, [101.0, 15.0]).is_null());

    let r = command(
        &mut doc,
        json!({"cmd": "drafting_edit_block", "drawing": "D1", "reference": references[1]}),
    );
    assert_eq!(undo_label(&doc), "Edit the block Door in place");
    assert_eq!(r["editing"]["reference"], references[1]);
    refused(
        &mut doc,
        json!({"cmd": "drafting_edit_block", "drawing": "D1", "block": "Door"}),
    );
    // The copy shows where the reference shows the block, scaled.
    let copy = picked(&doc, [115.0, 0.0]);
    assert_eq!(copy["type"], "LINE", "{copy}");
    assert_eq!(copy["end"], json!([120.0, 0.0]));
    // A line drawn there belongs to the block.
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [100, 0], "end": [100, 20]}
        ]}),
    );
    let blocks = query(&doc, json!({"query": "drafting_blocks", "drawing": "D1"}));
    assert_eq!(blocks["editing"]["name"], "Door", "{blocks}");

    command(
        &mut doc,
        json!({"cmd": "drafting_close_block", "drawing": "D1"}),
    );
    assert_eq!(undo_label(&doc), "Save the block Door");
    let blocks = query(&doc, json!({"query": "drafting_blocks", "drawing": "D1"}));
    assert_eq!(blocks["blocks"][0]["entities"], 3, "{blocks}");
    assert!(blocks["editing"].is_null());
    // Both references reach up 20 now, the values kept.
    for (h, x) in references.iter().zip([1.0, 101.0]) {
        let e = picked(&doc, [x, 15.0]);
        assert_eq!(e["handle"], *h, "{e}");
        assert_eq!(e["attributes"][0]["text"], "D7");
    }

    // Undone: the edit open again; discarded: the block as it was.
    command(&mut doc, json!({"cmd": "undo"}));
    let blocks = query(&doc, json!({"query": "drafting_blocks", "drawing": "D1"}));
    assert_eq!(blocks["editing"]["name"], "Door", "{blocks}");
    command(
        &mut doc,
        json!({"cmd": "drafting_close_block", "drawing": "D1", "save": false}),
    );
    assert_eq!(undo_label(&doc), "Discard the changes of the block Door");
    assert!(picked(&doc, [101.0, 15.0]).is_null());
    assert_eq!(picked(&doc, [115.0, 0.0])["type"], "INSERT");
}

#[test]
fn an_exploded_reference_leaves_its_blocks_entities_and_values() {
    let mut doc = door();
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_insert_block", "drawing": "D1", "block": "Door",
               "at": [100, 100], "rotation": std::f64::consts::FRAC_PI_2,
               "values": {"NUMBER": "D3"}}),
    );
    let made = command(
        &mut doc,
        json!({"cmd": "drafting_explode", "drawing": "D1", "handles": [r["handle"]]}),
    );
    assert_eq!(made["handles"].as_array().unwrap().len(), 2, "{made}");
    let entities = inside(&doc, [90.0, 90.0], [110.0, 120.0]);
    let types: Vec<&str> = entities
        .iter()
        .map(|e| e["type"].as_str().unwrap())
        .collect();
    assert_eq!(types, ["LINE", "TEXT"]);
    let end = entities[0]["end"].as_array().unwrap();
    assert!((end[0].as_f64().unwrap() - 100.0).abs() < 1e-9);
    assert!((end[1].as_f64().unwrap() - 110.0).abs() < 1e-9);
    assert_eq!(entities[1]["text"], "D3");
    // A line is no block reference.
    refused(
        &mut doc,
        json!({"cmd": "drafting_explode", "drawing": "D1", "handles": [entities[0]["handle"]]}),
    );
}
