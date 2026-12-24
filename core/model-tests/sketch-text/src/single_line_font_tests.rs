// SPDX-License-Identifier: MIT
//! Sketch text in the bundled single-line font (Relief SingleLine CAD), on
//! the mock kernel, which does not have it: its own letters, not a
//! substitute's; strokes that bound no profile beside a rectangle that
//! does; a ring that bounds one; its height, its kerning and the design
//! opened again.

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

fn sketch(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

/// A sketch with a rectangle well below a text in the font.
fn with_text(words: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for step in [
        json!({"cmd": "sketch.create"}),
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, -30], "width": 50,
               "height": 10}),
        json!({"cmd": "sketch.add_text", "sketch": "F1", "text": words, "at": [0, 0],
               "height": 10, "font": "Relief SingleLine CAD"}),
    ] {
        command(&mut doc, step);
    }
    doc
}

fn areas(s: &Value) -> Vec<f64> {
    s["regions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["area"].as_f64().unwrap())
        .collect()
}

#[test]
fn its_strokes_bound_no_profile() {
    let doc = with_text("MITL 17");
    let s = sketch(&doc);
    let text = &s["texts"][0];
    assert_eq!(text["family"], "Relief SingleLine CAD", "{text}");
    assert_eq!(text["fallback"], false);
    assert!(text.get("font_file").is_none());
    // The rectangle alone is a profile: no letter is closed across.
    let areas = areas(&s);
    assert_eq!(areas.len(), 1, "{areas:?}");
    assert!((areas[0] - 500.0).abs() < 1e-6, "{areas:?}");
    // Nothing to warn of: it is not a missing font.
    let timeline: Value =
        serde_json::from_str(&doc.query(r#"{"query": "timeline"}"#).unwrap()).unwrap();
    let feature = &timeline["features"][0];
    assert!(feature["error"].is_null(), "{feature}");
    assert!(
        feature["warnings"]
            .as_array()
            .is_none_or(|warnings| warnings.is_empty()),
        "{feature}"
    );
    // The same opened again.
    let mut again = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    again.recompute();
    assert_eq!(sketch(&again)["texts"][0]["outline"], text["outline"]);
}

#[test]
fn its_strokes_are_drawn_and_exploded_once() {
    let mut doc = with_text("LT");
    let s = sketch(&doc);
    let pieces = |c: &Value| c["curves"].as_array().unwrap().len();
    // An L down and along; a T's bar and stem, each a line of its own.
    let outline = s["texts"][0]["outline"].as_array().unwrap().clone();
    let runs: Vec<usize> = outline.iter().map(pieces).collect();
    assert_eq!(runs.iter().sum::<usize>(), 4, "{outline:?}");
    assert_eq!(runs.len(), 3, "{outline:?}");
    let mut names: Vec<&str> = outline.iter().map(|c| c["id"].as_str().unwrap()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 3, "{outline:?}");
    let exploded = command(
        &mut doc,
        json!({"cmd": "sketch.explode_text", "sketch": "F1", "text": s["texts"][0]["id"]}),
    );
    assert_eq!(exploded["made"].as_array().unwrap().len(), 4, "{exploded}");
    assert_eq!(areas(&sketch(&doc)).len(), 1);
}

#[test]
fn a_ring_of_it_bounds_a_profile() {
    let s = sketch(&with_text("o"));
    let areas = areas(&s);
    assert_eq!(areas.len(), 2, "{areas:?}");
    let ring = areas.iter().copied().fold(f64::MAX, f64::min);
    // 4.1 x 5.6 mm, round.
    assert!(ring > 14.0 && ring < 23.0, "{areas:?}");
}

#[test]
fn its_height_and_kerning_follow_the_text() {
    let mut doc = with_text("LT");
    let id = sketch(&doc)["texts"][0]["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "sketch.edit_text", "sketch": "F1", "id": id, "no_kerning": true}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.edit_text", "sketch": "F1", "id": id, "height": 20}),
    );
    let s = sketch(&doc);
    let top = s["texts"][0]["outline"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|c| c["curves"].as_array().unwrap().clone())
        .flat_map(|c| {
            let control = c["control"].as_array().cloned().unwrap_or_default();
            [c["start"].clone(), c["end"].clone()]
                .into_iter()
                .chain(control)
                .filter_map(|p| p[1].as_f64())
                .collect::<Vec<_>>()
        })
        .fold(f64::MIN, f64::max);
    // A capital is 0.68 of the font's size high.
    assert!((top - 13.6).abs() < 0.05, "{top}");
}
