// SPDX-License-Identifier: MIT
//! The design sketch's own `sketch.*` commands and its `sketch` query on a
//! drawing sketch (mitcad#5837): a command names the view's sketch with
//! `"drawing_sketch": {"drawing", "view", "sketch"}` in place of `"sketch"`
//! and edits it as it edits a design sketch, in the sketch's true-size
//! coordinates, one undo step each; on the mock kernel's plate 40 x 30 x 5
//! seen in the top view of Drawing1 (as `drawing_sketch_5832_tests`).
//!
//! - A line, its Horizontal and its 10 mm length plot 20 mm at 2:1; a new
//!   value follows; after the view turned a quarter, a line along the
//!   sketch's x turns with it. The design's parameters stay as they were.
//! - A rectangle, a circle, a dragged point and a deletion, each one
//!   undo step under the sketch's and the view's names.
//! - A line's end held to a projected corner lands on it; the projected
//!   line stays where the view sees its edge.
//! - What a drawing sketch cannot keep, and a sketch that is not there,
//!   are refused in words, changing nothing; a constraint only checked
//!   changes nothing either.
//! - The `drawing_sketch` query's `sketch` form answers the sketch as the
//!   `sketch` query answers a design sketch.
//! - The steps of an open sketch merged and undone (Cancel Sketch) leave it
//!   as it was saved.
//!
//! `drawing_sketch_6318_tests` builds on the same plate.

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

pub(super) fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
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

