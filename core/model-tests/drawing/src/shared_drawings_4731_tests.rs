// SPDX-License-Identifier: MIT
//! The document's drawings held shared (mitcad#4731): a command on one
//! drawing, its undo step, undo and redo and a clone of the state copy
//! pointers, not the other drawings; `set_drawing` takes the same pointer
//! as no change, finds what changed part by part and checks only that;
//! the design file is written as before.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use mitcad_model_drawing::def::{Drawing, DrawingChanges, DrawingSheet};
use mitcad_model_drawing::shared::SharedDrawing;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// A body with three drawings, each with a base view of it.
fn three_drawings() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    for name in ["First", "Second", "Third"] {
        command(&mut doc, json!({"cmd": "add_drawing", "name": name}));
        command(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": name, "type": "base",
                   "direction": "front", "at": [150, 120]}),
        );
    }
    doc
}

/// Whether each drawing is the same pointer as the one at its place.
fn shared(now: &[SharedDrawing], then: &[SharedDrawing]) -> Vec<bool> {
    assert_eq!(now.len(), then.len());
    now.iter()
        .zip(then)
        .map(|(a, b)| SharedDrawing::ptr_eq(a, b))
        .collect()
}

#[test]
fn a_command_on_one_drawing_leaves_the_others_shared() {
    let mut doc = three_drawings();
    let before = doc.drawings().to_vec();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "Second", "view": 1, "move": [10, 5]}),
    );
    let after = doc.drawings().to_vec();
    assert_eq!(shared(&after, &before), [true, false, true]);
    assert_ne!(after[1], before[1], "the moved view's drawing changed");

    // The undo step holds the drawings as they were, the same pointers.
    let step = doc.history_state(true).expect("an undo step");
    assert_eq!(shared(&step.drawings, &before), [true, true, true]);

    // Undo and redo bring back the pointers, copying no drawing.
    doc.undo().expect("undone");
    assert_eq!(shared(doc.drawings(), &before), [true, true, true]);
    doc.redo().expect("done again");
    assert_eq!(shared(doc.drawings(), &after), [true, true, true]);

    // A clone of the state shares every drawing, and equals it.
    let copy = doc.state().clone();
    assert_eq!(shared(&copy.drawings, doc.drawings()), [true, true, true]);
    assert!(copy == *doc.state());

    // Recompute All reads the drawings as they are and keeps them shared.
    doc.try_recompute_all().expect("recomputed");
    assert_eq!(shared(doc.drawings(), &after), [true, true, true]);
}

#[test]
fn set_drawing_takes_what_changed() {
    let mut doc = three_drawings();
    let before = doc.drawings().to_vec();
    let uid = before[1].uid;
    let depth = doc.undo_depth();

    // The drawing as it is held: no change, no step.
    doc.set_drawing(uid, "Edit Second".to_owned(), before[1].clone())
        .unwrap();
    assert_eq!(doc.undo_depth(), depth);
    // A copy of the same content: no change either.
    doc.set_drawing(uid, "Edit Second".to_owned(), Drawing::clone(&before[1]))
        .unwrap();
    assert_eq!(doc.undo_depth(), depth);
    assert_eq!(shared(doc.drawings(), &before), [true, true, true]);

    // A changed sheet that cannot be kept is refused as before.
    let mut nameless = Drawing::clone(&before[1]);
    nameless.sheets[0].name = String::new();
    let refused = doc
        .set_drawing(uid, "Edit Second".to_owned(), nameless)
        .unwrap_err()
        .to_string();
    assert!(refused.contains("a sheet needs a name"), "{refused}");
    assert_eq!(doc.undo_depth(), depth);

    // A changed sheet that can: one step; the other drawings stay shared.
    let mut renamed = Drawing::clone(&before[1]);
    renamed.sheets[0].name = "Front".to_owned();
    doc.set_drawing(uid, "Edit Second".to_owned(), renamed)
        .unwrap();
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(doc.drawings()[1].sheets[0].name, "Front");
    assert_eq!(shared(doc.drawings(), &before), [true, false, true]);
}

#[test]
fn what_changed_is_found_part_by_part() {
    let doc = three_drawings();
    let old = Drawing::clone(&doc.drawings()[0]);
    assert_eq!(old.clone().changes_from(&old), None);

    let mut moved = old.clone();
    moved.sheets[0].views[0].place[0] += 5.0;
    let changes = moved.changes_from(&old).expect("a change");
    assert_eq!(
        changes,
        DrawingChanges {
            rest: false,
            sheets: vec![true]
        }
    );
    moved.check_changes(&changes).unwrap();

    let mut more = old.clone();
    more.sheets.push(DrawingSheet::new("Sheet2").into());
    let changes = more.changes_from(&old).expect("a change");
    assert_eq!(
        changes,
        DrawingChanges {
            rest: true,
            sheets: vec![false, true]
        }
    );
    more.check_changes(&changes).unwrap();

    // The rules over the whole drawing hold whatever changed: a view id
    // twice, on a sheet that did not change and one that did.
    let mut twice = more.clone();
    let view = twice.sheets[0].views[0].clone();
    twice.sheets[1].views.push(view);
    let changes = twice.changes_from(&more).expect("a change");
    assert_eq!(changes.sheets, [false, true]);
    let refused = twice.check_changes(&changes).unwrap_err();
    assert_eq!(refused, twice.check().unwrap_err());
    assert!(refused.contains("is listed more than once"), "{refused}");
}

#[test]
fn shared_drawings_save_and_compare_as_before() {
    let doc = three_drawings();
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file["drawings"][1]["name"], "Second");
    assert_eq!(file["drawings"][1]["sheets"][0]["views"][0]["id"], 1);

    // Read again: written byte for byte the same, and the states equal by
    // content, as their drawings are held apart.
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(
        shared(loaded.drawings(), doc.drawings()),
        [false, false, false]
    );
    assert_eq!(loaded.drawings(), doc.drawings());
    assert!(loaded.state() == doc.state());

    // A shared drawing reads, compares and is written as the drawing.
    let one = doc.drawings()[0].clone();
    let plain = Drawing::clone(&one);
    assert_eq!(one, plain);
    assert_eq!(SharedDrawing::new(plain.clone()), one);
    assert_eq!(
        serde_json::to_string(&one).unwrap(),
        serde_json::to_string(&plain).unwrap()
    );
    let back: SharedDrawing = serde_json::from_str(&serde_json::to_string(&one).unwrap()).unwrap();
    assert_eq!(back, plain);
    assert_eq!(format!("{one:?}"), format!("{plain:?}"));
}
