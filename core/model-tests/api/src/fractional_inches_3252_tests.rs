// SPDX-License-Identifier: MIT
//! Fractional inches (mitcad#3252, GitHub mitcad/Mitcad#920): a sketch
//! dimension takes mixed numbers and feet and fractional inches, also
//! inside formulas, and keeps the formula as typed; the design's display
//! of lengths (`set_length_display`) is saved with it and changes no
//! value, no expression and not the design's unit. The application's
//! texts (`122 1/2"`, `10' 2 1/2"`) are checked by the unit test
//! `app/tests/length_units.cpp`.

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

/// The parameter `name` as the `parameters` query gives it.
fn parameter(doc: &Document<MockKernel>, name: &str) -> Value {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .cloned()
        .unwrap_or_else(|| panic!("no parameter {name}"))
}

/// Parameter `name`'s value, to 1e-9 mm, in inches.
#[track_caller]
fn assert_inches(doc: &Document<MockKernel>, name: &str, inches: f64) {
    let p = parameter(doc, name);
    let value = p["value"].as_f64().unwrap();
    assert!(
        (value - inches * 25.4).abs() < 1e-9,
        "{name}: {value} mm, not {inches} in: {p}"
    );
}

/// The `document` query's display of lengths.
fn display(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["units"]["length_display"].clone()
}

/// An inch design with a circle whose diameter dimension is `d1`; its
/// dimension's id.
fn inch_design_with_a_dimension() -> (Document<MockKernel>, String) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "set_units", "length": "in"}));
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let circle = command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 25.4}),
    );
    let dimension = circle["dimensions"][0].as_str().unwrap().to_owned();
    (doc, dimension)
}

fn set_dimension(doc: &mut Document<MockKernel>, dimension: &str, value: &str) {
    command(
        doc,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": dimension,
               "value": value}),
    );
}

#[test]
fn a_dimension_takes_fractional_inches() {
    let (mut doc, dimension) = inch_design_with_a_dimension();
    // The reported values and formulas, as the application sends what is
    // typed.
    for (typed, inches) in [
        ("1 5/8\"", 1.625),
        ("10' 2 1/2\"", 122.5),
        ("1 5/8 - 7/8", 0.75),
        ("(1 1/2)/2", 0.75),
        ("5/8\"", 0.625),
        ("1 5/8", 1.625),
        ("1 5/8 in", 1.625),
        ("3' 1/2\"", 36.5),
    ] {
        set_dimension(&mut doc, &dimension, typed);
        assert_inches(&doc, "d1", inches);
        let expression = parameter(&doc, "d1")["expression"].clone();
        assert!(
            expression.as_str().unwrap().contains(typed),
            "{typed}: {expression}"
        );
    }
    // The value fields' preview reads them the same.
    let preview = query(
        &doc,
        json!({"query": "evaluate", "expression": "1 5/8 - 7/8"}),
    );
    assert!((preview["value"].as_f64().unwrap() - 19.05).abs() < 1e-9);
    assert_eq!(preview["text"], "0.75 in");
    // A hyphen subtracts; decimals and ordinary division keep their
    // meaning.
    for (typed, inches) in [
        ("1-5/8", 0.375),
        ("1.625", 1.625),
        ("13/8", 1.625),
        ("3' 6.5\"", 42.5),
    ] {
        set_dimension(&mut doc, &dimension, typed);
        assert_inches(&doc, "d1", inches);
    }
}

#[test]
fn a_fractional_formula_recalculates_from_its_text() {
    let (mut doc, dimension) = inch_design_with_a_dimension();
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "w", "expression": "1 1/2", "unit": "in"}),
    );
    assert_inches(&doc, "w", 1.5);
    set_dimension(&mut doc, &dimension, "w + 1 5/8\" - 7/8");
    assert_inches(&doc, "d1", 2.25);
    // The parameter changes: the dimension follows, its formula as typed.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "w", "expression": "2 1/4"}),
    );
    assert_inches(&doc, "w", 2.25);
    assert_inches(&doc, "d1", 3.0);
    let expression = parameter(&doc, "d1")["expression"].clone();
    assert!(
        expression.as_str().unwrap().contains("w + 1 5/8\" - 7/8"),
        "{expression}"
    );
    assert_eq!(parameter(&doc, "w")["expression"], "2 1/4");
    // Saved and opened again: the same texts and values.
    let loaded = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert_inches(&loaded, "w", 2.25);
    assert_inches(&loaded, "d1", 3.0);
    assert_eq!(parameter(&loaded, "w")["expression"], "2 1/4");
}

