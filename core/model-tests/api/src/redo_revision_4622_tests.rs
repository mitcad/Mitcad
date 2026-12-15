// SPDX-License-Identifier: MIT
//! The `document` query's `redo_revision` (mitcad#4622): the revision of the
//! state Redo brings back, which the Redo button of Cancel Sketch's message
//! checks before it redoes. It names one redo step, not a label: another
//! edit of the same sketch, taken back, is a different step with the same
//! label and another revision.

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

/// A sketch edit as Cancel Sketch takes it back: its steps merged into one
/// named `Edit Sketch1` and undone. Returns the revision the edit made.
fn cancel_edit(doc: &mut Document<MockKernel>, end: [f64; 2]) -> u64 {
    let depth = document(doc)["undo_depth"].as_u64().unwrap();
    command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": end}),
    );
    command(
        doc,
        json!({"cmd": "sketch.add_point", "sketch": "F1", "at": [end[0], 5.0]}),
    );
    command(
        doc,
        json!({"cmd": "merge_undo", "depth": depth, "label": "Edit Sketch1"}),
    );
    let edited = document(doc)["revision"].as_u64().unwrap();
    assert_eq!(
        command(doc, json!({"cmd": "undo"}))["label"],
        "Edit Sketch1"
    );
    edited
}

#[test]
fn redo_revision_is_the_state_redo_brings_back() {
    let mut doc = Document::new(MockKernel::default());
    // Nothing to redo: null.
    assert_eq!(document(&doc)["redo_revision"], Value::Null);
    command(&mut doc, json!({"cmd": "sketch.create"}));
    assert_eq!(document(&doc)["redo_revision"], Value::Null);

    let edited = cancel_edit(&mut doc, [10.0, 0.0]);
    let canceled = document(&doc);
    assert_eq!(canceled["redo"], "Edit Sketch1");
    assert_eq!(canceled["redo_revision"], json!(edited));
    assert_ne!(canceled["revision"], json!(edited));

    // Redo makes that revision the state's again; Undo offers it again.
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(document(&doc)["revision"], json!(edited));
    assert_eq!(document(&doc)["redo_revision"], Value::Null);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(document(&doc)["redo_revision"], json!(edited));

    // An undo further back offers another step; a redo back to the
    // canceled state offers the canceled edit again.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_ne!(document(&doc)["redo_revision"], json!(edited));
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(document(&doc)["redo_revision"], json!(edited));
}

#[test]
fn another_edit_with_the_same_label_has_another_redo_revision() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let first = cancel_edit(&mut doc, [10.0, 0.0]);
    let after_first = document(&doc);
    // The same sketch edited again and taken back again: the same label,
    // the same undo depth and the same state's revision, but Redo would
    // bring back the second edit, which the first one's revision tells.
    let second = cancel_edit(&mut doc, [20.0, 0.0]);
    let after_second = document(&doc);
    assert_eq!(after_second["redo"], after_first["redo"]);
    assert_eq!(after_second["undo_depth"], after_first["undo_depth"]);
    assert_eq!(after_second["revision"], after_first["revision"]);
    assert_ne!(first, second);
    assert_eq!(after_second["redo_revision"], json!(second));

    // A new change clears redo: null.
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 5], "end": [5, 5]}),
    );
    assert_eq!(document(&doc)["redo_revision"], Value::Null);
}
