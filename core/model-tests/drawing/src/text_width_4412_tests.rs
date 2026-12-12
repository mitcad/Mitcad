// SPDX-License-Identifier: MIT
//! Each text of a drawing's sheet carries its `width` as the layout
//! measures it (mitcad#4412): the application paints the text that wide,
//! so that a dimension's value ends where the PDF's does and its tolerance
//! stack, laid out 0.6 mm after it, stays clear of its last digit.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use mitcad_model_drawing::sheet::text_width;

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

#[test]
fn every_text_on_the_sheet_carries_the_layouts_width() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let sheet = query(&doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone();
    let texts: Vec<Value> = sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter(|i| i.get("text").is_some())
        .collect();
    assert!(!texts.is_empty(), "the title block writes texts: {sheet}");
    for item in &texts {
        let text = item["text"].as_str().unwrap();
        let height = item["height"].as_f64().unwrap();
        let width = item["width"]
            .as_f64()
            .unwrap_or_else(|| panic!("a width: {item}"));
        assert!(
            (width - text_width(text, height)).abs() < 1e-9,
            "{text}: {width} against {}",
            text_width(text, height)
        );
    }
}

#[test]
fn the_width_is_helveticas_advance_at_the_texts_height() {
    // `38,7` at 3.5 mm: 3 x 556 + 278 per 1000 em, an em of 3.5 / 0.718
    // mm (the figure the application's test paints against).
    let expected = (3.0 * 556.0 + 278.0) / 1000.0 * 3.5 / 0.718;
    assert!((text_width("38,7", 3.5) - expected).abs() < 1e-12);
}
