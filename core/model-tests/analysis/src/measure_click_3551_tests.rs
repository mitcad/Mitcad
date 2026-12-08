// SPDX-License-Identifier: MIT
//! Measure's live readout (mitcad#3551): the measure query places a pick's
//! click (`a_at`, `b_at`, in the coordinates of the pick's body) where the
//! pick is measured, through its nested occurrences, and answers it as the
//! pick's `at`; a root body's click stays where it was; no click answers
//! none, and a click that is not three numbers is refused. On the mock
//! kernel (`MockKernel::measures_selections`).

use std::f64::consts::FRAC_PI_2;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn answer(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn near_point(actual: &Value, expected: [f64; 3]) {
    for (i, expected) in expected.into_iter().enumerate() {
        let value = actual[i]
            .as_f64()
            .unwrap_or_else(|| panic!("{actual} has no number {i}"));
        assert!(
            (value - expected).abs() < 1e-6,
            "{actual} instead of {expected:?}"
        );
    }
}

/// A 20 mm block of a 20 x 20 rectangle on XY in the active component.
fn block(sketch: &str) -> Value {
    json!([
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0], "width": 20, "height": 20},
        {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
            "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
    ])
}

/// A root block F2.b0 and a Block (F4.b0) inside an Assembly at (100, 20,
/// 30) turned 90 degrees about Z, the Block at (5, 7, 11) in it: the
/// Block's point (x, y, z) is (93 - y, 25 + x, 41 + z) in the design.
fn nested() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures_selections.set(true);
    command(&mut doc, block("F1"));
    command(
        &mut doc,
        json!([
            {"cmd": "create_component", "name": "Assembly", "transform": {
                "translation": [100, 20, 30], "rotation": {"axis": [0, 0, 1], "angle": FRAC_PI_2}}},
            {"cmd": "create_component", "name": "Block", "transform": {"translation": [5, 7, 11]}},
        ]),
    );
    command(&mut doc, block("F3"));
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    doc
}

#[test]
fn a_click_is_placed_where_its_pick_is_measured() {
    let doc = nested();
    let top = json!({"body": "F2.b0", "face": format!("F2:end({R})")});
    let block_top = json!({"body": "F4.b0", "face": format!("F4:end({R})"), "occurrence": "O1/O2"});
    let measured = answer(
        &doc,
        json!({"query": "measure", "a": top, "b": block_top,
               "a_at": [3, 4, 20], "b_at": [10, 5, 20]}),
    );
    // The root block's click as it was, the Block's through both placements.
    near_point(&measured["a"]["at"], [3.0, 4.0, 20.0]);
    near_point(&measured["b"]["at"], [88.0, 35.0, 61.0]);
    // One pick alone, placed the same way.
    let alone = answer(
        &doc,
        json!({"query": "measure", "a": block_top, "a_at": [0, 0, 20]}),
    );
    near_point(&alone["a"]["at"], [93.0, 25.0, 61.0]);
    // Without a click: none.
    let without = answer(&doc, json!({"query": "measure", "a": block_top}));
    assert!(without["a"].get("at").is_none(), "{without}");
}

#[test]
fn a_click_that_is_not_a_point_is_refused_or_left_out() {
    let doc = nested();
    let top = json!({"body": "F2.b0", "face": format!("F2:end({R})")});
    // Two numbers are no point: the query says so.
    let query = json!({"query": "measure", "a": top, "a_at": [1, 2]});
    assert!(
        doc.query(&query.to_string()).is_err(),
        "{query} was answered"
    );
}
