// SPDX-License-Identifier: MIT
//! The editing overlays of an open drawing sketch (mitcad#5832): the
//! `drawing_sketch` query's `marks` (the 2D drafting constraints' form, in
//! sheet millimetres) and `free`, on the mock kernel's plate 40 x 30 x 5
//! seen in the top view of Drawing1 (as `drawing_sketch_5811_tests`).
//!
//! - A constraint's symbol stands at the middle of its line and a length's
//!   value over the line's two ends on the sheet, at 2:1 and after the view
//!   turned a quarter; a new value moves them; a dragged point (`move`)
//!   lands on the sheet point it was dropped at in the turned view.
//! - A line held to a projected corner, parallel to the projected edge and
//!   10 mm long is fully constrained: its outline in the marks, no free
//!   curve, a coincidence's symbol at its point, a parallel's at both lines.
//! - A circle's diameter is a round mark at the view's scale, a driven
//!   angle an angular one with its value in brackets.
//! - A value set in place and a point dragged, merged and undone (Cancel
//!   Sketch), leave the sketch as it was saved, its marks too.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
const WIDE: f64 = 30.0;
const THICK: f64 = 5.0;

type P2 = [f64; 2];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn point(value: &Value) -> P2 {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// Within 0.000001 mm.
fn at(p: P2, q: P2) -> bool {
    (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6
}

fn distance(p: P2, q: P2) -> f64 {
    (p[0] - q[0]).hypot(p[1] - q[1])
}

fn origin(doc: &Document<MockKernel>) -> P2 {
    let sheet = query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone();
    point(&sheet["views"][0]["place"])
}

fn on(origin: P2, scale: f64, p: P2) -> P2 {
    [origin[0] + scale * p[0], origin[1] + scale * p[1]]
}

fn edge_names(doc: &Document<MockKernel>) -> Vec<String> {
    let body: BodyUid = "F2.b0".parse().unwrap();
    doc.kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect()
}

/// Each edge's curve for the plate (as `drawing_sketch_5811_tests`).
fn set_geometry(doc: &Document<MockKernel>, length: f64) {
    let corners = [[0.0, 0.0], [length, 0.0], [length, WIDE], [0.0, WIDE]];
    let names = edge_names(doc);
    let mut curves = doc.kernel().edge_curves.borrow_mut();
    curves.clear();
    for name in names {
        let sides: Vec<usize> = (1..=4)
            .filter(|k| name.contains(&format!("side(c{k}[")))
            .collect();
        let curve = match sides.as_slice() {
            [k] => {
                let z = if name.contains(":end(") { THICK } else { 0.0 };
                let (a, b) = (corners[k - 1], corners[k % 4]);
                CurveGeometry::Line {
                    start: [a[0], a[1], z],
                    end: [b[0], b[1], z],
                }
            }
            [k1, k2] => {
                let c = if *k1 == 1 && *k2 == 4 {
                    corners[0]
                } else {
                    corners[*k1 % 4]
                };
                CurveGeometry::Line {
                    start: [c[0], c[1], 0.0],
                    end: [c[0], c[1], THICK],
                }
            }
            _ => continue,
        };
        curves.insert(name, curve);
    }
}

/// The plate, the top view of Drawing1 at `scale`, and its empty Sketch1.
fn plate(scale: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures_selections.set(true);
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40,
             "height": WIDE},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": THICK}, "operation": "new_body"}},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    set_geometry(&doc, 40.0);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": scale}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sketch", "drawing": "D1", "view": 1}),
    );
    doc
}

fn edit(doc: &mut Document<MockKernel>, edits: Value) -> Value {
    command(
        doc,
        json!({"cmd": "edit_drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1,
               "edits": edits}),
    )
}

