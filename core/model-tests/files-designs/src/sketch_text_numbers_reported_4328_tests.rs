// SPDX-License-Identifier: MIT

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::FeatureUid;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const TOL: f64 = 1e-6;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn text_of(doc: &Document<MockKernel>, sketch: &str) -> Value {
    query(doc, json!({"query": "sketch", "uid": sketch}))["texts"][0].clone()
}

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("{value} is not a number"))
}

/// The lower left and upper right corners of the first text's laid out
/// outlines in sketch `uid` as it last evaluated.
fn outline_box(doc: &Document<MockKernel>, uid: u64) -> ([f64; 2], [f64; 2]) {
    let output = doc
        .sketch_output(FeatureUid(uid))
        .expect("the sketch evaluated");
    let mut low = [f64::INFINITY; 2];
    let mut high = [f64::NEG_INFINITY; 2];
    for contour in &output.texts[0].contours {
        for part in &contour.parts {
            let (a, b) = part.bounds();
            for i in 0..2 {
                low[i] = low[i].min(a[i]).min(b[i]);
                high[i] = high[i].max(a[i]).max(b[i]);
            }
        }
    }
    assert!(low[0].is_finite(), "the text has no outlines");
    (low, high)
}

/// A sketch with parameters `TextH` 4 mm and `PosX` 10 mm and a text `X`
/// whose height is `TextH` and whose anchor is `PosX` and `PosX / 2`.
fn formula_text() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "TextH", "expression": "4 mm"}),
    );
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "PosX", "expression": "10 mm"}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.add_text", "sketch": "F1", "text": "X",
               "at": ["PosX", "PosX / 2"], "height": "TextH"}),
    );
    d
}

#[test]
fn a_text_follows_the_parameters_of_its_height_and_place() {
    let mut d = formula_text();
    let t = text_of(&d, "F1");
    assert!((number(&t["height"]) - 4.0).abs() < TOL, "{t}");
    assert!((number(&t["at"][0]) - 10.0).abs() < TOL, "{t}");
    assert!((number(&t["at"][1]) - 5.0).abs() < TOL, "{t}");
    // The parameter a number follows: a name, or the sketch's own
    // expression.
    assert_eq!(t["numbers"]["height"]["parameter"], "TextH", "{t}");
    assert_eq!(t["numbers"]["height"]["own"], false);
    assert_eq!(t["numbers"]["x"]["parameter"], "PosX");
    assert_eq!(t["numbers"]["y"]["expression"], "PosX / 2");
    assert_eq!(t["numbers"]["y"]["own"], true);
    assert!(t["numbers"].get("angle").is_none(), "{t}");
    let (low, high) = outline_box(&d, 1);

    // A changed parameter lays the text out again: larger and moved.
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "TextH", "expression": "8 mm"}),
    );
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "PosX", "expression": "20 mm"}),
    );
    let t = text_of(&d, "F1");
    assert!((number(&t["height"]) - 8.0).abs() < TOL, "{t}");
    assert!((number(&t["at"][0]) - 20.0).abs() < TOL, "{t}");
    assert!((number(&t["at"][1]) - 10.0).abs() < TOL, "{t}");
    let (low2, high2) = outline_box(&d, 1);
    let width = high[0] - low[0];
    assert!(
        ((high2[0] - low2[0]) - 2.0 * width).abs() < 1e-6,
        "{low2:?} {high2:?}"
    );
    // The anchor moved by (10, 5): the outlines' corner by that and by
    // their doubled offset from the anchor.
    for i in 0..2 {
        let anchor = [10.0, 5.0][i];
        let moved = [20.0, 10.0][i];
        assert!(
            ((low2[i] - moved) - 2.0 * (low[i] - anchor)).abs() < 1e-6,
            "{low:?} {low2:?}"
        );
    }

    // Edit Text: the angle and the spacing too, the height a number again.
    command(
        &mut d,
        json!({"cmd": "sketch.edit_text", "sketch": "F1", "id": "t1",
               "height": "6 mm", "angle": "TextH * 5 deg / 1 mm", "spacing": "TextH / 1 mm"}),
    );
    let t = text_of(&d, "F1");
    assert!((number(&t["height"]) - 6.0).abs() < TOL, "{t}");
    assert!(t["numbers"].get("height").is_none(), "{t}");
    assert!(
        (number(&t["angle"]) - 40f64.to_radians()).abs() < TOL,
        "{t}"
    );
    assert!((number(&t["spacing"]) - 8.0).abs() < TOL, "{t}");
    assert_eq!(t["numbers"]["angle"]["expression"], "TextH * 5 deg / 1 mm");
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "TextH", "expression": "2 mm"}),
    );
    let t = text_of(&d, "F1");
    assert!(
        (number(&t["angle"]) - 10f64.to_radians()).abs() < TOL,
        "{t}"
    );
    assert!((number(&t["spacing"]) - 2.0).abs() < TOL, "{t}");
    assert!((number(&t["height"]) - 6.0).abs() < TOL, "{t}");

    // A height the text cannot have is refused in words; nothing changes.
    let error = d
        .command(
            &json!({"cmd": "sketch.edit_text", "sketch": "F1", "id": "t1",
                    "height": "TextH - 3 mm"})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("greater than zero"), "{error}");
}

#[test]
fn a_move_leaves_what_a_formula_places_and_a_number_replaces_it() {
    let mut d = formula_text();
    // The drag's and Move/Copy's command: x and y follow their formulas.
    command(
        &mut d,
        json!({"cmd": "sketch.move", "sketch": "F1", "texts": ["t1"], "by": [3, 4]}),
    );
    let t = text_of(&d, "F1");
    assert!((number(&t["at"][0]) - 10.0).abs() < TOL, "{t}");
    assert!((number(&t["at"][1]) - 5.0).abs() < TOL, "{t}");
    // A number typed into Position X replaces its formula; y keeps its own.
    command(
        &mut d,
        json!({"cmd": "sketch.edit_text", "sketch": "F1", "id": "t1", "at": [12, "PosX / 2"]}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.move", "sketch": "F1", "texts": ["t1"], "by": [3, 4]}),
    );
    let t = text_of(&d, "F1");
    assert!((number(&t["at"][0]) - 15.0).abs() < TOL, "{t}");
    assert!((number(&t["at"][1]) - 5.0).abs() < TOL, "{t}");
    assert!(t["numbers"].get("x").is_none(), "{t}");
    assert_eq!(t["numbers"]["y"]["expression"], "PosX / 2");
}

#[test]
fn the_design_file_keeps_the_formulas() {
    let d = formula_text();
    let file = d.to_json();
    let saved: Value = serde_json::from_str(&file).unwrap();
    let sketch = saved["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == "F1")
        .unwrap();
    assert_eq!(
        sketch["text_numbers"][0],
        json!({"text": "t1", "of": "height", "value": "TextH"}),
        "{sketch}"
    );
    let mut back = Document::from_json(&file, MockKernel::default()).unwrap();
    back.recompute();
    command(
        &mut back,
        json!({"cmd": "set_parameter", "name": "PosX", "expression": "30 mm"}),
    );
    let t = text_of(&back, "F1");
    assert!((number(&t["at"][0]) - 30.0).abs() < TOL, "{t}");
    assert!((number(&t["at"][1]) - 15.0).abs() < TOL, "{t}");
    assert_eq!(t["numbers"]["y"]["expression"], "PosX / 2", "{t}");
}