#[test]
fn the_length_display_is_saved_and_changes_no_value() {
    let (mut doc, dimension) = inch_design_with_a_dimension();
    set_dimension(&mut doc, &dimension, "1 5/8 - 7/8");
    // A design shows decimals until it is set otherwise, and its file has
    // no display then.
    assert_eq!(display(&doc), "decimal");
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert!(file.get("length_display").is_none(), "{file}");

    for name in ["fractional_inches", "feet_inches"] {
        let answer = command(
            &mut doc,
            json!({"cmd": "set_length_display", "display": name}),
        );
        // With the answer's usual `recomputed` and `error`: nothing
        // recomputed.
        assert_eq!(answer["display"], name, "{answer}");
        assert_eq!(answer["recomputed"], 0, "{answer}");
        assert_eq!(answer["error"], Value::Null, "{answer}");
        assert_eq!(display(&doc), name);
        // Not the unit, not the value, not the formula.
        let units = query(&doc, json!({"query": "document"}))["units"].clone();
        assert_eq!(units["length"], "in");
        assert_inches(&doc, "d1", 0.75);
        assert!(
            parameter(&doc, "d1")["expression"]
                .as_str()
                .unwrap()
                .contains("1 5/8 - 7/8")
        );
        // Saved with the design; the file's units are as before.
        let json = doc.to_json();
        let file: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(file["length_display"], name);
        assert_eq!(file["units"], json!({"length": "in", "angle": "deg"}));
        let loaded = Document::from_json(&json, MockKernel::default()).unwrap();
        assert_eq!(display(&loaded), name);
        assert_inches(&loaded, "d1", 0.75);
        assert_eq!(
            parameter(&loaded, "d1")["expression"],
            parameter(&doc, "d1")["expression"]
        );
    }

    // One undo step each, which recomputes nothing.
    let document = query(&doc, json!({"query": "document"}));
    assert_eq!(document["undo"], "Length Display");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(display(&doc), "fractional_inches");
    assert_inches(&doc, "d1", 0.75);
    // The same display again is no step.
    let depth = query(&doc, json!({"query": "document"}))["undo_depth"].clone();
    command(
        &mut doc,
        json!({"cmd": "set_length_display", "display": "fractional_inches"}),
    );
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo_depth"],
        depth
    );
    // Back to decimals: the file has no display again.
    command(
        &mut doc,
        json!({"cmd": "set_length_display", "display": "decimal"}),
    );
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert!(file.get("length_display").is_none(), "{file}");

    // Another unit keeps the display: it is not the unit.
    command(
        &mut doc,
        json!({"cmd": "set_length_display", "display": "feet_inches"}),
    );
    command(&mut doc, json!({"cmd": "set_units", "length": "mm"}));
    assert_eq!(display(&doc), "feet_inches");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(display(&doc), "feet_inches");
    assert_eq!(
        query(&doc, json!({"query": "document"}))["units"]["length"],
        "in"
    );

    // A display that does not exist is refused in words.
    let error = doc
        .command(r#"{"cmd": "set_length_display", "display": "eighths"}"#)
        .unwrap_err()
        .to_string();
    assert!(error.contains("not a display of lengths"), "{error}");
    assert_eq!(display(&doc), "feet_inches");
}

#[test]
fn an_unknown_display_in_a_file_opens_as_decimals() {
    let (mut doc, _) = inch_design_with_a_dimension();
    command(
        &mut doc,
        json!({"cmd": "set_length_display", "display": "fractional_inches"}),
    );
    let json = doc.to_json().replace(
        "\"length_display\": \"fractional_inches\"",
        "\"length_display\": \"sixteenths\"",
    );
    assert!(json.contains("sixteenths"));
    let loaded = Document::from_json(&json, MockKernel::default()).unwrap();
    assert_eq!(display(&loaded), "decimal");
    let warnings = query(&loaded, json!({"query": "document"}))["warnings"].clone();
    assert!(
        warnings.to_string().contains("display of lengths"),
        "{warnings}"
    );
}