pub(super) fn point(value: &Value) -> P2 {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// Within 0.000001 mm.
pub(super) fn at(p: P2, q: P2) -> bool {
    (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6
}

fn distance(p: P2, q: P2) -> f64 {
    (p[0] - q[0]).hypot(p[1] - q[1])
}

pub(super) fn origin(doc: &Document<MockKernel>) -> P2 {
    let sheet = query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone();
    point(&sheet["views"][0]["place"])
}

pub(super) fn on(origin: P2, scale: f64, p: P2) -> P2 {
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
pub(super) fn plate(scale: &str) -> Document<MockKernel> {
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

/// Sketch1 of view 1 of Drawing1.
fn address() -> Value {
    json!({"drawing": "D1", "view": 1, "sketch": 1})
}

/// A design sketch's command on Sketch1 of view 1.
fn on_sketch(mut command: Value) -> Value {
    command["drawing_sketch"] = address();
    command
}

pub(super) fn sketch_command(doc: &mut Document<MockKernel>, c: Value) -> Value {
    command(doc, on_sketch(c))
}

pub(super) fn sketch_refused(doc: &mut Document<MockKernel>, c: Value) -> String {
    let c = on_sketch(c);
    match doc.command(&c.to_string()) {
        Ok(answer) => panic!("{c} was taken: {answer}"),
        Err(e) => e.to_string(),
    }
}

pub(super) fn sketch_query(doc: &Document<MockKernel>) -> Value {
    query(
        doc,
        json!({"query": "drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1}),
    )
}

fn undo_depth(doc: &Document<MockKernel>) -> u64 {
    query(doc, json!({"query": "document"}))["undo_depth"]
        .as_u64()
        .unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> String {
    query(doc, json!({"query": "document"}))["undo"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// The first curve a command made.
pub(super) fn made(answer: &Value) -> String {
    answer["made"][0]
        .as_str()
        .unwrap_or_else(|| panic!("nothing made: {answer}"))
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
pub(super) fn point_on_sheet(answer: &Value, p: P2) -> String {
    answer["points"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| at(point(&q["sheet"]), p))
        .and_then(|q| q["id"].as_str())
        .unwrap_or_else(|| panic!("no point at {p:?}: {answer}"))
        .to_owned()
}

fn curve_count(answer: &Value) -> usize {
    answer["curves"].as_array().map_or(0, Vec::len)
}

#[test]
fn a_line_held_and_dimensioned_by_the_design_sketch_commands_is_true_size() {
    let mut doc = plate("2:1");
    let parameters = doc.parameters().len();
    let depth = undo_depth(&doc);
    let drawn = sketch_command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "start": [5.0, 5.0], "end": [15.0, 6.0]}),
    );
    assert_eq!(drawn["drawing_sketch"], address(), "{drawn}");
    assert!(drawn.get("sketch").is_none(), "{drawn}");
    let line = made(&drawn);
    assert_eq!(undo_depth(&doc), depth + 1);
    // Named by the drawing's name, as edit_drawing_sketch's steps are.
    assert_eq!(
        undo_label(&doc),
        "Add Line to Sketch1 in view 1 of Drawing1"
    );
    sketch_command(
        &mut doc,
        json!({"cmd": "sketch.add_constraint", "constraint": {"type": "horizontal", "line": line}}),
    );
    let dimensioned = sketch_command(
        &mut doc,
        json!({"cmd": "sketch.add_dimension", "dimension": {"type": "length", "line": line},
               "value": "10 mm"}),
    );
    assert!(dimensioned["dof"].is_number(), "{dimensioned}");
    assert_eq!(undo_depth(&doc), depth + 3);
    let answer = sketch_query(&doc);
    let (a, b) = sheet_line(&answer, &line);
    // 10 mm of the sketch plot 20 at 2:1, along the sheet's x.
    assert!((distance(a, b) - 20.0).abs() < 1e-6, "{a:?} {b:?}");
    assert!((a[1] - b[1]).abs() < 1e-6, "{a:?} {b:?}");
    let dimension = &answer["dimensions"][0];
    assert_eq!(dimension["value"], "10 mm", "{answer}");
    let k = dimension["id"].as_str().unwrap().to_owned();
    // Nothing of the design changed: no parameter was added.
    assert_eq!(doc.parameters().len(), parameters);

    // A new value, as the dimension's editor sets it.
    sketch_command(
        &mut doc,
        json!({"cmd": "sketch.set_dimension", "dimension": k, "value": "12 mm"}),
    );
    let answer = sketch_query(&doc);
    let (a, b) = sheet_line(&answer, &line);
    assert!((distance(a, b) - 24.0).abs() < 1e-6, "{a:?} {b:?}");
    assert_eq!(answer["dimensions"][0]["value"], "12 mm");
    assert_eq!(doc.parameters().len(), parameters);

    // In the `sketch` query's form: the same sketch in its own coordinates.
    let as_sketch = query(
        &doc,
        json!({"query": "drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1,
               "form": "sketch"}),
    );
    assert_eq!(as_sketch["name"], "Sketch1", "{as_sketch}");
    assert_eq!(as_sketch["drawing_sketch"], address(), "{as_sketch}");
    assert_eq!(as_sketch["solved"], true, "{as_sketch}");
    assert!((as_sketch["map"]["scale"].as_f64().unwrap() - 2.0).abs() < 1e-12);
    let entity = as_sketch["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == line.as_str())
        .unwrap_or_else(|| panic!("no {line}: {as_sketch}"));
    assert!(entity["geometry"].is_object(), "{entity}");
    let dimension = &as_sketch["dimensions"][0];
    assert_eq!(dimension["expression"], "12 mm", "{dimension}");
    assert!((dimension["measured"].as_f64().unwrap() - 12.0).abs() < 1e-6);
    let kinds: Vec<&str> = as_sketch["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["type"].as_str())
        .collect();
    assert_eq!(kinds, vec!["horizontal"], "{as_sketch}");

    // The view turned a quarter: a line along the sketch's x turns with it.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "rotation": 90}),
    );
    let turned = sketch_command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "start": [0.0, 20.0], "end": [10.0, 20.0]}),
    );
    let turned = made(&turned);
    let answer = sketch_query(&doc);
    let (a, b) = sheet_line(&answer, &turned);
    assert!((a[0] - b[0]).abs() < 1e-6, "{a:?} {b:?}");
    assert!((distance(a, b) - 20.0).abs() < 1e-6, "{a:?} {b:?}");
    // The held line turned with it too, its length kept.
    let (a, b) = sheet_line(&answer, &line);
    assert!((a[0] - b[0]).abs() < 1e-6, "{a:?} {b:?}");
    assert!((distance(a, b) - 24.0).abs() < 1e-6);
}

#[test]
fn a_rectangle_a_circle_a_drag_and_a_deletion_are_one_step_each() {
    let mut doc = plate("2:1");
    let o = origin(&doc);
    let depth = undo_depth(&doc);
    sketch_command(
        &mut doc,
        json!({"cmd": "sketch.rectangle", "mode": "two_point", "a": [0.0, 0.0], "b": [10.0, 5.0]}),
    );
    assert_eq!(undo_depth(&doc), depth + 1);
    assert_eq!(
        undo_label(&doc),
        "Add Rectangle to Sketch1 in view 1 of Drawing1"
    );
    let answer = sketch_query(&doc);
    assert_eq!(curve_count(&answer), 4, "{answer}");
    // Its corners where they were given, at 2:1.
    for corner in [[0.0, 0.0], [10.0, 0.0], [10.0, 5.0], [0.0, 5.0]] {
        point_on_sheet(&answer, on(o, 2.0, corner));
    }
    let circle = sketch_command(
        &mut doc,
        json!({"cmd": "sketch.circle", "mode": "center", "center": [20.0, 20.0], "radius": 3.0}),
    );
    let circle = made(&circle);
    let answer = sketch_query(&doc);
    let arc = &answer["curves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == circle.as_str())
        .unwrap_or_else(|| panic!("no {circle}: {answer}"))["arc"];
    assert!(
        (arc["radius"].as_f64().unwrap() - 6.0).abs() < 1e-6,
        "{arc}"
    );
    assert!(at(point(&arc["center"]), on(o, 2.0, [20.0, 20.0])), "{arc}");

    // A free line's end dragged lands where it was dragged to.
    let line = made(&sketch_command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "start": [25.0, 5.0], "end": [30.0, 8.0]}),
    ));
    let end = point_on_sheet(&sketch_query(&doc), on(o, 2.0, [30.0, 8.0]));
    let before = undo_depth(&doc);
    sketch_command(
        &mut doc,
        json!({"cmd": "sketch.drag", "entity": end, "to": [33.0, 11.0]}),
    );
    assert_eq!(undo_depth(&doc), before + 1);
    let answer = sketch_query(&doc);
    assert_eq!(point_on_sheet(&answer, on(o, 2.0, [33.0, 11.0])), end);

    // Deleted: the line and its points go, in one step.
    sketch_command(&mut doc, json!({"cmd": "sketch.remove", "items": [line]}));
    assert_eq!(undo_label(&doc), "Delete in Sketch1 in view 1 of Drawing1");
    let answer = sketch_query(&doc);
    assert!(
        !answer["curves"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == line.as_str()),
        "{answer}"
    );
    assert_eq!(curve_count(&answer), 5, "{answer}");
}

#[test]
fn an_end_held_to_a_projected_corner_lands_on_it_and_the_edge_stays() {
    let mut doc = plate("1:1");
    let o = origin(&doc);
    let projected = command(
        &mut doc,
        json!({"cmd": "edit_drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1,
               "edits": [{"op": "project", "at": on(o, 1.0, [20.0, 0.0])}]}),
    );
    let edge = projected["entities"]
        .as_array()
        .and_then(|e| e.last())
        .and_then(Value::as_str)
        .unwrap()
        .to_owned();
    let corner = point_on_sheet(&sketch_query(&doc), on(o, 1.0, [40.0, 0.0]));
    let drawn = sketch_command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "start": [5.0, 5.0], "end": [12.0, 6.0]}),
    );
    let line = made(&drawn);
    let start = point_on_sheet(&sketch_query(&doc), on(o, 1.0, [5.0, 5.0]));
    sketch_command(
        &mut doc,
        json!({"cmd": "sketch.add_constraint",
               "constraint": {"type": "coincident", "point": start, "entity": corner}}),
    );
    let answer = sketch_query(&doc);
    // The line's start on the corner; the projected edge where it was.
    assert_eq!(point_on_sheet(&answer, on(o, 1.0, [40.0, 0.0])), corner);
    let (a, b) = sheet_line(&answer, &line);
    assert!(
        at(a, on(o, 1.0, [40.0, 0.0])) || at(b, on(o, 1.0, [40.0, 0.0])),
        "{a:?} {b:?}"
    );
    let (a, b) = sheet_line(&answer, &edge);
    let ends = [on(o, 1.0, [0.0, 0.0]), on(o, 1.0, [40.0, 0.0])];
    assert!(
        (at(a, ends[0]) && at(b, ends[1])) || (at(a, ends[1]) && at(b, ends[0])),
        "{a:?} {b:?}"
    );
    // Still a projected (reference) curve of the view.
    let curve = answer["curves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == edge.as_str())
        .unwrap();
    assert_eq!(curve["reference"], true, "{curve}");
    // The `sketch` form names it projected.
    let as_sketch = query(
        &doc,
        json!({"query": "drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1,
               "form": "sketch"}),
    );
    assert_eq!(as_sketch["projected"], json!([edge]), "{as_sketch}");
}

#[test]
fn what_a_drawing_sketch_cannot_keep_is_refused_in_words() {
    let mut doc = plate("1:1");
    sketch_command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "start": [5.0, 5.0], "end": [15.0, 5.0]}),
    );
    let saved = doc.to_json();
    let depth = undo_depth(&doc);
    for (c, words) in [
        (
            json!({"cmd": "sketch.spline", "points": [[0, 0], [5, 5], [10, 0]]}),
            "does not take “spline”",
        ),
        (json!({"cmd": "sketch.create"}), "does not take “create”"),
        (
            json!({"cmd": "sketch.project", "edges": []}),
            "does not take “project”",
        ),
    ] {
        let refusal = sketch_refused(&mut doc, c.clone());
        assert!(refusal.contains(words), "{c}: {refusal}");
    }
    // A sketch that is not there.
    let missing = doc
        .command(
            &json!({"cmd": "sketch.add_line", "drawing_sketch": {"drawing": "D1", "view": 1, "sketch": 9},
                    "start": [0, 0], "end": [1, 0]})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(missing.contains("view 1 has no sketch 9"), "{missing}");
    // A constraint only checked: taken, nothing made.
    let line = sketch_query(&doc)["curves"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let checked = sketch_command(
        &mut doc,
        json!({"cmd": "sketch.add_constraint", "check": true,
               "constraint": {"type": "horizontal", "line": line}}),
    );
    assert_eq!(checked["check"], true, "{checked}");
    assert_eq!(undo_depth(&doc), depth);
    assert_eq!(doc.to_json(), saved);
}

#[test]
fn the_steps_of_an_open_sketch_cancel_to_the_saved_one() {
    let mut doc = plate("1:1");
    let line = made(&sketch_command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "start": [5.0, 5.0], "end": [15.0, 5.0]}),
    ));
    let saved = doc.to_json();
    // Opened: its depth then, a dimension, a value and a line.
    let depth = undo_depth(&doc);
    sketch_command(
        &mut doc,
        json!({"cmd": "sketch.add_dimension", "dimension": {"type": "length", "line": line},
               "value": "10 mm"}),
    );
    let k = sketch_query(&doc)["dimensions"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    sketch_command(
        &mut doc,
        json!({"cmd": "sketch.set_dimension", "dimension": k, "value": "14 mm"}),
    );
    sketch_command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "start": [0.0, 0.0], "end": [3.0, 4.0]}),
    );
    assert_eq!(undo_depth(&doc), depth + 3);
    // Cancel Sketch: the steps merged into one and undone.
    command(
        &mut doc,
        json!({"cmd": "merge_undo", "depth": depth, "label": "Edit Sketch1"}),
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), saved);
    assert_eq!(curve_count(&sketch_query(&doc)), 1);
}