fn sketch_query(doc: &Document<MockKernel>) -> Value {
    query(
        doc,
        json!({"query": "drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1}),
    )
}

fn last_made(answer: &Value) -> String {
    answer["entities"]
        .as_array()
        .and_then(|e| e.last())
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("{answer}"))
        .to_owned()
}

/// A curve's two ends on the sheet, as the query draws it.
fn sheet_line(answer: &Value, id: &str) -> (P2, P2) {
    let curve = answer["curves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("no curve {id}: {answer}"));
    (point(&curve["line"][0]), point(&curve["line"][1]))
}

/// The point at a sheet point.
fn point_on_sheet(answer: &Value, p: P2) -> String {
    answer["points"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| at(point(&q["sheet"]), p))
        .and_then(|q| q["id"].as_str())
        .unwrap_or_else(|| panic!("no point at {p:?}: {answer}"))
        .to_owned()
}

fn symbols<'a>(answer: &'a Value, kind: &str) -> Vec<&'a Value> {
    answer["marks"]["symbols"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["kind"] == kind)
        .collect()
}

fn dynamic<'a>(answer: &'a Value, id: &str) -> &'a Value {
    answer["marks"]["dynamic"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["constraint"] == id)
        .unwrap_or_else(|| panic!("no mark of {id}: {answer}"))
}

/// The linear mark's ends are the line's, in either order.
fn spans(mark: &Value, (a, b): (P2, P2)) -> bool {
    let (p, q) = (point(&mark["shape"]["a"]), point(&mark["shape"]["b"]));
    (at(p, a) && at(q, b)) || (at(p, b) && at(q, a))
}

#[test]
fn marks_lie_on_the_sheet_at_every_scale_and_turn() {
    let mut doc = plate("2:1");
    let o = origin(&doc);
    let drawn = edit(
        &mut doc,
        json!([{"op": "line", "points": [on(o, 2.0, [5.0, 5.0]), on(o, 2.0, [15.0, 6.0])]}]),
    );
    let line = last_made(&drawn);
    edit(
        &mut doc,
        json!([
            {"op": "constraint", "constraint": {"type": "horizontal", "line": line}},
            {"op": "dimension", "dimension": {"type": "length", "line": line}, "value": "10 mm"},
        ]),
    );
    let answer = sketch_query(&doc);
    let k = answer["dimensions"][0]["id"].as_str().unwrap().to_owned();
    let ends = sheet_line(&answer, &line);
    let middle = [(ends.0[0] + ends.1[0]) / 2.0, (ends.0[1] + ends.1[1]) / 2.0];
    // Horizontal's symbol at the line's middle on the sheet.
    let horizontal = symbols(&answer, "horizontal");
    assert_eq!(horizontal.len(), 1, "{answer}");
    assert_eq!(horizontal[0]["entity"], line.as_str());
    assert!(at(point(&horizontal[0]["at"]), middle), "{answer}");
    // The length's value over the line's ends: 10 mm plots 20 at 2:1.
    let length = dynamic(&answer, &k);
    assert_eq!(length["shape"]["type"], "linear", "{length}");
    assert!(spans(length, ends), "{length} {ends:?}");
    assert!((distance(ends.0, ends.1) - 20.0).abs() < 1e-6);
    assert!(length["shape"]["angle"].as_f64().unwrap().sin().abs() < 1e-9);
    assert_eq!(length["text"], "10", "{length}");
    assert_eq!(length["expression"], "10 mm", "{length}");
    assert_eq!(length["name"], k.as_str());
    // Not held in place yet: its start is free.
    assert_eq!(answer["free"], json!([line]), "{answer}");
    assert_eq!(answer["marks"]["fully"], 0);
    assert_eq!(answer["marks"]["unmet"], 0);

    // A new value (as the value's editor sets it): the mark follows.
    edit(
        &mut doc,
        json!([{"op": "set_value", "dimension": k, "value": "15 mm"}]),
    );
    let answer = sketch_query(&doc);
    let ends = sheet_line(&answer, &line);
    assert!((distance(ends.0, ends.1) - 30.0).abs() < 1e-6);
    let length = dynamic(&answer, &k);
    assert!(spans(length, ends), "{length} {ends:?}");
    assert_eq!(length["text"], "15");

    // The view turned a quarter: the marks turn with it.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "rotation": 90}),
    );
    let answer = sketch_query(&doc);
    let ends = sheet_line(&answer, &line);
    assert!((ends.0[0] - ends.1[0]).abs() < 1e-6, "{ends:?}");
    let length = dynamic(&answer, &k);
    assert!(spans(length, ends), "{length} {ends:?}");
    assert!(length["shape"]["angle"].as_f64().unwrap().cos().abs() < 1e-9);
    let middle = [(ends.0[0] + ends.1[0]) / 2.0, (ends.0[1] + ends.1[1]) / 2.0];
    assert!(at(point(&symbols(&answer, "horizontal")[0]["at"]), middle));

    // A free line's point dragged in the turned view lands where it was
    // dropped.
    let o = origin(&doc);
    let (from, to) = ([o[0] + 30.0, o[1] - 20.0], [o[0] + 36.5, o[1] - 27.25]);
    edit(
        &mut doc,
        json!([{"op": "line", "points": [from, [o[0] + 40.0, o[1] - 10.0]]}]),
    );
    let dragged = point_on_sheet(&sketch_query(&doc), from);
    edit(
        &mut doc,
        json!([{"op": "move", "point": dragged, "to": to}]),
    );
    let answer = sketch_query(&doc);
    assert_eq!(point_on_sheet(&answer, to), dragged, "{answer}");
}

