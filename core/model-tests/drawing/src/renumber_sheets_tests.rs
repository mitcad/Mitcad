// SPDX-License-Identifier: MIT
//! Default sheet names numbered again in the sheets' order (mitcad#3650,
//! GitHub mitcad/Mitcad#1246), on the case the reporter shows: numbered
//! sheets dragged out of order, then Renumber Sheets. `Sheet<n>` names
//! take their sheets' places, custom names stay and their places count;
//! the sheets keep their order and contents; one undo step, none when
//! every name already matches; saved and read again; the PDF's pages keep
//! the order.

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

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// Each sheet's name with the ids of its views and the texts of its notes,
/// in the drawing's order, as the design file keeps them.
fn sheets(doc: &Document<MockKernel>) -> Vec<(String, Vec<u64>, Vec<String>)> {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["drawings"][0]["sheets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            let ids = |key: &str, field: &str| -> Vec<Value> {
                s[key]
                    .as_array()
                    .map(|list| list.iter().map(|v| v[field].clone()).collect())
                    .unwrap_or_default()
            };
            (
                s["name"].as_str().unwrap().to_owned(),
                ids("views", "id")
                    .iter()
                    .map(|v| v.as_u64().unwrap())
                    .collect(),
                ids("notes", "text")
                    .iter()
                    .map(|v| v.as_str().unwrap().to_owned())
                    .collect(),
            )
        })
        .collect()
}

fn names(doc: &Document<MockKernel>) -> Vec<String> {
    sheets(doc).into_iter().map(|(name, _, _)| name).collect()
}

/// The sheets as the `drawing` query lists them: the tabs and the Drawings
/// card's sheet rows.
fn listed(doc: &Document<MockKernel>) -> Vec<String> {
    let answer = query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "geometry": false}),
    );
    answer["sheets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap().to_owned())
        .collect()
}

/// A 40 x 30 x 20 block and a drawing of three sheets, each with a base
/// view and a text note of its own (ALPHA, BRAVO, CHARLIE).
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
fn pdf_order(doc: &mut Document<MockKernel>, name: &str) -> Vec<usize> {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let pdf = dir.join("sheets.pdf");
    command(
        doc,
        json!({"cmd": "export_drawing", "path": pdf.to_string_lossy(), "drawing": "D1"}),
    );
    let bytes = String::from_utf8_lossy(&std::fs::read(&pdf).unwrap()).into_owned();
    std::fs::remove_dir_all(&dir).ok();
    ["ALPHA", "BRAVO", "CHARLIE"]
        .iter()
        .map(|text| {
            bytes
                .find(&format!("({text}) Tj"))
                .unwrap_or_else(|| panic!("{text} is not in the PDF"))
        })
        .collect()
}

#[test]
fn the_third_sheet_dragged_first_is_renumbered_sheet1() {
    let mut doc = three_sheets();
    // The third tab dragged to the first place.
    command(
        &mut doc,
        json!({"cmd": "move_drawing_sheet", "drawing": "D1", "sheet": 2, "to": 0}),
    );
    let moved = sheets(&doc);
    assert_eq!(names(&doc), ["Sheet3", "Sheet1", "Sheet2"]);
    let pdf_before = pdf_order(&mut doc, "renumber-before");
    let file_before = doc.to_json();

    let result = command(
        &mut doc,
        json!({"cmd": "renumber_drawing_sheets", "drawing": "D1"}),
    );
    assert_eq!(result["drawing"], "D1");
    assert_eq!(result["renamed"], 3);
    assert_eq!(undo_label(&doc), "Renumber Sheets of Drawing1");
    let renumbered = sheets(&doc);
    assert_eq!(names(&doc), ["Sheet1", "Sheet2", "Sheet3"]);
    assert_eq!(listed(&doc), ["Sheet1", "Sheet2", "Sheet3"]);
    // Only the names changed: the order, the views and the notes stay.
    for (after, before) in renumbered.iter().zip(&moved) {
        assert_eq!((&after.1, &after.2), (&before.1, &before.2));
    }
    assert_eq!(renumbered[0].2, ["CHARLIE"]);
    // The PDF's pages in the same order as before.
    let pdf_after = pdf_order(&mut doc, "renumber-after");
    let order = |at: &[usize]| {
        let mut i: Vec<usize> = (0..at.len()).collect();
        i.sort_by_key(|k| at[*k]);
        i
    };
    assert_eq!(order(&pdf_after), order(&pdf_before));

    // One undo step, and redo.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), file_before);
    assert_eq!(names(&doc), ["Sheet3", "Sheet1", "Sheet2"]);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(sheets(&doc), renumbered);
    assert_eq!(undo_label(&doc), "Renumber Sheets of Drawing1");

    // Saved and read again.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(sheets(&loaded), renumbered);
}

#[test]
fn custom_names_stay_and_their_places_count() {
    let mut doc = three_sheets();
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "sheet": 0, "name": "Assembly"}),
    );
    // Assembly, Sheet2, Sheet3, Sheet4: the last moved to the second place.
    command(
        &mut doc,
        json!({"cmd": "move_drawing_sheet", "drawing": "D1", "sheet": 3, "to": 1}),
    );
    assert_eq!(names(&doc), ["Assembly", "Sheet4", "Sheet2", "Sheet3"]);
    let result = command(
        &mut doc,
        json!({"cmd": "renumber_drawing_sheets", "drawing": "D1"}),
    );
    assert_eq!(result["renamed"], 3);
    assert_eq!(names(&doc), ["Assembly", "Sheet2", "Sheet3", "Sheet4"]);
    // A custom name between default ones keeps its place's number free.
    command(
        &mut doc,
        json!({"cmd": "move_drawing_sheet", "drawing": "D1", "sheet": 0, "to": 2}),
    );
    command(
        &mut doc,
        json!({"cmd": "renumber_drawing_sheets", "drawing": "D1"}),
    );
    assert_eq!(names(&doc), ["Sheet1", "Sheet2", "Assembly", "Sheet4"]);
}

#[test]
fn an_already_numbered_drawing_is_no_change_and_no_step() {
    let mut doc = three_sheets();
    let label = undo_label(&doc);
    let file = doc.to_json();
    let result = command(
        &mut doc,
        json!({"cmd": "renumber_drawing_sheets", "drawing": "D1"}),
    );
    assert_eq!(result["renamed"], 0);
    assert_eq!(undo_label(&doc), label);
    assert_eq!(doc.to_json(), file);
    let error = doc
        .command(&json!({"cmd": "renumber_drawing_sheets", "drawing": "D9"}).to_string())
        .unwrap_err()
        .to_string();
    assert!(error.contains("there is no drawing"), "{error}");
}
