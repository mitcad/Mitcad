// SPDX-License-Identifier: MIT
//! A drawing sheet moved to another place in its drawing (mitcad#3187), on
//! the case the ticket reports: a drawing of three sheets, each with a
//! view and a text note of its own, whose last sheet is dragged in front
//! of the others. The sheet moves whole, the others keep their order
//! around it; undo and redo are one step each; the order is saved with the
//! design and the PDF of all sheets follows it.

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

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// A sheet as the test tells it apart: its name, its views' ids and its
/// text notes' texts.
#[derive(Debug, Clone, PartialEq)]
struct Seen {
    name: String,
    views: Vec<u64>,
    notes: Vec<String>,
}

/// The drawing's sheets in their order: names and views as the `drawing`
/// query lists them, the notes as the design file keeps them.
fn sheets(doc: &Document<MockKernel>) -> Vec<Seen> {
    let answer = query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "geometry": false}),
    );
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let kept = file["drawings"][0]["sheets"].as_array().unwrap().clone();
    let listed = answer["sheets"].as_array().unwrap();
    assert_eq!(listed.len(), kept.len());
    listed
        .iter()
        .zip(&kept)
        .map(|(sheet, kept)| {
            assert_eq!(sheet["name"], kept["name"]);
            Seen {
                name: sheet["name"].as_str().unwrap().to_owned(),
                views: sheet["views"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v["id"].as_u64().unwrap())
                    .collect(),
                notes: kept["notes"]
                    .as_array()
                    .map(|notes| {
                        notes
                            .iter()
                            .map(|n| n["text"].as_str().unwrap().to_owned())
                            .collect()
                    })
                    .unwrap_or_default(),
            }
        })
        .collect()
}

fn names(seen: &[Seen]) -> Vec<&str> {
    seen.iter().map(|s| s.name.as_str()).collect()
}

/// A 40 x 30 x 20 block, and a drawing of three sheets: on each a base
/// view from its own side and a text note (ALPHA, BRAVO, CHARLIE).
fn three_sheets() -> Document<MockKernel> {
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
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    for (sheet, (direction, text)) in [("front", "ALPHA"), ("top", "BRAVO"), ("right", "CHARLIE")]
        .into_iter()
        .enumerate()
    {
        if sheet > 0 {
            command(
                &mut doc,
                json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
            );
        }
        command(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "sheet": sheet, "type": "base",
                   "direction": direction, "at": [150, 150], "scale": "1:1"}),
        );
        command(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": sheet,
                   "type": "text", "at": [30, 60], "text": text}),
        );
    }
    doc
}

/// Where each text first comes in the PDF of all the drawing's sheets.
fn pdf_order(doc: &mut Document<MockKernel>, name: &str, texts: &[&str]) -> Vec<usize> {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let pdf = dir.join("sheets.pdf");
    let result = command(
        doc,
        json!({"cmd": "export_drawing", "path": pdf.to_string_lossy(), "drawing": "D1"}),
    );
    assert_eq!(result["pages"], 3);
    let bytes = String::from_utf8_lossy(&std::fs::read(&pdf).unwrap()).into_owned();
    std::fs::remove_dir_all(&dir).ok();
    texts
        .iter()
        .map(|text| {
            bytes
                .find(&format!("({text}) Tj"))
                .unwrap_or_else(|| panic!("{text} is not in the PDF"))
        })
        .collect()
}

#[test]
fn the_last_sheet_moved_first_takes_its_views_and_notes_with_it() {
    let mut doc = three_sheets();
    let before = sheets(&doc);
    assert_eq!(names(&before), ["Sheet1", "Sheet2", "Sheet3"]);
    for (sheet, text) in before.iter().zip(["ALPHA", "BRAVO", "CHARLIE"]) {
        assert_eq!(sheet.views.len(), 1, "{sheet:?}");
        assert_eq!(sheet.notes, [text], "{sheet:?}");
    }
    let file_before = doc.to_json();

    // The last tab dragged in front of the others.
    let moved = command(
        &mut doc,
        json!({"cmd": "move_drawing_sheet", "drawing": "D1", "sheet": 2, "to": 0}),
    );
    assert_eq!(moved["drawing"], "D1");
    assert_eq!(moved["sheet"], 0);
    assert_eq!(undo_label(&doc), "Move Sheet3 of Drawing1");
    let after = sheets(&doc);
    assert_eq!(
        after,
        [before[2].clone(), before[0].clone(), before[1].clone()]
    );
    // The sheet asked for by its new place is the one moved, drawn with its
    // view.
    let drawn = query(
        &doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": 0}),
    );
    assert_eq!(drawn["sheets"][0]["name"], "Sheet3");
    assert_eq!(
        drawn["sheets"][0]["views"][0]["id"].as_u64(),
        Some(before[2].views[0])
    );
    // Undo puts it back in one step, redo moves it again.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(sheets(&doc), before);
    assert_eq!(doc.to_json(), file_before);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(sheets(&doc), after);
    assert_eq!(undo_label(&doc), "Move Sheet3 of Drawing1");

    // The PDF of all sheets follows the new order.
    let at = pdf_order(&mut doc, "move-sheet-first", &["ALPHA", "BRAVO", "CHARLIE"]);
    assert!(at[2] < at[0] && at[0] < at[1], "{at:?}");

    // Saved and read again in the new order.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(sheets(&loaded), after);
    let at = pdf_order(
        &mut loaded,
        "move-sheet-loaded",
        &["ALPHA", "BRAVO", "CHARLIE"],
    );
    assert!(at[2] < at[0] && at[0] < at[1], "{at:?}");
}

#[test]
fn a_sheet_moves_later_and_the_others_close_up() {
    let mut doc = three_sheets();
    let before = sheets(&doc);
    let moved = command(
        &mut doc,
        json!({"cmd": "move_drawing_sheet", "drawing": "D1", "sheet": 0, "to": 2}),
    );
    assert_eq!(moved["sheet"], 2);
    assert_eq!(undo_label(&doc), "Move Sheet1 of Drawing1");
    assert_eq!(
        sheets(&doc),
        [before[1].clone(), before[2].clone(), before[0].clone()]
    );
    // One place on, the middle one.
    command(
        &mut doc,
        json!({"cmd": "move_drawing_sheet", "drawing": "D1", "sheet": 1, "to": 0}),
    );
    assert_eq!(names(&sheets(&doc)), ["Sheet3", "Sheet2", "Sheet1"]);
    // Each move is its own undo step.
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(sheets(&doc), before);
}

#[test]
fn the_same_place_is_no_step_and_a_missing_sheet_is_refused() {
    let mut doc = three_sheets();
    let label = undo_label(&doc);
    let file = doc.to_json();
    let moved = command(
        &mut doc,
        json!({"cmd": "move_drawing_sheet", "drawing": "D1", "sheet": 1, "to": 1}),
    );
    assert_eq!(moved["sheet"], 1);
    assert_eq!(undo_label(&doc), label);
    assert_eq!(doc.to_json(), file);
    for (sheet, to) in [(3, 0), (0, 3)] {
        let error = refused(
            &mut doc,
            json!({"cmd": "move_drawing_sheet", "drawing": "D1", "sheet": sheet, "to": to}),
        );
        assert!(error.contains("has no sheet 3"), "{error}");
    }
    let error = refused(
        &mut doc,
        json!({"cmd": "move_drawing_sheet", "drawing": "D9", "sheet": 0, "to": 1}),
    );
    assert!(error.contains("there is no drawing"), "{error}");
    assert_eq!(doc.to_json(), file);
}