#[test]
fn a_fully_constrained_line_has_its_outline_and_no_free_curve() {
    let mut doc = plate("1:1");
    let o = origin(&doc);
    let projected = edit(
        &mut doc,
        json!([{"op": "project", "at": on(o, 1.0, [20.0, 0.0])}]),
    );
    let edge = last_made(&projected);
    let corner = point_on_sheet(&sketch_query(&doc), on(o, 1.0, [40.0, 0.0]));
    let drawn = edit(
        &mut doc,
        json!([{"op": "line", "points": [on(o, 1.0, [5.0, 5.0]), on(o, 1.0, [12.0, 6.0])]}]),
    );
    let line = last_made(&drawn);
    let start = drawn["entities"][0].as_str().unwrap().to_owned();
    let held = edit(
        &mut doc,
        json!([
            {"op": "constraint", "constraint": {"type": "coincident", "point": start, "entity": corner}},
            {"op": "constraint", "constraint": {"type": "parallel", "a": line, "b": edge}},
            {"op": "dimension", "dimension": {"type": "length", "line": line}, "value": "10 mm"},
        ]),
    );
    assert_eq!(held["dof"], 0, "{held}");
    let answer = sketch_query(&doc);
    assert_eq!(answer["free"], json!([]), "{answer}");
    let marks = &answer["marks"];
    assert_eq!(marks["fully"], 1, "{marks}");
    let outline: Vec<f64> = marks["fully_constrained"][0]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    let ends = sheet_line(&answer, &line);
    assert_eq!(outline.len(), 4, "{outline:?}");
    let (p, q) = ([outline[0], outline[1]], [outline[2], outline[3]]);
    assert!(
        (at(p, ends.0) && at(q, ends.1)) || (at(p, ends.1) && at(q, ends.0)),
        "{outline:?} {ends:?}"
    );
    // The coincidence at its point, at the corner; the parallel at both.
    let coincident = symbols(&answer, "coincident");
    assert_eq!(coincident.len(), 1, "{answer}");
    assert_eq!(coincident[0]["entity"], start.as_str());
    assert!(at(point(&coincident[0]["at"]), on(o, 1.0, [40.0, 0.0])));
    let parallel: Vec<&str> = symbols(&answer, "parallel")
        .iter()
        .map(|s| s["entity"].as_str().unwrap())
        .collect();
    assert_eq!(parallel, vec![line.as_str(), edge.as_str()]);
}

