// SPDX-License-Identifier: MIT
//! The first command in a new drawing previews (mitcad#5592): while the
//! drawing has no 2D drafting yet, `drafting_preview` reads an empty one,
//! as the command line does, instead of answering "not previewed".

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

/// A design with one new drawing, D1, with nothing drawn in it yet.
fn new_drawing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

fn typed(doc: &mut Document<MockKernel>, text: &str) {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "text", "text": text}}),
    );
}

fn preview_at(doc: &Document<MockKernel>, at: [f64; 2]) -> Value {
    query(
        doc,
        json!({"query": "drafting_preview", "drawing": "D1", "at": at,
               "window": [[-200, -200], [200, 200]], "pixel": 0.5}),
    )
}

/// Starts `name` in the new drawing, gives its first point at 10,10 and
/// previews the next step at 40,30: one entity added and drawn.
fn first_command_previews(name: &str) {
    let mut doc = new_drawing();
    typed(&mut doc, name);
    typed(&mut doc, "10,10");
    let revision = doc.revision();
    let r = preview_at(&doc, [40.0, 30.0]);
    assert_eq!(doc.revision(), revision, "the design stays");
    assert_eq!(r["command"], name, "{r}");
    assert_eq!(r["previewed"], true, "{r}");
    assert_eq!(r["added"].as_array().unwrap().len(), 1, "{r}");
    assert!(r["changed"].as_array().unwrap().is_empty(), "{r}");
    assert!(r["removed"].as_array().unwrap().is_empty(), "{r}");
    assert_eq!(r["drawn"], 1, "{r}");
    assert_ne!(r["draw"], json!({}), "{r}");
}

#[test]
fn the_first_rectangle_in_a_new_drawing_previews() {
    first_command_previews("rectangle");
}

#[test]
fn the_first_line_in_a_new_drawing_previews() {
    first_command_previews("line");
}

#[test]
fn the_first_circle_in_a_new_drawing_previews() {
    first_command_previews("circle");
}
