// SPDX-License-Identifier: MIT
//! A model space viewport's Display Locked in `drafting_view` (mitcad#5826):
//! its `viewport` answer carries `locked`, false for a new view, true once
//! its frame `VIEWPORT` has Display Locked in its Properties, false again
//! when it is cleared; another view on the sheet keeps its own.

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

/// D1 of one A3 sheet, a rectangle 200 by 100 in its model space and two
/// model space views of it at 1:10: their `drafting_add_viewport` answers.
fn two_views(doc: &mut Document<MockKernel>) -> (Value, Value) {
    command(doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [200, 0]},
            {"type": "LINE", "start": [200, 0], "end": [200, 100]},
            {"type": "LINE", "start": [200, 100], "end": [0, 100]},
            {"type": "LINE", "start": [0, 100], "end": [0, 0]}
        ]}),
    );
    let first = command(
        doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[0, 0], [200, 100]], "place": [100, 80], "scale": 0.1}),
    );
    let second = command(
        doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[0, 0], [100, 50]], "place": [250, 200], "scale": 0.1}),
    );
    (first, second)
}

/// The view's `viewport` in `drafting_view`'s answer.
fn viewport(doc: &Document<MockKernel>, view: &Value) -> Value {
    query(
        doc,
        json!({"query": "drafting_view", "drawing": "D1", "sheet": 0,
               "view": view, "pixel": 1}),
    )["viewport"]
        .clone()
}

fn set_locked(doc: &mut Document<MockKernel>, handle: &Value, value: &str) {
    command(
        doc,
        json!({"cmd": "drafting_set_properties", "drawing": "D1", "sheet": 0,
               "handles": [handle], "geometry": {"display_locked": value}}),
    );
}

#[test]
fn a_view_s_answer_says_whether_its_frame_has_display_locked() {
    let mut doc = Document::new(MockKernel::default());
    let (first, second) = two_views(&mut doc);
    assert!(first["handle"].is_string(), "{first}");
    assert_eq!(viewport(&doc, &first["view"])["locked"], false);
    assert_eq!(viewport(&doc, &second["view"])["locked"], false);

    set_locked(&mut doc, &first["handle"], "Yes");
    let shown = viewport(&doc, &first["view"]);
    assert_eq!(shown["locked"], true, "{shown}");
    // The rest of it as before.
    assert_eq!(shown["place"], json!([100.0, 80.0]), "{shown}");
    // The other view's frame is not locked.
    assert_eq!(viewport(&doc, &second["view"])["locked"], false);
    // As the viewport commands answer it.
    let moved = command(
        &mut doc,
        json!({"cmd": "drafting_edit_viewport", "drawing": "D1",
               "view": first["view"], "place": [110, 90]}),
    );
    assert_eq!(moved["locked"], true, "{moved}");
    assert_eq!(viewport(&doc, &first["view"])["locked"], true);

    set_locked(&mut doc, &first["handle"], "No");
    assert_eq!(viewport(&doc, &first["view"])["locked"], false);
}

#[test]
fn a_view_s_lock_follows_undo_and_redo() {
    let mut doc = Document::new(MockKernel::default());
    let (first, _) = two_views(&mut doc);
    set_locked(&mut doc, &first["handle"], "Yes");
    assert_eq!(viewport(&doc, &first["view"])["locked"], true);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(viewport(&doc, &first["view"])["locked"], false);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(viewport(&doc, &first["view"])["locked"], true);
}

#[test]
fn the_space_s_own_answers_have_no_viewport() {
    let mut doc = Document::new(MockKernel::default());
    two_views(&mut doc);
    let model = query(
        &doc,
        json!({"query": "drafting_view", "drawing": "D1",
               "window": [[0, 0], [200, 100]], "pixel": 1}),
    );
    assert!(model.get("viewport").is_none(), "{model}");
    let paper = query(
        &doc,
        json!({"query": "drafting_view", "drawing": "D1", "sheet": 0,
               "window": [[0, 0], [420, 297]], "pixel": 1}),
    );
    assert!(paper.get("viewport").is_none(), "{paper}");
}
