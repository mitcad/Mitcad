// SPDX-License-Identifier: MIT
//! A drawing's sheets held shared (mitcad#4828): a command on one sheet of
//! a drawing with many sheets copies that sheet only, so that `set_drawing`
//! neither compares nor checks the others again; undo and redo bring back
//! the very sheets; the model-wide passes (a parameter's rename, Reparent
//! Occurrence) copy a drawing, and a sheet of it, only when they change it.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;
use mitcad_model_drawing::def::{Drawing, DrawingChanges, DrawingSheet};
use mitcad_model_drawing::shared::{SharedDrawing, SharedSheet};

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The sheets of the drawing with many sheets.
const SHEETS: usize = 6;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// A block, a parameter Width and three drawings, each with a base view of
/// the block; the second ("Many") has [`SHEETS`] sheets.
fn drawings() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "Width", "expression": "40 mm"},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    for name in ["First", "Many", "Third"] {
        command(&mut doc, json!({"cmd": "add_drawing", "name": name}));
        command(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": name, "type": "base",
                   "direction": "front", "at": [150, 120]}),
        );
    }
    for _ in 1..SHEETS {
        command(
            &mut doc,
            json!({"cmd": "add_drawing_sheet", "drawing": "Many"}),
        );
    }
    assert_eq!(doc.drawings()[1].sheets.len(), SHEETS);
    doc
}

/// Whether each sheet is the same pointer as the one at its place.
fn shared_sheets(now: &Drawing, then: &Drawing) -> Vec<bool> {
    assert_eq!(now.sheets.len(), then.sheets.len());
    now.sheets
        .iter()
        .zip(&then.sheets)
        .map(|(a, b)| SharedSheet::ptr_eq(a, b))
        .collect()
}

/// Whether each drawing is the same pointer as the one at its place.
fn shared(now: &[SharedDrawing], then: &[SharedDrawing]) -> Vec<bool> {
    assert_eq!(now.len(), then.len());
    now.iter()
        .zip(then)
        .map(|(a, b)| SharedDrawing::ptr_eq(a, b))
        .collect()
}

/// Every sheet but the one at `changed` the same pointer.
fn all_but(changed: usize) -> Vec<bool> {
    (0..SHEETS).map(|i| i != changed).collect()
}

#[test]
fn a_command_on_one_sheet_leaves_the_other_sheets_shared() {
    let mut doc = drawings();
    let before = doc.drawings().to_vec();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": "Many", "sheet": 3, "name": "Details"}),
    );
    let after = doc.drawings().to_vec();
    assert_eq!(after[1].sheets[3].name, "Details");
    // The command copied the sheet it changed, and nothing else: the
    // other sheets are the pointers the drawing held, so set_drawing
    // neither compared nor checked them; the other drawings are shared.
    assert_eq!(shared_sheets(&after[1], &before[1]), all_but(3));
    assert_eq!(shared(&after, &before), [true, false, true]);

    // The undo step holds the drawing as it was.
    let step = doc.history_state(true).expect("an undo step");
    assert_eq!(shared(&step.drawings, &before), [true, true, true]);

    // Undo and redo bring back the very drawings and sheets.
    doc.undo().expect("undone");
    assert_eq!(shared(doc.drawings(), &before), [true, true, true]);
    doc.redo().expect("done again");
    assert_eq!(shared(doc.drawings(), &after), [true, true, true]);
    assert_eq!(shared_sheets(&doc.drawings()[1], &before[1]), all_but(3));

    // Recompute All compares the drawings by pointer: no step, nothing
    // copied.
    let depth = doc.undo_depth();
    doc.try_recompute_all().expect("recomputed");
    assert_eq!(doc.undo_depth(), depth);
    assert_eq!(shared(doc.drawings(), &after), [true, true, true]);

    // A view moved on the first sheet copies that sheet only.
    let before = doc.drawings()[1].clone();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "Many", "view": 1, "move": [10, 5]}),
    );
    assert_eq!(shared_sheets(&doc.drawings()[1], &before), all_but(0));
}

