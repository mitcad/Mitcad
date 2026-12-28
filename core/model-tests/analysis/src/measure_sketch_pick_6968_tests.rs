// SPDX-License-Identifier: MIT
//! A sketch's curves and points in the measure query (mitcad#6968: the
//! selection card's distance and angle of any two picks) with the mock
//! kernel: `{"sketch", "curve" | "point"}` measures the curve as an edge and
//! the point as a vertex, alone and against each other or a body's face,
//! where the sketch's occurrence places them. The same on the real kernel:
//! `tools/cli/tests/measure_sketch_picks_6968.json`.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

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

/// Two selections measured.
fn pair(doc: &Document<MockKernel>, a: Value, b: Value) -> Value {
    let query = json!({"query": "measure", "a": a, "b": b});
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn near(actual: &Value, expected: f64) {
    let value = actual
        .as_f64()
        .unwrap_or_else(|| panic!("{actual} is no number"));
    assert!(
        (value - expected).abs() < 1e-6,
        "{value} instead of {expected}"
    );
}

fn curve(id: &str) -> Value {
    json!({"sketch": "F1", "curve": id})
}

fn point(id: &str) -> Value {
    json!({"sketch": "F1", "point": id})
}

/// In the active component, the sketch F1 on XY: the lines c3 from p1 (0, 0)
/// to p2 (40, 0) and c6 from p4 (0, 30) to p5 (40, 30), the line c9 from p7
/// (100, 0) to p8 (120, 20), and the circles c11 of radius 5 about p10
/// (0, 100) and c13 of radius 5 about p12 (30, 100).
fn sketched(doc: &mut Document<MockKernel>) {
    doc.kernel().measures_selections.set(true);
    doc.kernel().measures_edge_lengths.set(true);
    let at =
        |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y], "fixed": true});
    let line = |id: &str, start: &str, end: &str| json!({"id": id, "type": "line", "start": start, "end": end});
    let circle = |id: &str, center: &str| json!({"id": id, "type": "circle", "center": center, "radius": 5, "fixed": true});
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            at("p1", 0.0, 0.0), at("p2", 40.0, 0.0), line("c3", "p1", "p2"),
            at("p4", 0.0, 30.0), at("p5", 40.0, 30.0), line("c6", "p4", "p5"),
            at("p7", 100.0, 0.0), at("p8", 120.0, 20.0), line("c9", "p7", "p8"),
            at("p10", 0.0, 100.0), circle("c11", "p10"),
            at("p12", 30.0, 100.0), circle("c13", "p12"),
        ]}}),
    );
}

#[test]
fn sketch_curves_and_points_are_measured_as_edges_and_vertices() {
    let mut doc = Document::new(MockKernel::default());
    sketched(&mut doc);
    // Two parallel lines 30 mm apart.
    let lines = pair(&doc, curve("c3"), curve("c6"));
    assert_eq!(lines["a"]["kind"], "edge", "{lines}");
    near(&lines["a"]["length"], 40.0);
    near(&lines["between"]["distance"], 30.0);
    near(&lines["between"]["angle"], 0.0);
    assert_eq!(lines["between"]["main"], "distance", "{lines}");
    // A line at 45 degrees to the first.
    let turned = pair(&doc, curve("c3"), curve("c9"));
    near(&turned["between"]["angle"], FRAC_PI_4);
    near(&turned["between"]["distance"], 60.0);
    // Two circles: their radii and their centers' distance.
    let circles = pair(&doc, curve("c11"), curve("c13"));
    near(&circles["a"]["circle"]["radius"], 5.0);
    near(&circles["a"]["circle"]["sweep"], TAU);
    near(&circles["between"]["center_distance"], 30.0);
    near(&circles["between"]["distance"], 20.0);
    // Two points: their distance, no angle (that they answer as vertices is
    // the real kernel's to say).
    let points = pair(&doc, point("p1"), point("p5"));
    near(&points["between"]["distance"], 50.0);
    assert!(points["between"]["angle"].is_null(), "{points}");
}

#[test]
fn a_sketch_pick_is_measured_where_its_occurrence_places_it() {
    let mut doc = Document::new(MockKernel::default());
    // A component at (0, 0, 50) turned 90 degrees about Z, with the sketch.
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Arm", "transform": {
            "translation": [0, 0, 50], "rotation": {"axis": [0, 0, 1], "angle": FRAC_PI_2}}}),
    );
    sketched(&mut doc);
    command(
        &mut doc,
        json!([
            {"cmd": "activate_component", "component": "C0"},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F2", "region": R}],
                "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    let top = json!({"body": "F3.b0", "face": format!("F3:end({R})")});
    // (40, 0) in the component is (0, 40, 50) in the design.
    let mut placed = point("p2");
    placed["occurrence"] = json!("O1");
    let found = pair(&doc, placed.clone(), json!({"datum": "origin"}));
    for (i, expected) in [0.0, 40.0, 50.0].into_iter().enumerate() {
        near(&found["between"]["on_a"][i], expected);
    }
    assert_eq!(found["a"]["occurrence"], "O1", "{found}");
    // The line against the root body's top face, 30 mm above it and
    // parallel to it; its only placement when no occurrence is given.
    let mut line = curve("c3");
    let alone = pair(&doc, line.clone(), top.clone());
    near(&alone["between"]["distance"], 30.0);
    near(&alone["between"]["angle"], 0.0);
    line["occurrence"] = json!("O1");
    near(&pair(&doc, line, top)["between"]["distance"], 30.0);
}
