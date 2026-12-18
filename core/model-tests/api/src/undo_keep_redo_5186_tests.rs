// SPDX-License-Identifier: MIT
//! `undo` with `keep_redo: false` (mitcad#5186): the step taken back is
//! dropped, not put on the redo stack, and the redo steps there before
//! stay. The Browser's eye swipe cancelled with Esc takes its steps back so:
//! Redo then brings back none of the rows it changed.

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

fn document(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(&doc.query(r#"{"query": "document"}"#).unwrap()).unwrap()
}

/// A design with two named views, `A` and `B`, each its own undo step.
fn two_steps() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for name in ["A", "B"] {
        command(
            &mut doc,
            json!({"cmd": "add_named_view", "name": name,
                   "eye": [100, -100, 100], "target": [0, 0, 0], "up": [0, 0, 1],
                   "height": 50}),
        );
    }
    doc
}

#[test]
fn an_undo_without_redo_drops_its_step() {
    let mut doc = two_steps();
    let depth = document(&doc)["undo_depth"].as_u64().unwrap();
    let label = document(&doc)["undo"].clone();
    assert!(label.is_string());
    assert_eq!(
        command(&mut doc, json!({"cmd": "undo", "keep_redo": false}))["label"],
        label
    );
    let after = document(&doc);
    assert_eq!(after["undo_depth"], json!(depth - 1));
    // Nothing to redo: the step is gone.
    assert_eq!(after["redo"], Value::Null);
    assert_eq!(after["redo_revision"], Value::Null);
    assert_eq!(
        command(&mut doc, json!({"cmd": "redo"}))["label"],
        Value::Null
    );
    assert_eq!(document(&doc)["undo_depth"], json!(depth - 1));
}

#[test]
fn the_redo_steps_from_before_stay() {
    let mut doc = two_steps();
    // B undone as usual: Redo offers it.
    command(&mut doc, json!({"cmd": "undo"}));
    let before = document(&doc);
    assert!(before["redo"].is_string());
    // A taken back without a redo step: Redo still offers B, the same step.
    command(&mut doc, json!({"cmd": "undo", "keep_redo": false}));
    let after = document(&doc);
    assert_eq!(after["redo"], before["redo"]);
    assert_eq!(after["redo_revision"], before["redo_revision"]);
    assert_eq!(after["undo_depth"], json!(0));
}

#[test]
fn keep_redo_true_is_the_usual_undo() {
    let mut doc = two_steps();
    let revision = document(&doc)["revision"].clone();
    command(&mut doc, json!({"cmd": "undo", "keep_redo": true}));
    assert_eq!(document(&doc)["redo_revision"], revision);
}

#[test]
fn nothing_to_undo_changes_nothing() {
    let mut doc = Document::new(MockKernel::default());
    assert_eq!(
        command(&mut doc, json!({"cmd": "undo", "keep_redo": false}))["label"],
        Value::Null
    );
    assert_eq!(document(&doc)["undo_depth"], json!(0));
    assert_eq!(document(&doc)["redo"], Value::Null);
}
