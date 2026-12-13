// SPDX-License-Identifier: MIT
//! Where a sketch of a component placed several times was made
//! (mitcad#4478, follow-up of mitcad#4455): `set_sketch_place` keeps the
//! occurrence a sketch without links was made on, as display state saved
//! with the design, and the timeline gives it as the sketch's `place`, so
//! that the application draws the sketch there again after the design is
//! opened. Designs saved without it have no place.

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
    doc.command(&command.to_string())
        .expect_err(&command.to_string())
        .to_string()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// The timeline's `place` of a feature (null: none).
fn place(doc: &Document<MockKernel>, uid: &str) -> Value {
    let timeline = query(doc, json!({"query": "timeline"}));
    let feature = timeline["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid)
        .unwrap_or_else(|| panic!("{uid} is not in the timeline"));
    feature.get("place").cloned().unwrap_or(Value::Null)
}

/// Bolt (C1) placed three times in the root, one definition: Bolt:1 (O1),
/// Bolt:2 and Bolt:3, copies 40 and 80 mm along x; Sketch1 (F1) of Bolt on
/// its XY plane, a circle in it; Sketch2 (F2) of the root. Returns the
/// document and the copies' occurrence uids.
fn bolts() -> (Document<MockKernel>, String, String) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "create_component", "name": "Bolt"}));
    let bolt_sketch = command(&mut doc, json!({"cmd": "sketch.create"}));
    assert_eq!(bolt_sketch["uid"], json!("F1"));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 6}),
    );
    let mut copies = Vec::new();
    for x in [40, 80] {
        command(
            &mut doc,
            json!({"cmd": "activate_component", "component": "Root"}),
        );
        let copy = command(
            &mut doc,
            json!({"cmd": "copy_occurrence", "occurrence": "O1",
                   "transform": [[1, 0, 0, x], [0, 1, 0, 0], [0, 0, 1, 0]]}),
        );
        copies.push(copy["occurrence"].as_str().unwrap().to_owned());
    }
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "Root"}),
    );
    let root_sketch = command(&mut doc, json!({"cmd": "sketch.create"}));
    assert_eq!(root_sketch["uid"], json!("F2"));
    let third = copies.pop().unwrap();
    let second = copies.pop().unwrap();
    (doc, second, third)
}

#[test]
fn the_place_is_display_state_with_its_own_undo_step() {
    let (mut doc, second, _) = bolts();
    assert_eq!(place(&doc, "F1"), Value::Null);
    let sketch = query(&doc, json!({"query": "sketch", "uid": "F1"}));
    let depth = doc.undo_depth();

    command(
        &mut doc,
        json!({"cmd": "set_sketch_place", "sketch": "F1", "occurrence": second}),
    );
    assert_eq!(place(&doc, "F1"), json!(second));
    assert_eq!(undo_label(&doc), json!("Place Sketch1"));
    assert_eq!(doc.undo_depth(), depth + 1);
    // The sketch itself is as it was.
    assert_eq!(query(&doc, json!({"query": "sketch", "uid": "F1"})), sketch);

    // The same place again is no step.
    command(
        &mut doc,
        json!({"cmd": "set_sketch_place", "sketch": "F1", "occurrence": second}),
    );
    assert_eq!(doc.undo_depth(), depth + 1);

    // Undo and Redo take it back and give it again.
    doc.undo();
    assert_eq!(place(&doc, "F1"), Value::Null);
    doc.redo();
    assert_eq!(place(&doc, "F1"), json!(second));

    // An empty path forgets it.
    command(&mut doc, json!({"cmd": "set_sketch_place", "sketch": "F1"}));
    assert_eq!(place(&doc, "F1"), Value::Null);
}

#[test]
fn the_place_is_saved_with_the_design() {
    let (mut doc, second, _) = bolts();
    command(
        &mut doc,
        json!({"cmd": "set_sketch_place", "sketch": "F1", "occurrence": second}),
    );
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file["display"]["sketch_places"], json!({"F1": second}));
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(place(&opened, "F1"), json!(second));

    // Forgotten again: nothing of it is left in the file.
    command(&mut doc, json!({"cmd": "set_sketch_place", "sketch": "F1"}));
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert_eq!(file.get("display"), None);
}

#[test]
fn a_design_saved_without_places_has_none() {
    // A design as saved before mitcad#4478: the application draws its
    // sketches as before.
    let (doc, _, _) = bolts();
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file.get("display"), None);
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(place(&opened, "F1"), Value::Null);
    assert_eq!(place(&opened, "F2"), Value::Null);
}

#[test]
fn a_place_must_lead_to_the_sketch_s_component() {
    let (mut doc, second, _) = bolts();
    // The root's sketch has no occurrence; an empty path is taken.
    let error = refused(
        &mut doc,
        json!({"cmd": "set_sketch_place", "sketch": "F2", "occurrence": second}),
    );
    assert!(
        error.contains("not an occurrence of the sketch's component"),
        "{error}"
    );
    command(&mut doc, json!({"cmd": "set_sketch_place", "sketch": "F2"}));
    // An occurrence that is not there, and a path that is no path.
    let error = refused(
        &mut doc,
        json!({"cmd": "set_sketch_place", "sketch": "F1", "occurrence": "O9"}),
    );
    assert!(
        error.contains("not an occurrence of the sketch's component"),
        "{error}"
    );
    refused(
        &mut doc,
        json!({"cmd": "set_sketch_place", "sketch": "F1", "occurrence": "Bolt:2"}),
    );
    // No sketch, and a feature that is no sketch.
    let error = refused(
        &mut doc,
        json!({"cmd": "set_sketch_place", "sketch": "F9", "occurrence": second}),
    );
    assert!(error.contains("the sketch is not in the design"), "{error}");
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "Bolt"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "uid": "F7", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 10}}}),
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "set_sketch_place", "sketch": "F7", "occurrence": second}),
    );
    assert!(error.contains("is not a sketch"), "{error}");
}

#[test]
fn a_place_whose_occurrence_is_gone_is_not_given() {
    let (mut doc, second, third) = bolts();
    command(
        &mut doc,
        json!({"cmd": "set_sketch_place", "sketch": "F1", "occurrence": third}),
    );
    assert_eq!(place(&doc, "F1"), json!(third));
    command(
        &mut doc,
        json!({"cmd": "delete_occurrence", "occurrence": third}),
    );
    assert_eq!(place(&doc, "F1"), Value::Null);
    doc.undo();
    assert_eq!(place(&doc, "F1"), json!(third));
    // The other copy is still a place of its own.
    command(
        &mut doc,
        json!({"cmd": "set_sketch_place", "sketch": "F1", "occurrence": second}),
    );
    assert_eq!(place(&doc, "F1"), json!(second));
}

#[test]
fn the_place_folds_into_the_sketch_edit_s_step() {
    // As Finish Sketch sends it (mitcad#4478): the place and the sketch's
    // change are one undo step under the edit's label.
    let (mut doc, second, _) = bolts();
    let depth = doc.undo_depth();
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [10, 0], "diameter": 4}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_sketch_place", "sketch": "F1", "occurrence": second}),
    );
    command(
        &mut doc,
        json!({"cmd": "merge_undo", "depth": depth, "label": "Edit Sketch1"}),
    );
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(undo_label(&doc), json!("Edit Sketch1"));
    doc.undo();
    assert_eq!(place(&doc, "F1"), Value::Null);
    doc.redo();
    assert_eq!(place(&doc, "F1"), json!(second));
}