#[test]
fn a_diameter_is_round_and_a_driven_angle_angular() {
    let mut doc = plate("2:1");
    let o = origin(&doc);
    let circle = edit(
        &mut doc,
        json!([{"op": "circle", "center": on(o, 2.0, [10.0, 10.0]), "through": on(o, 2.0, [14.0, 10.0])}]),
    );
    let circle = last_made(&circle);
    let a = last_made(&edit(
        &mut doc,
        json!([{"op": "line", "points": [on(o, 2.0, [30.0, 10.0]), on(o, 2.0, [40.0, 10.0])]}]),
    ));
    let b = last_made(&edit(
        &mut doc,
        json!([{"op": "line", "points": [on(o, 2.0, [30.0, 10.0]), on(o, 2.0, [35.0, 15.0])]}]),
    ));
    edit(
        &mut doc,
        json!([
            {"op": "dimension", "dimension": {"type": "diameter", "curve": circle}, "value": "8 mm"},
            {"op": "dimension", "dimension": {"type": "angle", "a": a, "b": b}, "driven": true},
        ]),
    );
    let answer = sketch_query(&doc);
    let dimensions = answer["dimensions"].as_array().unwrap();
    let (diameter, angle) = (
        dimensions[0]["id"].as_str().unwrap(),
        dimensions[1]["id"].as_str().unwrap(),
    );
    // The diameter: round, about the circle's centre, at the view's scale.
    let round = dynamic(&answer, diameter);
    assert_eq!(round["shape"]["type"], "round", "{round}");
    assert_eq!(round["shape"]["diameter"], true);
    assert!(at(
        point(&round["shape"]["center"]),
        on(o, 2.0, [10.0, 10.0])
    ));
    assert!((round["shape"]["radius"].as_f64().unwrap() - 8.0).abs() < 1e-6);
    assert_eq!(round["text"], "8");
    // The driven angle: about where its lines meet, a quarter of a half
    // turn, its value in brackets.
    let angular = dynamic(&answer, angle);
    assert_eq!(angular["shape"]["type"], "angular", "{angular}");
    assert!(at(
        point(&angular["shape"]["center"]),
        on(o, 2.0, [30.0, 10.0])
    ));
    let sweep = angular["shape"]["sweep"].as_f64().unwrap();
    assert!(
        (sweep.abs() - std::f64::consts::FRAC_PI_4).abs() < 1e-6,
        "{sweep}"
    );
    assert!((angular["shape"]["reach"].as_f64().unwrap() - 20.0).abs() < 1e-6);
    assert_eq!(angular["text"], "(45°)", "{angular}");
    assert_eq!(angular["driven"], true);
}

#[test]
fn a_value_set_in_place_and_a_drag_cancel_to_the_saved_sketch() {
    let mut doc = plate("1:1");
    let o = origin(&doc);
    let drawn = edit(
        &mut doc,
        json!([{"op": "line", "points": [on(o, 1.0, [5.0, 5.0]), on(o, 1.0, [15.0, 5.0])]}]),
    );
    let line = last_made(&drawn);
    let end = drawn["entities"][1].as_str().unwrap().to_owned();
    edit(
        &mut doc,
        json!([{"op": "dimension", "dimension": {"type": "length", "line": line}, "value": "10 mm"}]),
    );
    let saved = doc.to_json();
    let k = sketch_query(&doc)["dimensions"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // Opened: its depth then, a value set in place and a point dragged.
    let depth = query(&doc, json!({"query": "document"}))["undo_depth"]
        .as_u64()
        .unwrap();
    edit(
        &mut doc,
        json!([{"op": "set_value", "dimension": k, "value": "12 mm"}]),
    );
    edit(
        &mut doc,
        json!([{"op": "move", "point": end, "to": on(o, 1.0, [20.0, 9.0])}]),
    );
    assert_eq!(dynamic(&sketch_query(&doc), &k)["text"], "12");
    // Cancel Sketch: the steps merged into one and undone.
    command(
        &mut doc,
        json!({"cmd": "merge_undo", "depth": depth, "label": "Edit Sketch1"}),
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), saved);
    let answer = sketch_query(&doc);
    assert_eq!(dynamic(&answer, &k)["text"], "10");
    assert!(spans(dynamic(&answer, &k), sheet_line(&answer, &line)));
}
