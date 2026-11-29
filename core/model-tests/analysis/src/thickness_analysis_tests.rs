// SPDX-License-Identifier: MIT
//! Thickness Analysis kept in the document (mitcad#2639), with the mock
//! kernel: its definition with `Thickness<n>` names, its limits from the
//! design's Plastic Rules unless given or switched off, edited, undone and
//! redone, refused fields, saved and read back, and the
//! `thickness_analysis` query on the mock kernel's box mesh of a 2 mm plate:
//! its walls, the thin and the thick areas and regions, the scale's ends
//! and the pieces with their walls.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
const TOL: f64 = 1e-6;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query_error(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn analyses(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "analyses"}))
        .as_array()
        .unwrap()
        .clone()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn close(value: &Value, expected: f64) -> bool {
    value
        .as_f64()
        .is_some_and(|actual| (actual - expected).abs() <= TOL)
}

/// A 40 x 30 mm plate 2 mm thick (F2.b0) on a rectangle on XY: the mock
/// kernel meshes it as its box, 12 triangles.
fn plate() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 2}, "operation": "new_body"}},
        ]),
    );
    doc
}

/// A plastic rule with a smallest and a largest wall (F3).
fn rule(doc: &mut Document<MockKernel>, smallest: f64, largest: f64) {
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "plastic_rule", "rule_name": "ABS",
               "thickness": 3, "min_thickness": smallest, "max_thickness": largest}}),
    );
}

#[test]
fn a_thickness_analysis_takes_its_limits_from_the_plastic_rules() {
    let mut doc = plate();
    let added = command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "thickness", "bodies": ["F2.b0"]}}),
    );
    assert_eq!(added["name"], "Thickness1");
    assert_eq!(added["recomputed"], 0, "an analysis changes no geometry");
    assert_eq!(undo_label(&doc), "Add Thickness1");
    let first = &analyses(&doc)[0];
    assert_eq!(first["type"], "thickness");
    assert_eq!(first["visible"], true);
    assert_eq!(first["bodies"], json!(["F2.b0"]));
    for field in ["minimum", "maximum", "rules", "scale", "error"] {
        assert!(first.get(field).is_none(), "{field}: {first}");
    }
    // Without Plastic Rules: Print Analysis' minimum wall and no maximum.
    assert_eq!(
        first["limits"],
        json!({"minimum": 0.8, "minimum_from": "default", "maximum": null, "maximum_from": "default"})
    );

    // A rule's smallest and largest wall become its limits.
    rule(&mut doc, 2.5, 4.0);
    assert_eq!(
        analyses(&doc)[0]["limits"],
        json!({"minimum": 2.5, "minimum_from": "rules", "maximum": 4.0, "maximum_from": "rules"})
    );

    // Given limits win; with the rules off a limit left out is the
    // default; the scale between the limits.
    command(
        &mut doc,
        json!({"cmd": "edit_analysis", "name": "Thickness1", "def": {"type": "thickness",
               "bodies": ["F2.b0"], "minimum": 1.0, "rules": false, "scale": "limits"}}),
    );
    let edited = &analyses(&doc)[0];
    assert_eq!(edited["minimum"], 1.0);
    assert_eq!(edited["rules"], false);
    assert_eq!(edited["scale"], "limits");
    assert_eq!(
        edited["limits"],
        json!({"minimum": 1.0, "minimum_from": "given", "maximum": null, "maximum_from": "default"})
    );
    // Undone and redone.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(analyses(&doc)[0].get("minimum").is_none());
    assert_eq!(analyses(&doc)[0]["limits"]["minimum_from"], "rules");
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(analyses(&doc)[0]["minimum"], 1.0);
}

#[test]
fn a_thickness_analysis_refuses_what_it_cannot_keep() {
    let mut doc = plate();
    let add = |def: Value| json!({"cmd": "add_analysis", "def": def});
    let error = refused(&mut doc, add(json!({"type": "thickness"})));
    assert!(error.contains("needs a body"), "{error}");
    let error = refused(
        &mut doc,
        add(json!({"type": "thickness", "bodies": ["F2.b0"], "minimum": 0})),
    );
    assert!(
        error.contains("minimum must be greater than zero"),
        "{error}"
    );
    let error = refused(
        &mut doc,
        add(json!({"type": "thickness", "bodies": ["F2.b0"], "minimum": 3, "maximum": 2})),
    );
    assert!(error.contains("greater than the minimum"), "{error}");
    let error = refused(
        &mut doc,
        add(json!({"type": "thickness", "bodies": ["F9.b0"]})),
    );
    assert!(error.contains("does not exist"), "{error}");
    let error = refused(
        &mut doc,
        add(json!({"type": "thickness", "bodies": ["F2.b0"], "scale": "both"})),
    );
    assert!(error.contains("both"), "{error}");
    let error = refused(
        &mut doc,
        add(json!({"type": "thickness", "bodies": ["F2.b0"], "limit": 2})),
    );
    assert!(error.contains("limit"), "{error}");
    assert!(analyses(&doc).is_empty());
}