/// Bringing a drawing up to date (mitcad#4734), which every edit of a
/// drawing does, reads its sheets and copies none it leaves alone
/// (mitcad#5370: it took every sheet through the pointer, copying each).
#[test]
fn bringing_a_drawing_up_to_date_copies_no_sheet_it_leaves_alone() {
    let doc = drawings();
    let held = doc.drawings()[1].clone();
    let mut drawing = Drawing::clone(&held);
    drawing.upgrade_drafting().expect("brought up to date");
    assert_eq!(shared_sheets(&drawing, &held), [true; SHEETS]);
}

#[test]
fn what_changed_is_found_by_the_sheets_pointers() {
    let doc = drawings();
    // A sheet whose content does not equal itself (a view placed at a
    // number that is none): compared by content it would count as
    // changed, and only a sheet that is not read counts as unchanged.
    let mut base = Drawing::clone(&doc.drawings()[1]);
    base.sheets[0].views[0].place[0] = f64::NAN;
    assert!(DrawingSheet::clone(&base.sheets[0]) != *base.sheets[0]);

    let mut edited = base.clone();
    edited.sheets[4].name = "Details".to_owned();
    let changes = edited.changes_from(&base).expect("a change");
    assert_eq!(
        changes,
        DrawingChanges {
            rest: false,
            sheets: all_but(4).iter().map(|same| !same).collect(),
        }
    );
    // Only the changed sheet is checked again, with the rules over the
    // whole drawing.
    edited.check_changes(&changes).unwrap();

    // A clone of the drawing shares its sheets; a copy of the content
    // does not, and its sheets are compared.
    assert_eq!(shared_sheets(&base.clone(), &base), [true; SHEETS]);
    let plain = Drawing::clone(&doc.drawings()[1]);
    let mut copied = plain.clone();
    copied.sheets = plain
        .sheets
        .iter()
        .map(|s| DrawingSheet::clone(s).into())
        .collect();
    assert_eq!(shared_sheets(&copied, &plain), [false; SHEETS]);
    assert_eq!(copied.changes_from(&plain), None);
}

#[test]
fn a_parameter_rename_copies_only_the_drawings_and_sheets_that_show_it() {
    let mut doc = drawings();
    let before = doc.drawings().to_vec();
    // No drawing shows Width: every drawing stays the pointer it was.
    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "Width", "new_name": "Breadth"}),
    );
    assert_eq!(shared(doc.drawings(), &before), [true, true, true]);

    // A text note on the many sheets' third shows it: that drawing and
    // that sheet follow the rename, the rest stay shared.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "Many", "sheet": 2, "type": "text",
               "at": [30, 60], "text": "W = {param:Breadth}"}),
    );
    let before = doc.drawings().to_vec();
    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "Breadth", "new_name": "Span"}),
    );
    let after = doc.drawings().to_vec();
    assert_eq!(shared(&after, &before), [true, false, true]);
    assert_eq!(shared_sheets(&after[1], &before[1]), all_but(2));
    let text = serde_json::to_string(&*after[1].sheets[2]).unwrap();
    assert!(text.contains("{param:Span}"), "{text}");
}

#[test]
fn a_reparent_that_moves_no_drawing_path_keeps_every_drawing_shared() {
    let mut doc = drawings();
    let (_, frame) = doc
        .create_component(Some("Frame"), Transform::IDENTITY, false)
        .unwrap();
    let (panel_component, panel) = doc
        .create_component(Some("Panel"), Transform::IDENTITY, false)
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let before = doc.drawings().to_vec();
    let depth = doc.undo_depth();
    // The root's drawings show the root's block: no path of theirs leads
    // through the moved occurrence.
    command(
        &mut doc,
        json!({"cmd": "reparent_occurrence", "occurrence": panel.to_string(),
               "parent": frame.to_string()}),
    );
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_ne!(
        doc.assembly().occurrence(panel).unwrap().parent,
        ComponentUid::ROOT
    );
    assert_ne!(panel_component, ComponentUid::ROOT);
    assert_eq!(shared(doc.drawings(), &before), [true, true, true]);
}
