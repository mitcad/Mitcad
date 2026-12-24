// SPDX-License-Identifier: MIT
//! Measured Parameter of Measure's rows of one face's boundary, a point's
//! X, Y and Z and a pair's Δx, Δy and Δz (mitcad#6005, GitHub
//! mitcad/Mitcad#1850), with the mock kernel: one face's Total boundary
//! length, Outer and Inner as the `measure` query gives them for the face
//! (`measures_face_boundaries`, with and without holes), following the
//! box's length; a box corner's X, Y and Z, the origin's and a
//! construction point's, following the box; Δx, Δy and Δz between the box
//! and a construction point, signed from the first pick to the second, and
//! across two parallel faces, as the query's main distance points give
//! them; a gone pick fails the feature and keeps the last value; picks
//! that do not give the value are refused. The real kernel's are
//! `tools/cli/tests/measured_parameter_6005.json`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::VertexName;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap_or(Value::Null)
}

fn refused(doc: &mut Document<MockKernel>, value: Value) -> String {
    match doc.command(&value.to_string()) {
        Ok(answer) => panic!("{value} was done: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    let answer = doc
        .query(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn value_of(doc: &Document<MockKernel>, name: &str) -> f64 {
    let found = query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .cloned()
        .unwrap_or_else(|| panic!("no parameter {name}"));
    found["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("{found} has no value"))
}

fn status(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))
}

#[track_caller]
fn holds(doc: &Document<MockKernel>, uid: &str) {
    let found = status(doc, uid);
    assert_eq!(found["status"], "ok", "{found}");
}

#[track_caller]
fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "{actual} instead of {expected}"
    );
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    let added = command(doc, json!({"cmd": "add_feature", "def": def}));
    added["uid"].as_str().unwrap().to_owned()
}

fn set_length(doc: &mut Document<MockKernel>, length: f64) {
    command(
        doc,
        json!({"cmd": "set_parameter", "name": "L", "value": length}),
    );
}

/// A 60 x 40 x 20 box (Box1, F1, its length `L`) from the origin, whose
/// faces are planes, whose edges and corners lie on its bounds, and whose
/// faces' `measure` gives their boundary; then a construction point F2 at
/// (100, 50, 10).
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    doc.kernel().box_vertices.set(true);
    doc.kernel().measures_selections.set(true);
    doc.kernel().measures_face_boundaries.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": "L = 60", "width": 40, "height": 20, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_point",
               "definition": {"type": "coordinates", "frame": "origin",
                              "x": 100, "y": 50, "z": 10}}}),
    );
    doc
}

fn face(name: &str) -> Value {
    json!({"geometry": {"body": "F1.b0", "face": name}})
}

/// The box's corner at high x, high y and the top: (L, 40, 20).
fn corner() -> Value {
    let name = "V{F1:side1|F1:side2|F1:top}"
        .parse::<VertexName>()
        .unwrap()
        .to_string();
    json!({"geometry": {"body": "F1.b0", "vertex": name}})
}

/// The `measure` query's values of one face, as Measure's rows show them:
/// Total boundary length, Outer and Inner (None where it has no holes).
fn face_rows(doc: &Document<MockKernel>, name: &str) -> (f64, Option<f64>, Option<f64>) {
    let answer = query(
        doc,
        json!({"query": "measure", "a": {"body": "F1.b0", "face": name}}),
    );
    let a = &answer["a"];
    (
        a["boundary_length"]
            .as_f64()
            .unwrap_or_else(|| panic!("{answer} has no boundary length")),
        a["outer_boundary_length"].as_f64(),
        a["inner_boundary_length"].as_f64(),
    )
}

/// The three boundary parameters of the box's top: Total boundary length,
/// Outer and Inner, the face the one pick.
fn top_boundary(doc: &mut Document<MockKernel>, suffix: u32) -> [String; 3] {
    ["boundary_length", "outer_boundary", "inner_boundary"].map(|value| {
        add(
            doc,
            json!({"type": "measured_parameter",
                   "parameter": format!("{value}{suffix} = 1 mm"),
                   "value": value, "picks": [face("F1:top")]}),
        )
    })
}

