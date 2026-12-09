// SPDX-License-Identifier: MIT
//! Split Body by a single plane keeps its pieces' ids across large size
//! edits (mitcad#3846, GitHub mitcad/Mitcad#1340), with the mock kernel,
//! its pieces measured by their bounds: a 40 x `box_l` x 30 box split by
//! the xy plane moved up 15 mm, the upper piece shelled open at the cut
//! face. `box_l` 50 → 20 → 50 changes each piece's volume 2.5 times,
//! beyond what matching by measures allows; each piece alone on its side
//! of the plane continues the piece that was there, also after a save and
//! a reopen. A piece truly removed (the kept side changed) is gone and its
//! reader fails saying so; it comes back with its side.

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
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A mock kernel that cuts a box's bounds by a plane square to an axis and
/// measures pieces by their bounds.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel.measures.set(true);
    kernel.split_bounds.set(true);
    kernel.copies_by_bounds.set(true);
    kernel
}

/// The box F1 (body F1.b0) of 40 x `box_l` x 30 from the origin,
/// `box_l` = 50, split by the xy plane moved up 15 mm (F2: the lower
/// piece keeps F1.b0, the upper is F2.b0) and the upper piece shelled
/// open at the cut face (F3).
fn shelled_box() -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "box_l", "expression": "50"}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 40, "width": "box_l", "height": 30, "operation": "new_body"}}),
    );
    assert_eq!(added["uid"], "F1", "{added}");
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "cut", "expression": "15"}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "split_body", "bodies": ["F1.b0"],
               "tool": "xy", "offset": "cut"}}),
    );
    assert_eq!(added["uid"], "F2", "{added}");
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "shell", "body": "F2.b0",
               "faces": ["F2:split"], "inside": 2}}),
    );
    assert_eq!(added["uid"], "F3", "{added}");
    doc
}

fn feature(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))
}

/// Each body with the z extent of its bounds, in the order of their ids.
fn bodies(doc: &Document<MockKernel>) -> Vec<(String, [f64; 2])> {
    let mut bodies: Vec<(String, [f64; 2])> = query(doc, json!({"query": "bodies", "bbox": true}))
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            (
                b["uid"].as_str().unwrap().to_owned(),
                [
                    b["bbox"]["min"][2].as_f64().unwrap(),
                    b["bbox"]["max"][2].as_f64().unwrap(),
                ],
            )
        })
        .collect();
    bodies.sort_by(|a, b| a.0.cmp(&b.0));
    bodies
}

/// The split and the shell built without a warning, the box's body the
/// lower piece and F2.b0 the upper one, `box_l` long.
fn as_built(doc: &Document<MockKernel>, length: f64, when: &str) {
    for uid in ["F2", "F3"] {
        let state = feature(doc, uid);
        assert_eq!(state["status"], "ok", "{when}: {uid}: {state}");
    }
    assert_eq!(
        bodies(doc),
        vec![
            ("F1.b0".to_owned(), [0.0, 15.0]),
            ("F2.b0".to_owned(), [15.0, 30.0]),
        ],
        "{when}"
    );
    let shelled = query(doc, json!({"query": "bodies", "bbox": true}))
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["uid"] == "F2.b0")
        .cloned()
        .unwrap();
    assert_eq!(shelled["bbox"]["max"][1], length, "{when}: {shelled}");
}

fn set_length(doc: &mut Document<MockKernel>, length: f64) {
    command(
        doc,
        json!({"cmd": "set_parameter", "name": "box_l", "value": length}),
    );
}

#[test]
fn the_pieces_keep_their_ids_when_the_box_is_resized_and_back() {
    let mut doc = shelled_box();
    as_built(&doc, 50.0, "built at 50");
    set_length(&mut doc, 20.0);
    as_built(&doc, 20.0, "50 -> 20");
    set_length(&mut doc, 50.0);
    as_built(&doc, 50.0, "20 -> 50");

    // Saved and opened again, and the same again.
    let json = doc.to_json();
    let mut opened = Document::from_json(&json, kernel()).unwrap();
    opened.recompute();
    as_built(&opened, 50.0, "opened at 50");
    set_length(&mut opened, 20.0);
    as_built(&opened, 20.0, "opened, 50 -> 20");
    set_length(&mut opened, 50.0);
    as_built(&opened, 50.0, "opened, 20 -> 50");
    // Undo goes back through the lengths as they were.
    opened.undo();
    as_built(&opened, 20.0, "undone to 20");
}

#[test]
fn a_piece_truly_removed_is_gone_and_comes_back_with_its_side() {
    let mut doc = shelled_box();
    set_length(&mut doc, 20.0);
    // The split keeps only the lower piece: the upper one is gone, and the
    // shell that names it fails saying so.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2",
               "def": {"type": "split_body", "bodies": ["F1.b0"], "tool": "xy",
                       "offset": "cut", "keep": [{"side": "back"}]}}),
    );
    assert_eq!(feature(&doc, "F2")["status"], "ok");
    assert_eq!(bodies(&doc), vec![("F1.b0".to_owned(), [0.0, 15.0])]);
    let shell = feature(&doc, "F3");
    assert_eq!(shell["status"], "error", "{shell}");
    assert!(
        shell["error"]
            .as_str()
            .unwrap_or_default()
            .contains("is a piece SplitBody1 no longer makes"),
        "{shell}"
    );
    // Both pieces kept again: the upper one is F2.b0 again.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2",
               "def": {"type": "split_body", "bodies": ["F1.b0"], "tool": "xy",
                       "offset": "cut"}}),
    );
    as_built(&doc, 20.0, "both kept again");
}
