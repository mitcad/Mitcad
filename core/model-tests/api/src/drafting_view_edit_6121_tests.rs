// SPDX-License-Identifier: MIT
//! A sheet's model space viewports in `drafting_view` while a block is
//! edited in place in the sheet's paper space (mitcad#6121): their tiles
//! come again, drawn faded as the rest of the paper space is, and as they
//! were once the edit is closed or undone; another sheet's viewport and
//! the model space's own view stay as they are.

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
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// The opacities the answer's pens have (null: opaque), one a pen.
fn alphas(answer: &Value) -> Vec<Value> {
    answer["tiles"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|t| t["groups"].as_array().unwrap().iter())
        .map(|g| g["alpha"].clone())
        .collect()
}

/// D1's viewport `view` on `sheet`, the tiles of `known` held.
fn viewport(doc: &Document<MockKernel>, sheet: usize, view: &Value, known: &Value) -> Value {
    query(
        doc,
        json!({"query": "drafting_view", "drawing": "D1", "sheet": sheet,
               "view": view, "pixel": 0.1, "known": known}),
    )
}

#[test]
fn a_sheets_viewports_fade_while_a_block_is_edited_in_place_on_it() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
    );
    // The block Door of a line, and a line in the model space.
    let made = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [40, 0]},
            {"type": "LINE", "start": [0, 50], "end": [100, 50]}
        ]}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_define_block", "drawing": "D1", "name": "Door",
               "base": [0, 0], "handles": [made["handles"][0]], "originals": "delete"}),
    );
    // A viewport of the model space on each sheet, and Door on the first.
    let mut views = Vec::new();
    for sheet in 0..2 {
        let added = command(
            &mut doc,
            json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": sheet,
                   "window": [[0, 0], [100, 100]], "place": [100, 100], "scale": 1}),
        );
        views.push(added["view"].clone());
    }
    let door = command(
        &mut doc,
        json!({"cmd": "drafting_insert_block", "drawing": "D1", "sheet": 0,
               "block": "Door", "at": [250, 100]}),
    )["handle"]
        .clone();
    let none = json!([]);
    let opaque = [Value::Null];
    let before = viewport(&doc, 0, &views[0], &none);
    assert_eq!(alphas(&before), opaque, "{before}");
    let held = before["chunks"].clone();

    command(
        &mut doc,
        json!({"cmd": "drafting_edit_block", "drawing": "D1", "sheet": 0,
               "reference": door}),
    );
    // The style says that the tiles held are to be asked for again.
    let changed = viewport(&doc, 0, &views[0], &held);
    assert_ne!(changed["style"], before["style"]);
    let during = viewport(&doc, 0, &views[0], &none);
    assert_eq!(alphas(&during), [json!(128)], "{during}");
    let other = viewport(&doc, 1, &views[1], &none);
    assert_eq!(alphas(&other), opaque, "another sheet's viewport: {other}");
    let model = query(
        &doc,
        json!({"query": "drafting_view", "drawing": "D1",
               "window": [[0, 0], [100, 100]], "pixel": 0.1}),
    );
    assert_eq!(alphas(&model), opaque, "the model space's view: {model}");

    // Closed, and the closing undone: as before, and faded again.
    command(
        &mut doc,
        json!({"cmd": "drafting_close_block", "drawing": "D1", "save": false}),
    );
    assert_eq!(alphas(&viewport(&doc, 0, &views[0], &none)), opaque);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(alphas(&viewport(&doc, 0, &views[0], &none)), [json!(128)]);
}