#[test]
fn one_face_boundary_values_are_its_rows_and_follow_the_box() {
    let mut doc = block();
    // The top without holes: its four edges, 60 + 40 + 60 + 40; Measure
    // shows its Total boundary length alone, which is all its outer
    // boundary.
    let made = top_boundary(&mut doc, 1);
    for uid in &made {
        holds(&doc, uid);
    }
    let (total, outer, inner) = face_rows(&doc, "F1:top");
    assert_eq!((outer, inner), (None, None));
    near(total, 200.0);
    near(value_of(&doc, "boundary_length1"), total);
    near(value_of(&doc, "outer_boundary1"), 200.0);
    near(value_of(&doc, "inner_boundary1"), 0.0);
    // With a 10 mm hole: Outer and Inner apart, as the face's rows.
    let hole = std::f64::consts::PI * 10.0;
    doc.kernel()
        .face_holes
        .borrow_mut()
        .insert("F1:top".to_owned(), hole);
    let made = top_boundary(&mut doc, 2);
    for uid in &made {
        holds(&doc, uid);
    }
    let (total, outer, inner) = face_rows(&doc, "F1:top");
    near(total, 200.0 + hole);
    near(value_of(&doc, "boundary_length2"), total);
    near(value_of(&doc, "outer_boundary2"), outer.unwrap());
    near(value_of(&doc, "inner_boundary2"), inner.unwrap());
    near(value_of(&doc, "outer_boundary2"), 200.0);
    near(value_of(&doc, "inner_boundary2"), hole);
    // The box 80 long: the edges along x with it, the hole stays.
    set_length(&mut doc, 80.0);
    let (total, outer, inner) = face_rows(&doc, "F1:top");
    near(total, 240.0 + hole);
    near(value_of(&doc, "boundary_length2"), total);
    near(value_of(&doc, "outer_boundary2"), outer.unwrap());
    near(value_of(&doc, "inner_boundary2"), inner.unwrap());
}

#[test]
fn a_points_x_y_and_z_follow_it() {
    let mut doc = block();
    let made: Vec<String> = [("x", 60.0), ("y", 40.0), ("z", 20.0)]
        .iter()
        .map(|(value, expected)| {
            let uid = add(
                &mut doc,
                json!({"type": "measured_parameter", "parameter": format!("{value}1 = 1 mm"),
                       "value": value, "picks": [corner()]}),
            );
            holds(&doc, &uid);
            near(value_of(&doc, &format!("{value}1")), *expected);
            uid
        })
        .collect();
    // The construction point's and the origin's.
    let point = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "x2 = 1 mm", "value": "x",
               "picks": [{"geometry": "F2"}]}),
    );
    holds(&doc, &point);
    near(value_of(&doc, "x2"), 100.0);
    let origin = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "z2 = 1 mm", "value": "z",
               "picks": [{"geometry": "origin"}]}),
    );
    holds(&doc, &origin);
    near(value_of(&doc, "z2"), 0.0);
    // The box 80 long: its corner's X with it.
    set_length(&mut doc, 80.0);
    for uid in &made {
        holds(&doc, uid);
    }
    near(value_of(&doc, "x1"), 80.0);
    near(value_of(&doc, "y1"), 40.0);
    near(value_of(&doc, "z1"), 20.0);
    // The box gone: the corner's X fails and keeps its last value.
    command(&mut doc, json!({"cmd": "suppress_feature", "uid": "F1"}));
    let failed = status(&doc, &made[0]);
    assert_eq!(failed["status"], "error", "{failed}");
    let error = failed["error"].as_str().unwrap_or_default().to_owned();
    assert!(error.contains("to measure is gone"), "{error}");
    near(value_of(&doc, "x1"), 80.0);
}

/// Δx, Δy and Δz from the query's main distance points: the second
/// minus the first.
fn query_deltas(doc: &Document<MockKernel>, a: Value, b: Value) -> [f64; 3] {
    let answer = query(doc, json!({"query": "measure", "a": a, "b": b}));
    let points = &answer["between"]["main_points"];
    std::array::from_fn(|i| {
        points[1][i].as_f64().unwrap_or_else(|| panic!("{answer}")) - points[0][i].as_f64().unwrap()
    })
}

