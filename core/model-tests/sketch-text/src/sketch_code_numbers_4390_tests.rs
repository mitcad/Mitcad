// SPDX-License-Identifier: MIT
//! A QR code's module size and corner as parameters from the start
//! (mitcad#4390, follow-up of mitcad#4328): `sketch.add_code` takes a
//! parameter's name or an expression in `module` and in each of `at`'s
//! coordinates, as `sketch.edit_code` does; the code keeps them, the
//! `sketch` query tells them (so Edit QR Code shows them again), a changed
//! parameter resizes and moves the code, and the design file keeps them.
//! Plain numbers stay the code's own, as before.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const TOL: f64 = 1e-6;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn rejected(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|r| panic!("{command} must fail, got {r}"))
        .unwrap_err()
        .to_string()
}

fn code_of(doc: &Document<MockKernel>) -> Value {
    let s: Value = serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap();
    s["texts"][0].clone()
}

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("{value} is not a number"))
}

/// The lower left and upper right corners of the code's laid out modules
/// in Sketch1 as it last evaluated.
fn outline_box(doc: &Document<MockKernel>) -> ([f64; 2], [f64; 2]) {
    let output = doc
        .sketch_output("F1".parse().unwrap())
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
    assert!(low[0].is_finite(), "the code has no outlines");
    (low, high)
}

/// The modules across the code of "MC" at level M.
fn modules_across() -> f64 {
    let level = mitcad_model::sketch::SketchCode {
        kind: mitcad_model::sketch::CodeKind::Qr,
        ecc: mitcad_model::sketch::CodeEcc::M,
    };
    mitcad_model::sketch::code::modules("MC", &level).unwrap().0 as f64
}

/// Sketch1 with the user parameters `QrM` 0.5 mm and `QrX` -15 mm and a
/// QR code "MC" whose module size is `QrM` and whose corner is `QrX` and
/// `QrX + 3 mm`, as the QR Code tool sends them.
fn formula_code() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "QrM", "expression": "0.5 mm"}),
    );
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "QrX", "expression": "-15 mm"}),
    );
    let made = command(
        &mut d,
        json!({"cmd": "sketch.add_code", "sketch": "F1", "text": "MC",
               "module": "QrM", "at": ["QrX", "QrX + 3 mm"], "ecc": "M"}),
    );
    assert_eq!(made["texts"], json!(["t1"]), "{made}");
    d
}

#[test]
fn a_code_follows_the_parameters_of_its_module_size_and_corner() {
    let mut d = formula_code();
    let t = code_of(&d);
    assert!((number(&t["height"]) - 0.5).abs() < TOL, "{t}");
    assert!((number(&t["at"][0]) + 15.0).abs() < TOL, "{t}");
    assert!((number(&t["at"][1]) + 12.0).abs() < TOL, "{t}");
    // What Edit QR Code shows: the parameter's name, the sketch's own
    // expression.
    assert_eq!(t["numbers"]["height"]["parameter"], "QrM", "{t}");
    assert_eq!(t["numbers"]["height"]["own"], false, "{t}");
    assert_eq!(t["numbers"]["x"]["parameter"], "QrX", "{t}");
    assert_eq!(t["numbers"]["x"]["own"], false, "{t}");
    assert_eq!(t["numbers"]["y"]["expression"], "QrX + 3 mm", "{t}");
    assert_eq!(t["numbers"]["y"]["own"], true, "{t}");
    // The modules from the corner, each 0.5 mm.
    let across = modules_across();
    let (low, high) = outline_box(&d);
    for (i, corner) in [-15.0, -12.0].into_iter().enumerate() {
        assert!((low[i] - corner).abs() < TOL, "{low:?}");
        assert!((high[i] - (corner + across * 0.5)).abs() < TOL, "{high:?}");
    }

    // Changed parameters resize and move the code.
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "QrM", "expression": "1 mm"}),
    );
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "QrX", "expression": "-20 mm"}),
    );
    let t = code_of(&d);
    assert!((number(&t["height"]) - 1.0).abs() < TOL, "{t}");
    assert!((number(&t["at"][0]) + 20.0).abs() < TOL, "{t}");
    assert!((number(&t["at"][1]) + 17.0).abs() < TOL, "{t}");
    let (low, high) = outline_box(&d);
    for (i, corner) in [-20.0, -17.0].into_iter().enumerate() {
        assert!((low[i] - corner).abs() < TOL, "{low:?}");
        assert!((high[i] - (corner + across)).abs() < TOL, "{high:?}");
    }

    // Edit QR Code as mitcad#4328 made it: a number typed over the module
    // size replaces its parameter; the corner keeps following.
    command(
        &mut d,
        json!({"cmd": "sketch.edit_code", "sketch": "F1", "id": "t1", "module": 0.8}),
    );
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "QrM", "expression": "2 mm"}),
    );
    let t = code_of(&d);
    assert!((number(&t["height"]) - 0.8).abs() < TOL, "{t}");
    assert!(t["numbers"].get("height").is_none(), "{t}");
    assert_eq!(t["numbers"]["x"]["parameter"], "QrX", "{t}");
}

#[test]
fn a_module_size_of_no_size_is_refused_in_words() {
    let mut d = formula_code();
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.add_code", "sketch": "F1", "text": "MC",
               "module": "QrM - 1 mm"}),
    );
    assert!(error.contains("greater than zero"), "{error}");
    // Nothing was added.
    let s: Value = serde_json::from_str(
        &d.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(s["texts"].as_array().unwrap().len(), 1, "{s}");
}

#[test]
fn plain_numbers_stay_the_codes_own() {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    // Numbers, as before; a plain number typed as text too.
    command(
        &mut d,
        json!({"cmd": "sketch.add_code", "sketch": "F1", "text": "MC",
               "module": "0.5 mm", "at": [10, "20 mm"]}),
    );
    let t = code_of(&d);
    assert!((number(&t["height"]) - 0.5).abs() < TOL, "{t}");
    assert!((number(&t["at"][0]) - 10.0).abs() < TOL, "{t}");
    assert!((number(&t["at"][1]) - 20.0).abs() < TOL, "{t}");
    assert!(t.get("numbers").is_none(), "{t}");
    let saved: Value = serde_json::from_str(&d.to_json()).unwrap();
    let sketch = saved["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == "F1")
        .unwrap();
    assert!(sketch.get("text_numbers").is_none(), "{sketch}");

    // Left out: 1 mm modules at the origin.
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "sketch.add_code", "sketch": "F1", "text": "MC"}),
    );
    let t = code_of(&d);
    assert!((number(&t["height"]) - 1.0).abs() < TOL, "{t}");
    assert!(number(&t["at"][0]).abs() < TOL, "{t}");
    assert!(number(&t["at"][1]).abs() < TOL, "{t}");
}

#[test]
fn the_design_file_keeps_the_formulas() {
    let d = formula_code();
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
        json!({"text": "t1", "of": "height", "value": "QrM"}),
        "{sketch}"
    );
    let mut back = Document::from_json(&file, MockKernel::default()).unwrap();
    back.recompute();
    command(
        &mut back,
        json!({"cmd": "set_parameter", "name": "QrX", "expression": "-10 mm"}),
    );
    let t = code_of(&back);
    assert!((number(&t["at"][0]) + 10.0).abs() < TOL, "{t}");
    assert!((number(&t["at"][1]) + 7.0).abs() < TOL, "{t}");
    assert_eq!(t["numbers"]["y"]["expression"], "QrX + 3 mm", "{t}");
}
