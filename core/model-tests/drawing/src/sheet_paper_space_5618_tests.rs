// SPDX-License-Identifier: MIT
//! A sheet's rectangle and its styled texts kept with the sheet's own
//! items in its paper space (mitcad#5618), on the mock kernel.
//!
//! A rectangle drawn on a sheet (mitcad#5357) stays one rectangle, its four
//! sides tied, through a save and a reopen, and is edited by its corners
//! after it; a text in Bold, Italic and Underline (mitcad#5430) keeps its
//! style. A design saved before the sheets' items moved into the paper
//! space (its sheet's `sketch` listing the rectangle's sides, tied) opens
//! with the tie kept.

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

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": 0}),
    )["sheets"][0]["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved, "read back as written");
    loaded
}

fn ids_of(result: &Value) -> Vec<u64> {
    result["annotations"]
        .as_array()
        .unwrap_or_else(|| panic!("{result}"))
        .iter()
        .map(|v| v.as_u64().unwrap())
        .collect()
}

/// Each side names the rectangle `of`, thick and dashed, from `from` to
/// `to`.
fn assert_side(doc: &Document<MockKernel>, id: u64, of: u64, from: [f64; 2], to: [f64; 2]) {
    let entry = annotation(doc, id);
    assert_eq!(entry["rectangle"], of, "{entry}");
    assert_eq!(entry["width"], "thick", "{entry}");
    assert_eq!(entry["pattern"], "dashed", "{entry}");
    assert_eq!(entry["from"], json!(from), "{entry}");
    assert_eq!(entry["to"], json!(to), "{entry}");
}

#[test]
fn a_sheets_rectangle_and_styled_text_survive_a_save_and_a_reopen() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let result = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "rectangle", "points": [[20, 30], [60, 50]], "width": "thick",
               "pattern": "dashed"}),
    );
    let ids = ids_of(&result);
    assert_eq!(ids.len(), 4, "{result}");
    let text = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0, "type": "text",
               "text": "GENERAL NOTES", "at": [20, 240],
               "style": {"bold": true, "italic": true, "underline": true}}),
    )["annotation"]
        .as_u64()
        .unwrap();

    let mut doc = reopened(&doc);
    assert_side(&doc, ids[0], ids[0], [20.0, 30.0], [60.0, 30.0]);
    assert_side(&doc, ids[2], ids[0], [60.0, 50.0], [20.0, 50.0]);
    assert_eq!(
        annotation(&doc, text)["style"],
        json!({"bold": true, "italic": true, "underline": true})
    );

    // Still one rectangle: its corners set on its third side redraw all
    // four, and so after another save and reopen.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": ids[2],
               "rectangle": [[20, 30], [80, 70]]}),
    );
    let doc = reopened(&doc);
    assert_side(&doc, ids[1], ids[0], [80.0, 30.0], [80.0, 70.0]);
    assert_side(&doc, ids[3], ids[0], [20.0, 70.0], [20.0, 30.0]);
}

#[test]
fn a_rectangle_saved_in_the_sheets_own_list_opens_tied() {
    // A design as written before the sheets' items moved into the paper
    // space: the rectangle's four sides in its sheet's `sketch`, tied to
    // the first.
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let text = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0, "type": "text",
               "text": "GENERAL NOTES", "at": [20, 240],
               "style": {"bold": true, "underline": true}}),
    )["annotation"]
        .as_u64()
        .unwrap();
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let corners = [[20.0, 30.0], [60.0, 30.0], [60.0, 50.0], [20.0, 50.0]];
    let sides: Vec<Value> = (0..4)
        .map(|k| {
            json!({"type": "line", "id": 101 + k, "from": corners[k],
                   "to": corners[(k + 1) % 4], "width": "thick", "pattern": "dashed",
                   "rectangle": 101})
        })
        .collect();
    file["drawings"][0]["sheets"][0]["sketch"] = Value::Array(sides);

    let mut doc = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    for k in 0..4u64 {
        let i = k as usize;
        assert_side(&doc, 101 + k, 101, corners[i], corners[(i + 1) % 4]);
    }
    assert_eq!(
        annotation(&doc, text)["style"],
        json!({"bold": true, "underline": true})
    );
    // Kept in the paper space from now on, and edited as one.
    let doc2 = reopened(&doc);
    assert_side(&doc2, 103, 101, [60.0, 50.0], [20.0, 50.0]);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 101,
               "rectangle": [[10, 10], [40, 30]]}),
    );
    let doc = reopened(&doc);
    assert_side(&doc, 102, 101, [40.0, 10.0], [40.0, 30.0]);
    assert_side(&doc, 104, 101, [10.0, 30.0], [10.0, 10.0]);
}
