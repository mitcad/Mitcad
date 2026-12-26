// SPDX-License-Identifier: MIT
//! Where Undo or Redo would leave a drawing's sheet (mitcad#6420,
//! `drawing_sheet_after`), asked before the step runs: a sheet the step
//! takes away, one that gets another place, one the step changes, and a
//! drawing taken away whole. Each answer is held against the drawing once
//! the step has run.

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

fn after(doc: &Document<MockKernel>, sheet: usize, step: &str) -> Value {
    let query =
        json!({"query": "drawing_sheet_after", "drawing": "D1", "sheet": sheet, "step": step});
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    let answer: Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(answer["drawing"], json!("D1"));
    answer
}

/// The sheet's place after the step; the drawing stays.
fn place(doc: &Document<MockKernel>, sheet: usize, step: &str) -> Value {
    let answer = after(doc, sheet, step);
    assert_eq!(answer["drawing_stays"], json!(true), "{answer}");
    answer["sheet"].clone()
}

fn names(doc: &Document<MockKernel>) -> Vec<String> {
    let drawing = doc.find_drawing("D1").unwrap();
    drawing.sheets.iter().map(|s| s.name.clone()).collect()
}

/// Drawing1 with Sheet1, Sheet2 and Sheet3.
fn three_sheets() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    for _ in 0..2 {
        command(
            &mut doc,
            json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
        );
    }
    assert_eq!(names(&doc), ["Sheet1", "Sheet2", "Sheet3"]);
    doc
}

#[test]
fn a_sheet_added_is_gone_after_undo_and_the_others_stay() {
    let mut doc = three_sheets();
    assert_eq!(place(&doc, 2, "undo"), Value::Null);
    assert_eq!(place(&doc, 0, "undo"), json!(0));
    assert_eq!(place(&doc, 1, "undo"), json!(1));
    // Nothing to redo: every sheet stays.
    assert_eq!(place(&doc, 2, "redo"), json!(2));

    // Added in front of the others: they move back a place.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1", "sheet": 0, "name": "Cover"}),
    );
    assert_eq!(names(&doc), ["Cover", "Sheet1", "Sheet2", "Sheet3"]);
    assert_eq!(place(&doc, 0, "undo"), Value::Null);
    assert_eq!(place(&doc, 1, "undo"), json!(0));
    assert_eq!(place(&doc, 3, "undo"), json!(2));
    // The question changed nothing.
    assert_eq!(names(&doc), ["Cover", "Sheet1", "Sheet2", "Sheet3"]);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(names(&doc), ["Sheet1", "Sheet2", "Sheet3"]);
    assert_eq!(place(&doc, 0, "redo"), json!(1));
}

#[test]
fn a_deleted_sheet_moves_the_ones_after_it_and_goes_again_with_redo() {
    let mut doc = three_sheets();
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_sheet", "drawing": "D1", "sheet": 0}),
    );
    assert_eq!(names(&doc), ["Sheet2", "Sheet3"]);
    assert_eq!(place(&doc, 0, "undo"), json!(1));
    assert_eq!(place(&doc, 1, "undo"), json!(2));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(place(&doc, 0, "redo"), Value::Null);
    assert_eq!(place(&doc, 1, "redo"), json!(0));
    assert_eq!(place(&doc, 2, "redo"), json!(1));
}

#[test]
fn a_sheet_moved_or_changed_by_the_step_is_followed() {
    let mut doc = three_sheets();
    command(
        &mut doc,
        json!({"cmd": "move_drawing_sheet", "drawing": "D1", "sheet": 2, "to": 0}),
    );
    assert_eq!(names(&doc), ["Sheet3", "Sheet1", "Sheet2"]);
    assert_eq!(place(&doc, 0, "undo"), json!(2));
    assert_eq!(place(&doc, 1, "undo"), json!(0));

    // Every sheet renamed at its place, two of them to each other's names.
    command(
        &mut doc,
        json!({"cmd": "renumber_drawing_sheets", "drawing": "D1"}),
    );
    assert_eq!(names(&doc), ["Sheet1", "Sheet2", "Sheet3"]);
    for sheet in 0..3 {
        assert_eq!(place(&doc, sheet, "undo"), json!(sheet));
    }

    // One sheet edited.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "sheet": 1, "size": "A2"}),
    );
    assert_eq!(place(&doc, 1, "undo"), json!(1));

    // A step that changes a sheet and adds one: found by its name.
    let depth = doc.undo_depth();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "sheet": 1, "size": "A4"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1", "sheet": 0, "name": "Cover"}),
    );
    doc.merge_undo(depth, "Two changes");
    assert_eq!(place(&doc, 2, "undo"), json!(1));
    assert_eq!(place(&doc, 0, "undo"), Value::Null);
}

#[test]
fn a_drawing_taken_away_takes_its_sheets() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let gone = json!({"drawing": "D1", "drawing_stays": false, "sheet": null});
    assert_eq!(after(&doc, 0, "undo"), gone);
    command(&mut doc, json!({"cmd": "delete_drawing", "drawing": "D1"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(after(&doc, 0, "redo"), gone);
    assert_eq!(after(&doc, 0, "undo"), gone);
}

#[test]
fn a_sheet_or_a_drawing_that_is_not_there_is_refused() {
    let doc = three_sheets();
    for query in [
        json!({"query": "drawing_sheet_after", "drawing": "D1", "sheet": 3, "step": "undo"}),
        json!({"query": "drawing_sheet_after", "drawing": "D9", "sheet": 0, "step": "undo"}),
        json!({"query": "drawing_sheet_after", "drawing": "D1", "sheet": 0, "step": "back"}),
    ] {
        assert!(doc.query(&query.to_string()).is_err(), "{query}");
    }
}
