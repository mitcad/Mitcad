// SPDX-License-Identifier: MIT
//! A drawing's drafting units (mitcad#4900): `drafting_units` one undo
//! step, the drafting commands and queries in the drawing's unit (an
//! inch drawing's values as they are), the `drawing` query naming the
//! unit, and both kept through a save and an open.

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

fn refusal(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was not refused: {result}"),
        Err(error) => error.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn units(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["drafting_units"].clone()
}

fn model_space(doc: &Document<MockKernel>) -> Vec<Value> {
    let q = json!({"query": "drafting_query", "drawing": "D1",
                   "window": [[-100, -100], [100, 100]]});
    query(doc, q)["entities"].as_array().unwrap().clone()
}

#[test]
fn an_inch_drawing_takes_and_gives_inches() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    // A new drawing's: millimetres.
    assert_eq!(units(&doc)["unit"], "millimeters");
    assert_eq!(units(&doc)["length_format"], "decimal");

    let set = command(
        &mut doc,
        json!({"cmd": "drafting_units", "drawing": "D1", "unit": "inches",
               "length_format": "architectural", "length_precision": 4}),
    );
    assert_eq!(set["units"]["unit"], "inches", "{set}");
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo"],
        "Change the drafting units of Drawing1"
    );
    assert_eq!(units(&doc)["unit"], "inches");
    assert_eq!(units(&doc)["length_format"], "architectural");
    assert_eq!(units(&doc)["length_precision"], 4);
    assert_eq!(units(&doc)["angle_format"], "degrees", "left as it was");

    // Lengths in inches, as given: nothing converted.
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [12.5, 0]},
            {"type": "CIRCLE", "center": [1, 1], "radius": 0.375}
        ]}),
    );
    let entities = model_space(&doc);
    let of_type = |t: &str| entities.iter().find(|e| e["type"] == t).unwrap().clone();
    assert_eq!(of_type("LINE")["end"], json!([12.5, 0.0]));
    assert_eq!(of_type("CIRCLE")["radius"], json!(0.375));
    let picked = query(
        &doc,
        json!({"query": "drafting_pick", "drawing": "D1", "at": [6, 0.01], "tolerance": 0.05}),
    );
    assert_eq!(picked["entity"]["type"], "LINE", "{picked}");

    // Saved and opened: the unit and the values as they were.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file["drawings"][0]["drafting"]["header"]["unit"], "inches");
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(units(&loaded), units(&doc));
    assert_eq!(model_space(&loaded), entities);

    // Changing the unit again keeps the values; undo brings the inches
    // back.
    command(
        &mut doc,
        json!({"cmd": "drafting_units", "drawing": "D1", "unit": "meters"}),
    );
    assert_eq!(units(&doc)["unit"], "meters");
    assert_eq!(model_space(&doc), entities);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(units(&doc)["unit"], "inches");
}

/// The pattern of a line type of the first drawing's drafting, as saved.
fn linetype_pattern(doc: &Document<MockKernel>, name: &str) -> Value {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let linetypes = file["drawings"][0]["drafting"]["tables"]["linetypes"]
        .as_array()
        .unwrap_or_else(|| panic!("no line types: {}", file["drawings"][0]["drafting"]))
        .clone();
    linetypes
        .iter()
        .find(|l| l["name"] == name)
        .unwrap_or_else(|| panic!("no {name}: {linetypes:?}"))["pattern"]
        .clone()
}

/// A drawing with no drafting yet set to inches or feet starts with the
/// imperial line types, one set to millimeters with the ISO ones
/// (mitcad#4900).
#[test]
fn a_new_drawing_takes_the_line_types_of_its_unit() {
    for (unit, dashed) in [
        ("inches", json!([0.5, -0.25])),
        ("feet", json!([0.5, -0.25])),
        ("millimeters", json!([12.7, -6.35])),
    ] {
        let mut doc = Document::new(MockKernel::default());
        command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
        command(
            &mut doc,
            json!({"cmd": "drafting_units", "drawing": "D1", "unit": unit}),
        );
        assert_eq!(units(&doc)["unit"], unit);
        assert_eq!(linetype_pattern(&doc, "DASHED"), dashed, "{unit}");
        assert_eq!(
            linetype_pattern(&doc, "CENTER").as_array().map(Vec::len),
            Some(4),
            "{unit}"
        );
        if unit != "millimeters" {
            assert_eq!(
                linetype_pattern(&doc, "CENTER"),
                json!([1.25, -0.25, 0.25, -0.25]),
                "{unit}"
            );
        }
        // Undo leaves the drawing without drafting, as it was.
        command(&mut doc, json!({"cmd": "undo"}));
        assert_eq!(units(&doc)["unit"], "millimeters");
    }
}

#[test]
fn a_unit_or_a_precision_that_is_none_is_refused() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_units", "drawing": "D1", "unit": "furlongs"}),
    );
    assert!(error.contains("not a drawing unit"), "{error}");
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_units", "drawing": "D1", "length_precision": 9}),
    );
    assert!(error.contains("0 to 8"), "{error}");
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_units", "drawing": "D1", "length_format": "roman"}),
    );
    assert!(!error.is_empty());
    assert_eq!(units(&doc)["unit"], "millimeters", "nothing changed");
}
