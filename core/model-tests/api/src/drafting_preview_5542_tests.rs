// SPDX-License-Identifier: MIT
//! Live previews (mitcad#5542): the query `drafting_preview` gives what
//! the running command's next step would draw with the pointer, as the
//! view draws it, with the step's base point; the design stays as it was;
//! without a command on the space, or after anything else changed the
//! design, it previews nothing.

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

/// A design with one drawing, D1, whose model space has a line from 0,0
/// to 100,0.
fn drawing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [100, 0]}
        ]}),
    );
    doc
}

fn typed(doc: &mut Document<MockKernel>, text: &str) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "text", "text": text}}),
    )
}

fn preview_at(doc: &Document<MockKernel>, at: [f64; 2]) -> Value {
    query(
        doc,
        json!({"query": "drafting_preview", "drawing": "D1", "at": at,
               "window": [[-200, -200], [200, 200]], "pixel": 0.5}),
    )
}

#[test]
fn line_previews_its_segment_from_its_base_point() {
    let mut doc = drawing();
    typed(&mut doc, "line");
    typed(&mut doc, "0,50");
    let revision = doc.revision();
    let r = preview_at(&doc, [80.0, 50.0]);
    assert_eq!(doc.revision(), revision, "the design stays");
    assert_eq!(r["drawing"], "D1", "{r}");
    assert_eq!(r["command"], "line", "{r}");
    assert_eq!(r["ask"], "point", "{r}");
    assert_eq!(r["base"], json!([0.0, 50.0]), "{r}");
    assert_eq!(r["previewed"], true, "{r}");
    assert_eq!(r["added"].as_array().unwrap().len(), 1, "{r}");
    assert!(r["changed"].as_array().unwrap().is_empty(), "{r}");
    assert!(r["removed"].as_array().unwrap().is_empty(), "{r}");
    let lines = r["draw"]["lines"].as_array().expect("the segment drawn");
    let flat: Vec<f64> = lines[0]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    assert_eq!(flat, [0.0, 50.0, 80.0, 50.0], "{r}");
    assert_eq!(r["hide"], json!({}), "{r}");
    assert_eq!(r["drawn"], 1, "{r}");
    assert_eq!(r["more"], false, "{r}");
    // The command goes on as before.
    typed(&mut doc, "80,50");
    let r = query(
        &doc,
        json!({"query": "drafting_query", "drawing": "D1", "window": [[-200, -200], [200, 200]]}),
    );
    assert_eq!(r["entities"].as_array().unwrap().len(), 2, "{r}");
}

#[test]
fn move_previews_the_line_moved_and_hides_it_where_it_is() {
    let mut doc = drawing();
    let all = query(
        &doc,
        json!({"query": "drafting_query", "drawing": "D1", "window": [[-200, -200], [200, 200]]}),
    );
    let handle = all["entities"][0]["handle"].clone();
    typed(&mut doc, "move");
    command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "selection", "handles": [handle]}}),
    );
    typed(&mut doc, "0,0");
    let r = preview_at(&doc, [0.0, 20.0]);
    assert_eq!(r["changed"], json!([handle]), "{r}");
    assert!(r["draw"]["lines"].as_array().is_some(), "{r}");
    assert!(r["hide"]["lines"].as_array().is_some(), "{r}");
    assert_eq!(r["drawn"], 2, "{r}");
}

#[test]
fn nothing_is_previewed_without_a_command_on_the_space() {
    let mut doc = drawing();
    let r = preview_at(&doc, [10.0, 10.0]);
    assert_eq!(r["command"], Value::Null, "{r}");
    assert_eq!(r["previewed"], false, "{r}");
    assert_eq!(r["draw"], json!({}), "{r}");
    typed(&mut doc, "circle");
    typed(&mut doc, "0,0");
    let r = preview_at(&doc, [5.0, 0.0]);
    assert_eq!(r["previewed"], true, "{r}");
    assert_eq!(r["base"], json!([0.0, 0.0]), "{r}");
    // Anything else that changed the design ends the command at its next
    // input: nothing is previewed until then.
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 10], "end": [100, 10]}
        ]}),
    );
    let r = preview_at(&doc, [5.0, 0.0]);
    assert_eq!(r["previewed"], false, "{r}");
    // A bad pixel is refused.
    let refused = doc.query(
        &json!({"query": "drafting_preview", "drawing": "D1", "at": [5, 0],
                "window": [[0, 0], [1, 1]], "pixel": 0})
        .to_string(),
    );
    assert!(refused.is_err());
}