#[test]
fn a_pairs_deltas_are_signed_from_the_first_pick_and_follow_it() {
    let mut doc = block();
    let body = json!({"geometry": {"body": "F1.b0"}});
    let point = json!({"geometry": "F2"});
    // From the box to the point: the closest points (60, 40, 10) and
    // (100, 50, 10).
    let deltas: Vec<String> = ["dx", "dy", "dz"]
        .iter()
        .map(|value| {
            let uid = add(
                &mut doc,
                json!({"type": "measured_parameter", "parameter": format!("{value}1 = 1 mm"),
                       "value": value, "picks": [body.clone()], "second": [point.clone()]}),
            );
            holds(&doc, &uid);
            uid
        })
        .collect();
    let shown = query_deltas(&doc, json!({"body": "F1.b0"}), json!({"datum": "F2"}));
    near(shown[0], 40.0);
    near(value_of(&doc, "dx1"), shown[0]);
    near(value_of(&doc, "dy1"), shown[1]);
    near(value_of(&doc, "dz1"), shown[2]);
    near(value_of(&doc, "dy1"), 10.0);
    near(value_of(&doc, "dz1"), 0.0);
    // From the point to the box: the other sign.
    let back = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "dx2 = 1 mm", "value": "dx",
               "picks": [point], "second": [body]}),
    );
    holds(&doc, &back);
    near(value_of(&doc, "dx2"), -40.0);
    // The box 80 long: 20 left to the point.
    set_length(&mut doc, 80.0);
    for uid in &deltas {
        holds(&doc, uid);
    }
    near(value_of(&doc, "dx1"), 20.0);
    near(value_of(&doc, "dx2"), -20.0);
    let shown = query_deltas(&doc, json!({"body": "F1.b0"}), json!({"datum": "F2"}));
    near(value_of(&doc, "dx1"), shown[0]);
}

#[test]
fn deltas_across_two_parallel_faces_are_the_gaps() {
    let mut doc = block();
    let uid = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "dy1 = 1 mm", "value": "dy",
               "picks": [face("F1:side0")], "second": [face("F1:side2")]}),
    );
    holds(&doc, &uid);
    let shown = query_deltas(
        &doc,
        json!({"body": "F1.b0", "face": "F1:side0"}),
        json!({"body": "F1.b0", "face": "F1:side2"}),
    );
    near(shown[1], 40.0);
    near(value_of(&doc, "dy1"), shown[1]);
}

#[test]
fn picks_that_do_not_give_the_new_values_are_refused() {
    let mut doc = block();
    // A face has no X.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "measured_parameter",
               "parameter": "x1 = 1 mm", "value": "x", "picks": [face("F1:top")]}}),
    );
    assert!(
        error.contains("has no X coordinate: pick a vertex, a construction point or the origin"),
        "{error}"
    );
    // Nor has an origin plane.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "measured_parameter",
               "parameter": "y1 = 1 mm", "value": "y", "picks": [{"geometry": "xy"}]}}),
    );
    assert!(error.contains("has no Y coordinate"), "{error}");
    // One point's coordinate, without a second pick.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "measured_parameter",
               "parameter": "z1 = 1 mm", "value": "z", "picks": [corner(), {"geometry": "F2"}]}}),
    );
    assert!(error.contains("measured on one pick"), "{error}");
    // Δx is between two picks.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "measured_parameter",
               "parameter": "dx1 = 1 mm", "value": "dx", "picks": [corner()]}}),
    );
    assert!(
        error.contains("between one pick and one second pick"),
        "{error}"
    );
    // Only Δx, Δy and Δz follow another distance's points.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "measured_parameter",
               "parameter": "distance1 = 1 mm", "value": "distance", "along": "axis_distance",
               "picks": [corner()], "second": [{"geometry": "F2"}]}}),
    );
    assert!(error.contains("along: "), "{error}");
    // A one-face boundary value of an edge.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "measured_parameter",
               "parameter": "outer_boundary1 = 1 mm", "value": "outer_boundary",
               "picks": [{"geometry": {"body": "F1.b0", "edge": "E{F1:side0|F1:top}"}}]}}),
    );
    assert!(error.contains("pick faces"), "{error}");
    // Δx along the axis distance of picks without an axis: the feature
    // fails in words.
    let uid = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "dx1 = 1 mm", "value": "dx",
               "along": "axis_distance", "picks": [corner()], "second": [{"geometry": "F2"}]}),
    );
    let failed = status(&doc, &uid);
    assert_eq!(failed["status"], "error", "{failed}");
    let error = failed["error"].as_str().unwrap_or_default().to_owned();
    assert!(error.contains("the picks have no axis distance"), "{error}");
    // The definition keeps `along`.
    let def = &status(&doc, &uid)["def"];
    assert_eq!(def["along"], "axis_distance", "{def}");
}
