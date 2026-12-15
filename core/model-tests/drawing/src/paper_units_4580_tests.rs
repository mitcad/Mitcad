// SPDX-License-Identifier: MIT
//! A drawing's Paper Units (mitcad#4580, GitHub #1598): the length unit
//! the application shows its Drawing settings' paper lengths in, kept with
//! the drawing for every sheet of it. Set and reset with `edit_drawing` in
//! one undo step each, answered by the `drawing` query, saved and opened
//! again, an unknown unit refused in words; the stored paper millimetres,
//! the sheets' own Units and what the drawing exports stay as they were.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn drawing(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// A design in inches with a block and Drawing1 of two sheets, the second
/// with Units of its own (mm), its paper lengths set in paper mm.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "set_units", "length": "in"},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "add_drawing", "size": "A3"},
            {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
             "at": [100, 120], "scale": "1:1"},
            {"cmd": "add_drawing_sheet", "drawing": "D1"},
            {"cmd": "edit_drawing_sheet", "drawing": "D1", "sheet": 1, "units": "mm"},
            {"cmd": "edit_drawing", "drawing": "D1", "text_height": 3.175, "center_reach": -2.54,
             "letter_gap": 1.5, "label_height": 6.35, "extension_gap": 1.27, "grid": 12.7},
        ]),
    );
    doc
}

/// The paper lengths of the `drawing` answer, mm.
fn lengths(answer: &Value) -> Vec<Value> {
    [
        "text_height",
        "center_reach",
        "letter_gap",
        "label_height",
        "extension_gap",
        "grid",
    ]
    .iter()
    .map(|k| answer[*k].clone())
    .collect()
}

#[test]
fn paper_units_follow_the_sheets_until_chosen_and_reset() {
    let mut doc = design();
    let before = drawing(&doc);
    // Inherited: no choice of its own, each sheet's Units as they were.
    assert_eq!(before["paper_units"], Value::Null, "{before}");
    assert_eq!(before["sheets"][0]["units"], Value::Null);
    assert_eq!(before["sheets"][1]["units"], "mm");

    // Chosen: one undo step, the paper lengths and the sheets untouched.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "paper_units": "in"}),
    );
    assert_eq!(undo_label(&doc), "Edit Drawing1");
    let chosen = drawing(&doc);
    assert_eq!(chosen["paper_units"], "in");
    assert_eq!(lengths(&chosen), lengths(&before));
    assert_eq!(chosen["sheets"][0]["units"], Value::Null);
    assert_eq!(chosen["sheets"][1]["units"], "mm");
    assert_eq!(chosen["sheets"], before["sheets"]);

    // Another unit, then undone back to inches and redone.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "paper_units": "cm"}),
    );
    assert_eq!(drawing(&doc)["paper_units"], "cm");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(drawing(&doc)["paper_units"], "in");
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(drawing(&doc)["paper_units"], "cm");

    // Reset: null and "" both follow the sheet's Units again.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "paper_units": null}),
    );
    assert_eq!(drawing(&doc)["paper_units"], Value::Null);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "paper_units": "mil"}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "paper_units": ""}),
    );
    let reset = drawing(&doc);
    assert_eq!(reset["paper_units"], Value::Null);
    assert_eq!(lengths(&reset), lengths(&before));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(drawing(&doc)["paper_units"], "mil");
}

#[test]
fn an_unknown_paper_unit_is_refused_in_words() {
    let mut doc = design();
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "paper_units": "furlong"}),
    );
    assert!(error.contains("unknown length unit"), "{error}");
    assert_eq!(drawing(&doc)["paper_units"], Value::Null);
}

#[test]
fn paper_units_are_saved_and_opened_again() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "paper_units": "in"}),
    );
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let defaults = &file["drawings"][0]["defaults"];
    assert_eq!(defaults["paper_units"], "in", "{defaults}");
    // Still paper millimetres in the file.
    assert_eq!(defaults["text_height"], 3.175, "{defaults}");
    assert_eq!(defaults["grid"], 12.7, "{defaults}");
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    let answer = drawing(&loaded);
    assert_eq!(answer["paper_units"], "in");
    assert_eq!(lengths(&answer), lengths(&drawing(&doc)));

    // A drawing without a choice writes none: files made before read and
    // write as they did.
    let plain = design().to_json();
    let file: Value = serde_json::from_str(&plain).unwrap();
    assert!(
        file["drawings"][0]["defaults"].get("paper_units").is_none(),
        "{}",
        file["drawings"][0]["defaults"]
    );
}

#[test]
fn paper_units_leave_the_exported_drawing_as_it_was() {
    let dir = own_folder("paper-units");
    let export = |doc: &mut Document<MockKernel>, name: &str| {
        let path = dir.join(name).to_string_lossy().into_owned();
        command(
            doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path}),
        );
        std::fs::read_to_string(&path).unwrap()
    };
    let mut doc = design();
    let before = export(&mut doc, "before.svg");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "paper_units": "in"}),
    );
    let after = export(&mut doc, "after.svg");
    assert_eq!(before, after);
}

/// A folder of the test's own beside the test program; files in it are
/// written over on the next run.
fn own_folder(name: &str) -> std::path::PathBuf {
    let exe = std::env::current_exe().expect("the test program's path");
    let dir = exe
        .parent()
        .expect("the test program's folder")
        .join("test-folders")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
