// SPDX-License-Identifier: MIT
//! Comments on the CAM (mitcad#7223), on the mock kernel: pinned to a
//! setup, an operation and a toolpath pattern and listed by their names,
//! saved and read back with the fields older builds refuse, the last name
//! kept when the operation is deleted and the deletion undone, a copy
//! without the comments of its original, a pattern followed when the
//! operation that names it leaves it, and a design without such a comment
//! written as before.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A block (F2 on F1), a router with an end mill, a setup (1) and three
/// pockets of the block's profile (2, 3 and 4), the last two in the
/// toolpath pattern Plates.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let pocket = |name: &str| {
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "name": name, "kind": {"type": "pocket"}, "tool": 1, "depths": {"bottom": -5},
            "inputs": [{"kind": "region", "sketch": "F1", "region": R}]}})
    };
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {
                "id": "router",
                "machine": {
                    "name": "Bench router",
                    "controller": "grbl",
                    "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
                    "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                                "nose_diameter": 50, "nose_length": 80},
                    "max_feed": 5000,
                    "rapid_feed": 6000,
                    "tool_changer": {"kind": "manual"}
                },
                "tools": {"tools": [
                    {"number": 1, "shape": {"kind": "flat"}, "diameter": 6,
                     "flute_length": 12, "length": 25,
                     "cutting": {"spindle_rpm": 18000, "feed": 1000, "plunge_feed": 250}},
                ]}
            }},
            {"cmd": "cam_setup_add", "setup": {"bodies": ["F2.b0"]}},
            pocket("Pocket 1"),
            pocket("Pocket 2"),
            pocket("Pocket 3"),
            {"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": [
                {"name": "Plates", "operations": [3, 4],
                 "kind": {"type": "linear", "count": 2, "spacing": 60}}]}},
        ]),
    );
    doc
}

/// The commented design: C1 on the setup, C2 on Pocket 1, C3 on Plates.
fn commented() -> Document<MockKernel> {
    let mut doc = design();
    for target in [
        json!({"cam_setup": 1}),
        json!({"cam_operation": 2}),
        json!({"cam_pattern": 3}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "add_comment", "text": "Look at this", "target": target}),
        );
    }
    doc
}

fn comment(doc: &Document<MockKernel>, id: &str) -> Value {
    query(doc, json!({"query": "comments"}))["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no comment {id}"))
}

/// Its label and whether it is an orphan.
fn labelled(doc: &Document<MockKernel>, id: &str) -> (String, bool) {
    let comment = comment(doc, id);
    let label = comment["label"].as_str().unwrap().to_owned();
    (label, comment["orphaned"].as_bool().unwrap())
}

fn found(name: &str) -> (String, bool) {
    (name.to_owned(), false)
}

fn orphan(name: &str) -> (String, bool) {
    (name.to_owned(), true)
}

#[test]
fn a_comment_is_listed_by_the_name_of_its_target() {
    let mut doc = commented();
    assert_eq!(labelled(&doc, "C1"), found("Setup 1"));
    assert_eq!(labelled(&doc, "C2"), found("Pocket 1"));
    assert_eq!(labelled(&doc, "C3"), found("Plates"));
    assert!(comment(&doc, "C2")["place"].is_null());
    let listed = query(
        &doc,
        json!({"query": "comments", "target": {"cam_operation": 2}}),
    );
    assert_eq!(listed["comments"].as_array().unwrap().len(), 1);
    // Renamed: the comment stays with it.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": 2, "changes": {"name": "Recess"}}),
    );
    assert_eq!(labelled(&doc, "C2"), found("Recess"));
    // What the design does not have is refused.
    for target in [
        json!({"cam_setup": 9}),
        json!({"cam_operation": 9}),
        json!({"cam_pattern": 2}),
    ] {
        let add = json!({"cmd": "add_comment", "text": "x", "target": target});
        assert!(doc.command(&add.to_string()).is_err(), "{add}");
    }
}

#[test]
fn a_deleted_operation_leaves_its_last_name() {
    let mut doc = commented();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": 2, "changes": {"name": "Recess"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_delete", "operation": 2}),
    );
    assert_eq!(labelled(&doc, "C2"), orphan("Recess"));
    // Also once it is saved and opened again.
    let loaded = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(labelled(&loaded, "C2"), orphan("Recess"));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(labelled(&doc, "C2"), found("Recess"));
    // With the setup its operations and patterns go.
    command(&mut doc, json!({"cmd": "cam_setup_delete", "setup": 1}));
    assert_eq!(labelled(&doc, "C1"), orphan("Setup 1"));
    assert_eq!(labelled(&doc, "C2"), orphan("Recess"));
    assert_eq!(labelled(&doc, "C3"), orphan("Plates"));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(labelled(&doc, "C3"), found("Plates"));
}

#[test]
fn a_copy_of_an_operation_has_no_comments() {
    let mut doc = commented();
    let copy = command(
        &mut doc,
        json!({"cmd": "cam_operation_duplicate", "operation": 2}),
    );
    let id = copy["operation"].as_u64().unwrap();
    assert_ne!(id, 2);
    let all = query(&doc, json!({"query": "comments"}));
    assert_eq!(all["comments"].as_array().unwrap().len(), 3);
    assert_eq!(comment(&doc, "C2")["target"], json!({"cam_operation": 2}));
    let on_copy = query(
        &doc,
        json!({"query": "comments", "target": {"cam_operation": id}}),
    );
    assert_eq!(on_copy["comments"], json!([]));
}

#[test]
fn a_pattern_keeps_its_comment_when_an_operation_leaves_it() {
    let mut doc = commented();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_delete", "operation": 3}),
    );
    assert_eq!(comment(&doc, "C3")["target"], json!({"cam_pattern": 4}));
    assert_eq!(labelled(&doc, "C3"), found("Plates"));
    // One undo step brings back both.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(comment(&doc, "C3")["target"], json!({"cam_pattern": 3}));
    // The pattern deleted, its operations staying.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": []}}),
    );
    assert_eq!(labelled(&doc, "C3"), orphan("Plates"));
}

#[test]
fn a_saved_design_has_the_targets_older_builds_refuse() {
    let doc = commented();
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let comments = file["comments"].as_array().unwrap();
    let targets: Vec<&Value> = comments.iter().map(|c| &c["target"]).collect();
    assert_eq!(
        targets,
        [
            &json!({"cam_setup": 1}),
            &json!({"cam_operation": 2}),
            &json!({"cam_pattern": 3}),
        ]
    );
    assert_eq!(comments[1]["last_name"], json!("Pocket 1"));
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(labelled(&loaded, "C2"), found("Pocket 1"));

    // Another target's comment is written as before.
    let mut other = design();
    command(
        &mut other,
        json!({"cmd": "add_comment", "text": "x", "target": {"feature": "F2"}}),
    );
    let file: Value = serde_json::from_str(&other.to_json()).unwrap();
    assert_eq!(file["comments"][0]["target"], json!({"feature": "F2"}));
    assert!(file["comments"][0].get("last_name").is_none());
}

#[test]
fn retargeted_from_an_operation_it_leaves_its_name() {
    let mut doc = commented();
    command(
        &mut doc,
        json!({"cmd": "retarget_comment", "id": "C2", "target": {"feature": "F2"}}),
    );
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert!(file["comments"][1].get("last_name").is_none());
    command(
        &mut doc,
        json!({"cmd": "retarget_comment", "id": "C2", "target": {"cam_operation": 4}}),
    );
    assert_eq!(labelled(&doc, "C2"), found("Pocket 3"));
}
