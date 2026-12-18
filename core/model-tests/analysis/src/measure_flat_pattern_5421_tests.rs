// SPDX-License-Identifier: MIT
//! The `measure` query of a whole sheet body gives its Flat Pattern's
//! boundary lengths (mitcad#5421, GitHub mitcad/Mitcad#1740;
//! construction-measure.md "Measure: a sheet body's Flat Pattern boundary
//! lengths"), on the mock kernel: the developed blank's outer contour, its
//! holes added together and both, as the Flat Pattern DXF cuts them; a
//! sheet without a Flat Pattern item with the settings a new one gets; a
//! body that is no sheet has none. The real kernel's bracket with two
//! bends and a hole is `tools/cli/tests/measure_flat_pattern_boundary.json`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap_or(Value::Null)
}

/// What the measure query says of one selection.
fn measured(doc: &Document<MockKernel>, a: Value) -> Value {
    let query = json!({"query": "measure", "a": a});
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    let answer: Value = serde_json::from_str(&answer).unwrap();
    answer["a"].clone()
}

fn near(value: &Value, expected: f64) -> bool {
    value.as_f64().is_some_and(|v| (v - expected).abs() < 1e-9)
}

/// A 40 x 20 sheet Face (F3.b0) with its Flat Pattern item, a 10 x 10
/// block extruded beside it (F5.b0), and a 30 x 10 sheet Face (F7.b0)
/// without a Flat Pattern item.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures_selections.set(true);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "sheet_rules", "thickness": 1, "bend_radius": 2,
              "allowance": {"type": "k_factor", "k": 0.4}, "reference_side": "front",
              "bend_relief": {"type": "round", "width": 1, "depth": 3},
              "corner_relief": {"type": "rectangular", "width": 1, "depth": 3}}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 40, "height": 20},
            {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1",
              "profiles": [{"sketch": "F2", "region": R}]}},
            {"cmd": "set_flat_pattern", "body": "F3.b0", "reference_side": "front"},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [100, 0], "width": 10, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F4", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F6", "corner": [0, 50], "width": 30, "height": 10},
            {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1",
              "profiles": [{"sketch": "F6", "region": R}]}},
        ]),
    );
    doc
}

#[test]
fn a_sheet_body_gives_its_flat_pattern_boundary() {
    let doc = design();
    let a = measured(&doc, json!({"body": "F3.b0"}));
    assert_eq!(a["kind"], "body", "{a}");
    let flat = &a["flat_pattern"];
    assert!(near(&flat["outer_boundary_length"], 120.0), "{a}");
    assert!(near(&flat["inner_boundary_length"], 0.0), "{a}");
    assert!(near(&flat["boundary_length"], 120.0), "{a}");
    assert!(flat.get("refusal").is_none(), "{a}");
    // The same body in the entity form the selection lists (mitcad#985).
    let entity = measured(&doc, json!({"kind": "body", "owner": "F3.b0", "name": ""}));
    assert_eq!(entity["flat_pattern"], *flat, "{entity}");
}

#[test]
fn a_sheet_without_a_flat_pattern_item_is_developed_as_a_new_one() {
    let doc = design();
    let a = measured(&doc, json!({"body": "F7.b0"}));
    assert!(
        near(&a["flat_pattern"]["outer_boundary_length"], 80.0),
        "{a}"
    );
    assert!(
        near(&a["flat_pattern"]["inner_boundary_length"], 0.0),
        "{a}"
    );
}

#[test]
fn a_body_that_is_no_sheet_has_no_flat_pattern() {
    let doc = design();
    let a = measured(&doc, json!({"body": "F5.b0"}));
    assert_eq!(a["kind"], "body", "{a}");
    assert!(a.get("flat_pattern").is_none(), "{a}");
}
