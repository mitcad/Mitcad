// SPDX-License-Identifier: MIT
//! Duplicate a CAM operation (mitcad#3019, GitHub mitcad/Mitcad#1032),
//! through the JSON api on the mock kernel: `cam_operation_duplicate` puts
//! a copy with the operation's values and references right after it in its
//! setup, named with the next free number and not generated yet, as one
//! undo step; the copy changes and generates on its own; an operation the
//! design does not have and a full setup are refused, the setup unchanged.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The most operations a setup has (`mitcad_model::cam::MAX_OPERATIONS`).
const MAX_OPERATIONS: usize = 256;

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

/// A 40 x 30 x 10 block, a 12 x 10 rectangle at (10, 10) on a second
/// sketch (F3), a router with a 6 mm flat end mill (1), the design's only
/// machine, and a setup (1) whose stock's top is the block's.
fn block_with_setup() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [10, 10], "width": 12, "height": 10},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": {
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
                {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
                 "flute_length": 18, "length": 25,
                 "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}}
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 0}}}),
    );
    doc
}

/// An outside contour of the small rectangle, 0.5 mm left on it.
fn outside() -> Value {
    json!({"kind": {"type": "contour", "side": "outside"}, "tool": 1,
        "inputs": [{"kind": "region", "sketch": "F3", "region": R}],
        "depths": {"bottom": -2}, "stock_to_leave": 0.5})
}

fn operations(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"]
        .as_array()
        .unwrap()
        .clone()
}

fn names(doc: &Document<MockKernel>) -> Vec<String> {
    operations(doc)
        .iter()
        .map(|o| o["name"].as_str().unwrap().to_owned())
        .collect()
}

/// An operation as `cam_operations` gives it.
fn operation(doc: &Document<MockKernel>, id: &Value) -> Value {
    operations(doc)
        .into_iter()
        .find(|o| o["id"] == *id)
        .unwrap_or_else(|| panic!("no operation {id}"))
}

/// An operation's saved values and references: without its id and name.
fn saved(op: &Value) -> Value {
    let mut op = op.clone();
    let fields = op.as_object_mut().unwrap();
    fields.remove("id");
    fields.remove("name");
    op
}

fn undo_depth(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo_depth"].clone()
}