#[test]
fn thickness_analyses_are_saved_and_read_back() {
    let mut doc = plate();
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "thickness", "bodies": ["F2.b0"],
               "minimum": 1.5, "maximum": 4, "rules": false, "scale": "limits"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "thickness", "bodies": ["F2.b0"]}}),
    );
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["analyses"],
        json!([
            {"name": "Thickness1", "visible": false, "type": "thickness", "bodies": ["F2.b0"],
             "minimum": 1.5, "maximum": 4.0, "rules": false, "scale": "limits"},
            {"name": "Thickness2", "type": "thickness", "bodies": ["F2.b0"]}
        ])
    );
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(analyses(&loaded), analyses(&doc));
}

#[test]
fn the_query_colours_a_plate_by_its_walls() {
    let mut doc = plate();
    // Under 2.5 mm the top and the bottom (one wall), over 4 mm the four
    // sides, whose rays run along the plate: 40 mm in x, 30 mm in y.
    let answer = query(
        &doc,
        json!({"query": "thickness_analysis", "bodies": ["F2.b0"], "minimum": 2.5, "maximum": 4}),
    );
    assert!(answer.get("error").is_none(), "{answer}");
    assert_eq!(answer["minimum"], 2.5);
    assert_eq!(answer["minimum_from"], "given");
    assert_eq!(answer["maximum"], 4.0);
    assert_eq!(answer["scale"], "found");
    assert!(close(&answer["thinnest"], 2.0), "{answer}");
    assert!(close(&answer["thickest"], 40.0), "{answer}");
    assert_eq!(answer["thinnest_body"], "F2.b0");
    assert_eq!(answer["thinnest_at"].as_array().unwrap().len(), 3);
    assert_eq!(answer["thickest_at"].as_array().unwrap().len(), 3);
    assert!(
        close(&answer["low"], 2.0) && close(&answer["high"], 40.0),
        "{answer}"
    );
    assert!(close(&answer["area"], 2.0 * 1200.0 + 280.0), "{answer}");
    assert!(close(&answer["thin_area"], 2400.0), "{answer}");
    assert_eq!(answer["thin_regions"], 1);
    assert!(close(&answer["thick_area"], 280.0), "{answer}");
    assert_eq!(answer["thick_regions"], 1);
    let body = &answer["bodies"][0];
    assert_eq!(body["body"], "F2.b0");
    assert!(body["name"].is_string());
    // Each triangle's samples agree: twelve pieces, each with its wall.
    assert_eq!(body["pieces"], 12);
    let values = body["mesh"]["values"].as_array().unwrap();
    assert_eq!(values.len(), 12);
    assert_eq!(body["mesh"]["positions"].as_array().unwrap().len(), 12 * 9);
    let count = |wall: f64| values.iter().filter(|v| close(v, wall)).count();
    assert_eq!(
        (count(2.0), count(30.0), count(40.0)),
        (4, 4, 4),
        "{values:?}"
    );
    assert_eq!(body["thin"].as_array().unwrap().len(), 4);

    // The scale between the limits; the numbers alone.
    let limits = query(
        &doc,
        json!({"query": "thickness_analysis", "bodies": ["F2.b0"], "minimum": 2.5, "maximum": 4,
               "scale": "limits", "triangles": false}),
    );
    assert!(
        close(&limits["low"], 2.5) && close(&limits["high"], 4.0),
        "{limits}"
    );
    assert!(limits["bodies"][0].get("mesh").is_none(), "{limits}");
    assert!(limits["bodies"][0].get("thin").is_none(), "{limits}");

    // The Plastic Rules' limits when none are given; the defaults with
    // the rules off.
    rule(&mut doc, 2.5, 35.0);
    let ruled = query(
        &doc,
        json!({"query": "thickness_analysis", "triangles": false}),
    );
    assert_eq!(ruled["minimum"], 2.5);
    assert_eq!(ruled["minimum_from"], "rules");
    assert_eq!(ruled["maximum"], 35.0);
    assert_eq!(ruled["maximum_from"], "rules");
    // Over 35 mm only the two 30 x 2 mm sides whose rays run along x.
    assert!(close(&ruled["thick_area"], 120.0), "{ruled}");
    let plain = query(
        &doc,
        json!({"query": "thickness_analysis", "rules": false, "triangles": false}),
    );
    assert_eq!(plain["minimum"], 0.8);
    assert_eq!(plain["maximum"], Value::Null);
    assert!(
        close(&plain["thin_area"], 0.0) && close(&plain["thick_area"], 0.0),
        "{plain}"
    );

    // A body that is gone answers its error; limits out of range are
    // refused as other queries' inputs are.
    let gone = query(
        &doc,
        json!({"query": "thickness_analysis", "bodies": ["F9.b0"]}),
    );
    assert!(
        gone["error"].as_str().unwrap().contains("does not exist"),
        "{gone}"
    );
    let error = query_error(&doc, json!({"query": "thickness_analysis", "minimum": -1}));
    assert!(error.contains("minimum"), "{error}");
    let error = query_error(
        &doc,
        json!({"query": "thickness_analysis", "minimum": 3, "maximum": 3}),
    );
    assert!(error.contains("greater than the minimum"), "{error}");
    let error = query_error(&doc, json!({"query": "thickness_analysis", "minimun": 1}));
    assert!(error.contains("minimun"), "{error}");
}
