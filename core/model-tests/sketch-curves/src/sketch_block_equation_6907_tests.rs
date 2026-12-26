// SPDX-License-Identifier: MIT
//! An Equation Curve in a sketch block (mitcad#6907), through the JSON api:
//! Create Block, and Finish Block of a curve drawn while the block was open
//! in place, make it the block's plain spline in the sketch too. A changed
//! parameter then leaves its shape and the sketch solves, and the instance
//! moves and turns.

use std::f64::consts::FRAC_PI_6;

use serde_json::{Value, json};

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The sketch as it is solved now.
fn sketch(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn entity<'a>(s: &'a Value, id: &Value) -> &'a Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == *id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

/// Where the points `ids` are now.
fn places(doc: &Document<MockKernel>, ids: &[Value]) -> Vec<[f64; 2]> {
    let s = sketch(doc);
    ids.iter()
        .map(|id| {
            let at = &entity(&s, id)["at"];
            [at[0].as_f64().unwrap(), at[1].as_f64().unwrap()]
        })
        .collect()
}

#[track_caller]
fn same(got: &[[f64; 2]], want: &[[f64; 2]], what: &str) {
    assert_eq!(got.len(), want.len(), "{what}");
    for (g, w) in got.iter().zip(want) {
        assert!(
            (g[0] - w[0]).hypot(g[1] - w[1]) < 1e-6,
            "{what}: {g:?}, expected {w:?}"
        );
    }
}

#[track_caller]
fn solves(doc: &Document<MockKernel>) {
    let uid = "F1".parse().unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
}

/// A design with the parameter `h` = 8 mm and an empty sketch.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "h", "expression": "8 mm"}),
    );
    doc
}

/// `y = h (1 + x^2 / 100)` from x = 0 to x = 10: the curve and its points.
fn arch(doc: &mut Document<MockKernel>) -> (Value, Vec<Value>) {
    let made = command(
        doc,
        json!({"cmd": "sketch.equation_curve", "sketch": "F1", "y": "h * (1 + x^2 / 100)",
               "start": 0, "end": 10}),
    );
    let points = made["points"].as_array().unwrap().clone();
    assert!(points.len() >= 8, "{made}");
    (made["curve"].clone(), points)
}

/// What the one instance of the sketch is to do once its block is closed:
/// its curve a plain spline, its shape the block's after `h` changes, and
/// the whole instance moved and turned as a person moves it.
#[track_caller]
fn the_instance_keeps_its_shape_moves_and_turns(
    doc: &mut Document<MockKernel>,
    curve: &Value,
    points: &[Value],
) {
    // As drawn, with h = 8 mm.
    let drawn = places(doc, points);
    let formula: Vec<[f64; 2]> = drawn
        .iter()
        .map(|p| [p[0], 8.0 * (1.0 + p[0] * p[0] / 100.0)])
        .collect();
    same(&drawn, &formula, "the curve as drawn");
    let s = sketch(doc);
    assert_eq!(entity(&s, curve)["type"], "fitted_spline");
    assert!(s.get("equations").is_none(), "formulas left: {s}");
    for p in points {
        assert_ne!(entity(&s, p)["fixed"], true, "{p} is still fixed");
    }
    solves(doc);

    command(
        doc,
        json!({"cmd": "set_parameter", "name": "h", "expression": "4 mm"}),
    );
    solves(doc);
    same(&places(doc, points), &drawn, "after the parameter");

    // The whole instance, as a click on it selects it.
    let members = s["blocks"][0]["entities"].clone();
    command(
        doc,
        json!({"cmd": "sketch.move", "sketch": "F1", "entities": members, "by": [15, -5]}),
    );
    solves(doc);
    let moved: Vec<[f64; 2]> = drawn.iter().map(|p| [p[0] + 15.0, p[1] - 5.0]).collect();
    same(&places(doc, points), &moved, "moved");

    command(
        doc,
        json!({"cmd": "sketch.move", "sketch": "F1", "entities": members,
               "rotate": {"center": [0, 0], "angle": FRAC_PI_6}}),
    );
    solves(doc);
    let (sin, cos) = FRAC_PI_6.sin_cos();
    let turned: Vec<[f64; 2]> = moved
        .iter()
        .map(|p| [cos * p[0] - sin * p[1], sin * p[0] + cos * p[1]])
        .collect();
    same(&places(doc, points), &turned, "turned");
}

#[test]
fn a_block_of_an_equation_curve_keeps_its_shape_and_moves() {
    let mut doc = design();
    let (curve, points) = arch(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "add_sketch_block", "sketch": "F1", "items": [curve], "name": "Arch"}),
    );
    the_instance_keeps_its_shape_moves_and_turns(&mut doc, &curve, &points);
}

#[test]
fn an_equation_curve_drawn_in_a_block_open_in_place_keeps_its_shape_and_moves() {
    let mut doc = design();
    let line = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [2, -5], "end": [12, -5]}),
    )["made"][0]
        .clone();
    let made = command(
        &mut doc,
        json!({"cmd": "add_sketch_block", "sketch": "F1", "items": [line], "name": "Rib"}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_sketch_block", "block": "Rib", "sketch": "F1",
               "instance": made["instance"]}),
    );
    let (curve, points) = arch(&mut doc);
    // While the block is open the curve still has its formulas.
    assert_eq!(sketch(&doc)["equations"][0]["curve"], curve);
    command(&mut doc, json!({"cmd": "finish_sketch_block"}));
    the_instance_keeps_its_shape_moves_and_turns(&mut doc, &curve, &points);
}
