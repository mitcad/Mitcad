// SPDX-License-Identifier: MIT
//! Split Body's Separate Pieces (`keep_pieces`, mitcad#3208) with the mock
//! kernel: three boxes F1, F2 and F3 apart, joined into one body F1.b0 of
//! three separate pieces (`one_body`, as an imported body of several
//! solids comes in). Several picks keep several pieces; the body keeps its
//! id and later features see the kept pieces. A pick whose face is gone says which pick it is; when
//! none is left the feature fails. The preview lists every piece with a
//! face of it and the picks that keep it.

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

fn feature(doc: &Document<MockKernel>, uid: &Value) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))
}

/// Boxes F1, F2 and F3 side by side with gaps between them, joined into
/// F1.b0 by the combine F4, one body of three pieces.
fn three_pieces() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    for x in [0, 50, 100] {
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [x, 0],
                   "length": 30, "width": 20, "height": 10, "operation": "new_body"}}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "combine", "target": "F1.b0",
               "tools": ["F2.b0", "F3.b0"], "operation": "join", "one_body": true}}),
    );
    doc
}

fn keep(faces: Value) -> Value {
    json!({"type": "keep_pieces", "body": "F1.b0", "faces": faces})
}

/// The features whose faces the body has, sorted.
fn makers(doc: &Document<MockKernel>) -> Vec<String> {
    let uid = "F1.b0".parse().unwrap();
    let shape = doc.body_shape(uid).expect("the body");
    let mut makers: Vec<String> = shape.faces.iter().map(|f| f.feature.to_string()).collect();
    makers.sort();
    makers.dedup();
    makers
}

fn body_uids(doc: &Document<MockKernel>) -> Vec<String> {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["uid"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn several_picks_keep_several_pieces() {
    let mut doc = three_pieces();
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": keep(json!(["F1:top", "F3:side0"]))}),
    );
    assert_eq!(feature(&doc, &added["uid"])["status"], "ok", "{added}");
    assert_eq!(body_uids(&doc), vec!["F1.b0"]);
    assert_eq!(makers(&doc), vec!["F1", "F3"]);
    // Two picks on one piece keep it once.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": added["uid"],
               "def": keep(json!(["F1:top", "F1:bottom"]))}),
    );
    assert_eq!(makers(&doc), vec!["F1"]);
}

#[test]
fn later_features_see_the_kept_pieces_under_the_body_id() {
    let mut doc = three_pieces();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": keep(json!(["F3:top"]))}),
    );
    // A face of the kept piece is still found by its name.
    let later = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "delete_face", "body": "F1.b0",
               "faces": ["F3:side1"]}}),
    );
    let state = feature(&doc, &later["uid"]);
    assert_ne!(state["status"], "error", "{state}");
    // A face of a piece taken away is not.
    let gone = doc.command(
        &json!({"cmd": "add_feature", "def": {"type": "delete_face", "body": "F1.b0",
                "faces": ["F2:side1"]}})
        .to_string(),
    );
    // Refused, or added failing.
    if let Ok(reply) = gone {
        let reply: Value = serde_json::from_str(&reply).unwrap();
        let state = feature(&doc, &reply["uid"]);
        assert_eq!(state["status"], "error", "{state}");
    }
}

#[test]
fn a_gone_pick_says_which_and_none_left_fails() {
    let mut doc = three_pieces();
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": keep(json!(["F1:top", "F3:top"]))}),
    );
    // The join leaves the third box out: the second pick's face is gone,
    // the first piece is kept with a warning that names the pick.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F4",
               "def": {"type": "combine", "target": "F1.b0", "tools": ["F2.b0"],
                       "operation": "join", "one_body": true}}),
    );
    let state = feature(&doc, &added["uid"]);
    assert_eq!(state["status"], "warning", "{state}");
    let warnings = state["warnings"].to_string();
    assert!(
        warnings.contains("a piece to keep is no longer found (pick 2:"),
        "{state}"
    );
    assert_eq!(makers(&doc), vec!["F1"]);
    // No pick is found: the feature says so and fails.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": added["uid"], "def": keep(json!(["F3:top"]))}),
    );
    let state = feature(&doc, &added["uid"]);
    assert_eq!(state["status"], "error", "{state}");
    let error = state["error"].to_string();
    assert!(
        error.contains("none of the pieces to keep is found any more (pick 1:"),
        "{state}"
    );
}

#[test]
fn the_preview_lists_every_piece_with_a_face_and_its_picks() {
    let mut doc = three_pieces();
    let preview = doc
        .preview(
            &json!({"cmd": "add_feature", "def": keep(json!(["F2:top", "F2:side0"]))}).to_string(),
        )
        .unwrap();
    let preview: Value = serde_json::from_str(&preview).unwrap();
    assert_eq!(preview["status"], "ok", "{preview}");
    let choices = preview["piece_choices"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(choices.len(), 3, "{preview}");
    let faces: Vec<&str> = choices
        .iter()
        .map(|c| c["face"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(
        faces,
        vec!["F1:bottom", "F2:bottom", "F3:bottom"],
        "{preview}"
    );
    let kept: Vec<bool> = choices
        .iter()
        .map(|c| c["kept"].as_bool().unwrap())
        .collect();
    assert_eq!(kept, vec![false, true, false], "{preview}");
    assert_eq!(choices[1]["picks"], json!([0, 1]), "{preview}");
    assert!(choices[0].get("picks").is_none(), "{preview}");
    assert!(
        choices
            .iter()
            .all(|c| c["point"].as_array().map(Vec::len) == Some(3) && c["body"] == "F1.b0"),
        "{preview}"
    );
}

#[test]
fn a_body_of_one_piece_is_kept_as_it_is_with_a_warning() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 30, "width": 20, "height": 10, "operation": "new_body"}}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": keep(json!(["F1:top"]))}),
    );
    let state = feature(&doc, &added["uid"]);
    assert_eq!(state["status"], "warning", "{state}");
    assert!(
        state["warnings"]
            .to_string()
            .contains("the body is a single piece"),
        "{state}"
    );
    assert_eq!(makers(&doc), vec!["F1"]);
}