#[test]
fn duplicate_puts_a_copy_right_after_the_operation_to_change() {
    let mut doc = block_with_setup();
    let first = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": outside()}),
    )["operation"]
        .clone();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": outside()}),
    );
    let source = operation(&doc, &first);
    assert_eq!(source["name"], json!("Contour 1"));

    let copy = command(
        &mut doc,
        json!({"cmd": "cam_operation_duplicate", "operation": first}),
    )["operation"]
        .clone();
    assert!(copy.is_u64(), "{copy}");
    assert_ne!(copy, first);
    let undo = query(&doc, json!({"query": "document"}))["undo"].clone();
    assert_eq!(undo, json!("Duplicate CAM Operation"));
    let again = command(
        &mut doc,
        json!({"cmd": "cam_operation_duplicate", "operation": first}),
    )["operation"]
        .clone();
    assert_eq!(
        names(&doc),
        ["Contour 1", "Contour 1 (3)", "Contour 1 (2)", "Contour 2"]
    );
    let ops = operations(&doc);
    assert_eq!(ops[1]["id"], again);
    assert_eq!(ops[2]["id"], copy);
    // The copies keep every saved value and reference, and are not
    // generated yet.
    assert_eq!(saved(&ops[1]), saved(&source), "{ops:?}");
    assert_eq!(saved(&ops[2]), saved(&source), "{ops:?}");
    assert_eq!(ops[2]["state"], json!("not_generated"));
    assert_eq!(ops[2]["inputs"], source["inputs"]);

    // A copy of a copy numbers from the same name.
    let third = command(
        &mut doc,
        json!({"cmd": "cam_operation_duplicate", "operation": copy}),
    )["operation"]
        .clone();
    assert_eq!(
        names(&doc),
        [
            "Contour 1",
            "Contour 1 (3)",
            "Contour 1 (2)",
            "Contour 1 (4)",
            "Contour 2"
        ]
    );
    // One undo takes the copy away and nothing else.
    let undone = command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(undone["label"], json!("Duplicate CAM Operation"));
    assert_eq!(
        names(&doc),
        ["Contour 1", "Contour 1 (3)", "Contour 1 (2)", "Contour 2"]
    );
    assert!(operations(&doc).iter().all(|o| o["id"] != third));

    // The copy changed alone: the source keeps its values.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": copy, "changes": {"stock_to_leave": 1}}),
    );
    assert_eq!(operation(&doc, &first), source);
    assert_eq!(operation(&doc, &copy)["stock_to_leave"], json!(1.0));
    assert_eq!(operation(&doc, &again)["stock_to_leave"], json!(0.5));

    // Each generates from its own values: the copy left as it was cuts as
    // the source does, the changed one 0.5 mm closer to the rectangle.
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let generated = generated["setups"][0]["operations"].as_array().unwrap();
    assert_eq!(generated.len(), 4);
    for op in generated {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let path = |id: &Value| {
        paths["operations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == *id)
            .cloned()
            .unwrap_or_else(|| panic!("no toolpath of {id}: {paths}"))
    };
    let (source_path, again_path, copy_path) = (path(&first), path(&again), path(&copy));
    assert_eq!(again_path["toolpath"], source_path["toolpath"]);
    let left = |p: &Value| p["bounds"][0][0].as_f64().unwrap();
    assert!(
        (left(&source_path) - left(&copy_path) - 0.5).abs() < 1e-6,
        "{source_path} {copy_path}"
    );
}

#[test]
fn an_unknown_operation_or_a_full_setup_is_refused_and_the_setup_kept() {
    let mut doc = block_with_setup();
    let first = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": outside()}),
    )["operation"]
        .clone();

    // An operation the design does not have; a setup's id is no
    // operation's.
    let before = operations(&doc);
    let depth = undo_depth(&doc);
    for unknown in [999, 1] {
        let refused = doc
            .command(&json!({"cmd": "cam_operation_duplicate", "operation": unknown}).to_string())
            .unwrap_err()
            .to_string();
        assert!(
            refused.contains("There is no such CAM operation."),
            "{refused}"
        );
    }
    assert_eq!(operations(&doc), before);
    assert_eq!(undo_depth(&doc), depth);

    // A setup with its most operations.
    let facings: Vec<Value> = (1..MAX_OPERATIONS)
        .map(|_| {
            json!({"cmd": "cam_operation_add", "setup": 1,
                   "operation": {"kind": {"type": "facing"}, "tool": 1}})
        })
        .collect();
    command(&mut doc, Value::Array(facings));
    let full = operations(&doc);
    assert_eq!(full.len(), MAX_OPERATIONS);
    let depth = undo_depth(&doc);
    let refused = doc
        .command(&json!({"cmd": "cam_operation_duplicate", "operation": first}).to_string())
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains(&format!("A setup has at most {MAX_OPERATIONS} operations")),
        "{refused}"
    );
    assert_eq!(operations(&doc), full);
    assert_eq!(undo_depth(&doc), depth);
}

/// Copy and Paste of operations (idea C2): a copy into another setup at a
/// place there, one undo step; its values and picks kept; a tool the other
/// setup's machine lacks refused in words.
#[test]
fn a_copy_goes_into_another_setup_at_its_place() {
    let mut doc = block_with_setup();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 0}}}),
    );
    let first = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": outside()}),
    )["operation"]
        .clone();
    let second = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 2, "operation": outside()}),
    )["operation"]
        .clone();
    let pasted = command(
        &mut doc,
        json!({"cmd": "cam_operation_duplicate", "operation": first, "setup": 2, "index": 0}),
    )["operation"]
        .clone();
    let in_two = query(&doc, json!({"query": "cam_operations", "setup": 2}))["operations"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(in_two.len(), 2);
    assert_eq!(in_two[0]["id"], pasted, "first in setup 2");
    assert_eq!(in_two[1]["id"], second);
    let original = operation(&doc, &first);
    assert_eq!(saved(&in_two[0]), saved(&original));
    // Setup 1 keeps its one operation; one undo step takes the copy away.
    assert_eq!(operations(&doc).len(), 1);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(
        query(&doc, json!({"query": "cam_operations", "setup": 2}))["operations"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // Past the end: last.
    let last = command(
        &mut doc,
        json!({"cmd": "cam_operation_duplicate", "operation": first, "setup": 2, "index": 99}),
    )["operation"]
        .clone();
    let in_two = query(&doc, json!({"query": "cam_operations", "setup": 2}))["operations"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(in_two.last().unwrap()["id"], last);
}
