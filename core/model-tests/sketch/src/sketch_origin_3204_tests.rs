// SPDX-License-Identifier: MIT
//! A sketch's origin chosen on its plane (mitcad#3204, GitHub
//! mitcad/Mitcad#775, `origin` of `sketch.create` and
//! `sketch.redefine_plane`): a new sketch on an off-origin face starts at
//! the face's centre, at a vertex, at a circular edge's centre or at a
//! construction point, without a construction feature of its own; the
//! origin is changed on the same plane and chosen anew on another one, the
//! sketch's own coordinates and the features on it following; it is saved
//! and read back, undone and redone; an origin that is not found any more
//! says so; no origin keeps the plane's own. With the mock kernel, whose
//! extrusions' bounds follow their sketches' frames.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, VertexName};
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn rejected(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|r| panic!("{command} must fail, got {r}"))
        .unwrap_err()
        .to_string()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn vector(value: &Value) -> [f64; 3] {
    std::array::from_fn(|i| {
        value[i]
            .as_f64()
            .unwrap_or_else(|| panic!("no vector: {value}"))
    })
}

/// A sketch's evaluated frame: origin, x and y axes.
fn frame(doc: &Document<MockKernel>, sketch: &str) -> [[f64; 3]; 3] {
    let frame = query(doc, json!({"query": "sketch", "uid": sketch}))["frame"].clone();
    [
        vector(&frame["origin"]),
        vector(&frame["x_axis"]),
        vector(&frame["y_axis"]),
    ]
}

/// A body's box: its lowest and highest corner.
fn bounds(doc: &Document<MockKernel>, feature: u64) -> [[f64; 3]; 2] {
    let shape = doc
        .body_shape(BodyUid::new(FeatureUid(feature), 0))
        .unwrap_or_else(|| panic!("no body of F{feature}"));
    let b = shape.bounds.expect("bounds");
    [b.min, b.max]
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() <= 1e-6)
}

#[track_caller]
fn assert_origin(doc: &Document<MockKernel>, sketch: &str, origin: [f64; 3]) {
    let got = frame(doc, sketch);
    assert!(
        near(got[0], origin) && near(got[1], [1.0, 0.0, 0.0]) && near(got[2], [0.0, 1.0, 0.0]),
        "frame of {sketch} {got:?}, expected origin {origin:?} with the plane's axes"
    );
}

#[track_caller]
fn assert_bounds(got: [[f64; 3]; 2], min: [f64; 3], max: [f64; 3]) {
    assert!(
        near(got[0], min) && near(got[1], max),
        "bounds {got:?}, expected {min:?} to {max:?}"
    );
}

/// The sketch's definition as the `feature` query gives it.
fn sketch_def(doc: &Document<MockKernel>, sketch: &str) -> Value {
    query(doc, json!({"query": "feature", "uid": sketch}))["def"].clone()
}

/// The error of a feature the timeline shows failed; None when it built.
fn feature_error(doc: &Document<MockKernel>, uid: &str) -> Option<String> {
    query(doc, json!({"query": "timeline"}))["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid)
        .filter(|f| f["status"] == "error")
        .map(|f| f["error"].as_str().unwrap_or_default().to_owned())
}

fn top() -> String {
    format!("F2:end({R})")
}

fn side(curve: &str) -> String {
    format!("F2:side({curve})")
}

/// A corner of the block's top face: (50, 30, 10).
fn corner() -> String {
    VertexName::new([
        top().parse().unwrap(),
        side("c2[c1,c3]").parse().unwrap(),
        side("c3[c2,c4]").parse().unwrap(),
    ])
    .unwrap()
    .to_string()
}

/// An edge of the top face, made a circle about (40, 25, 10) by the
/// mock kernel.
fn round_edge() -> String {
    EdgeName::new(top().parse().unwrap(), side("c1[c4,c2]").parse().unwrap()).to_string()
}

/// Sketch1 (F1) on XY with a 30 x 20 rectangle at (20, 10) and Extrude1
/// (F2) 10 up: Body1 (F2.b0) from (20, 10, 0) to (50, 30, 10), its top
/// face away from the origin's projection (0, 0, 10). The mock kernel
/// gives the top face its outline, a corner its place and an edge a
/// circle.
fn off_origin_block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [20, 10], "width": 30, "height": 20}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": R}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}),
    );
    assert_bounds(bounds(&doc, 2), [20.0, 10.0, 0.0], [50.0, 30.0, 10.0]);
    let kernel = doc.kernel();
    let line = |start: [f64; 3], end: [f64; 3]| Curve3::Line { start, end };
    let edge = |curve: &str| EdgeName::new(top().parse().unwrap(), side(curve).parse().unwrap());
    kernel.face_boundaries.borrow_mut().insert(
        top(),
        vec![
            (
                edge("c1[c4,c2]"),
                line([20.0, 10.0, 10.0], [50.0, 10.0, 10.0]),
            ),
            (
                edge("c2[c1,c3]"),
                line([50.0, 10.0, 10.0], [50.0, 30.0, 10.0]),
            ),
            (
                edge("c3[c2,c4]"),
                line([50.0, 30.0, 10.0], [20.0, 30.0, 10.0]),
            ),
            (
                edge("c4[c3,c1]"),
                line([20.0, 30.0, 10.0], [20.0, 10.0, 10.0]),
            ),
        ],
    );
    kernel
        .vertex_points
        .borrow_mut()
        .insert(corner(), [50.0, 30.0, 10.0]);
    kernel.edge_curves.borrow_mut().insert(
        round_edge(),
        CurveGeometry::Circle {
            center: [40.0, 25.0, 10.0],
            normal: [0.0, 0.0, 1.0],
            radius: 3.0,
            start: [43.0, 25.0, 10.0],
            end: [43.0, 25.0, 10.0],
        },
    );
    doc
}

fn on_top() -> Value {
    json!({"face": top(), "body": "F2.b0"})
}

#[test]
fn a_new_sketch_starts_at_the_centre_of_an_off_origin_face() {
    let mut doc = off_origin_block();
    // Without an origin: the origin's projection, as before.
    command(&mut doc, json!({"cmd": "sketch.create", "plane": on_top()}));
    assert_origin(&doc, "F3", [0.0, 0.0, 10.0]);
    assert!(sketch_def(&doc, "F3").get("origin").is_none());
    // At the face's centre, in one step.
    let depth = query(&doc, json!({"query": "document"}))["undo"].clone();
    command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": on_top(), "origin": "face_center"}),
    );
    assert_origin(&doc, "F4", [35.0, 20.0, 10.0]);
    assert_eq!(sketch_def(&doc, "F4")["origin"], "face_center");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(query(&doc, json!({"query": "document"}))["undo"], depth);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_origin(&doc, "F4", [35.0, 20.0, 10.0]);
}

#[test]
fn a_vertex_a_circular_edge_and_a_construction_point_are_origins() {
    let mut doc = off_origin_block();
    command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": on_top(),
               "origin": {"vertex": corner(), "body": "F2.b0"}}),
    );
    assert_origin(&doc, "F3", [50.0, 30.0, 10.0]);
    command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": on_top(),
               "origin": {"edge": round_edge(), "body": "F2.b0"}}),
    );
    assert_origin(&doc, "F4", [40.0, 25.0, 10.0]);
    // A point above the face: its projection onto the face.
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_point",
               "definition": {"type": "fixed", "point": [25, 12, 40]}}}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": on_top(), "origin": {"point": "F5"}}),
    );
    assert_origin(&doc, "F6", [25.0, 12.0, 10.0]);
    // On an origin plane too: the corner projected onto XY.
    command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": "xy",
               "origin": {"vertex": corner(), "body": "F2.b0"}}),
    );
    assert_origin(&doc, "F7", [50.0, 30.0, 0.0]);
    // Only a planar face has a centre; a curved face's development sets
    // its origin itself; a construction feature that is no point is none.
    let error = rejected(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": "xy", "origin": "face_center"}),
    );
    assert!(error.contains("only a planar face has a center"), "{error}");
    let error = rejected(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": on_top(), "origin": {"point": "F3"}}),
    );
    assert!(error.contains("is not a construction point"), "{error}");
    let error = rejected(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": on_top(), "origin": "center"}),
    );
    assert!(error.contains("face_center"), "{error}");
}

/// Sketch3 (F3) on XY with a 10 x 10 square at its origin and Extrude2
/// (F4) 4 up, on the off-origin block.
fn square_on_xy() -> Document<MockKernel> {
    let mut doc = off_origin_block();
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 0], "width": 10, "height": 10}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F3", "region": R}],
               "extent": {"type": "distance", "distance": 4}, "operation": "new_body"}}),
    );
    assert_bounds(bounds(&doc, 4), [0.0, 0.0, 0.0], [10.0, 10.0, 4.0]);
    doc
}

#[test]
fn the_origin_is_changed_on_the_same_plane_and_the_features_follow() {
    let mut doc = square_on_xy();
    let entities = sketch_def(&doc, "F3")["entities"].clone();
    // A vertex's projection on the same plane: the sketch's own
    // coordinates stay, the extrude follows.
    let result = command(
        &mut doc,
        json!({"cmd": "sketch.redefine_plane", "sketch": "F3",
               "origin": {"vertex": corner(), "body": "F2.b0"}}),
    );
    assert_eq!(result["plane_changed"], false);
    assert_eq!(result["origin"]["vertex"], corner().as_str());
    assert_origin(&doc, "F3", [50.0, 30.0, 0.0]);
    assert_eq!(sketch_def(&doc, "F3")["entities"], entities);
    assert_bounds(bounds(&doc, 4), [50.0, 30.0, 0.0], [60.0, 40.0, 4.0]);
    // The placement acts after it: Move X from the chosen origin.
    command(
        &mut doc,
        json!({"cmd": "sketch.redefine_plane", "sketch": "F3", "x": 5}),
    );
    assert_origin(&doc, "F3", [55.0, 30.0, 0.0]);
    assert_eq!(
        sketch_def(&doc, "F3")["origin"]["vertex"],
        corner().as_str()
    );
    // Another origin on the same plane, then the plane's own again.
    command(
        &mut doc,
        json!({"cmd": "sketch.redefine_plane", "sketch": "F3", "x": 0,
               "origin": {"edge": round_edge(), "body": "F2.b0"}}),
    );
    assert_origin(&doc, "F3", [40.0, 25.0, 0.0]);
    command(
        &mut doc,
        json!({"cmd": "sketch.redefine_plane", "sketch": "F3", "origin": "plane"}),
    );
    assert_origin(&doc, "F3", [0.0; 3]);
    assert!(sketch_def(&doc, "F3").get("origin").is_none());
    assert_bounds(bounds(&doc, 4), [0.0, 0.0, 0.0], [10.0, 10.0, 4.0]);
    // Undo and redo give each placement back.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_origin(&doc, "F3", [40.0, 25.0, 0.0]);
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_origin(&doc, "F3", [50.0, 30.0, 0.0]);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_origin(&doc, "F3", [55.0, 30.0, 0.0]);
}

#[test]
fn the_origin_is_chosen_anew_on_another_plane() {
    let mut doc = square_on_xy();
    command(
        &mut doc,
        json!({"cmd": "sketch.redefine_plane", "sketch": "F3",
               "origin": {"vertex": corner(), "body": "F2.b0"}}),
    );
    // Onto the top face without an origin: the old one goes with the old
    // plane, the face's own origin is the sketch's.
    let result = command(
        &mut doc,
        json!({"cmd": "sketch.redefine_plane", "sketch": "F3", "plane": on_top()}),
    );
    assert_eq!(result["plane_changed"], true);
    assert!(result["origin"].is_null(), "{result}");
    assert_origin(&doc, "F3", [0.0, 0.0, 10.0]);
    command(&mut doc, json!({"cmd": "undo"}));
    // With its centre chosen with the move, in one step.
    command(
        &mut doc,
        json!({"cmd": "sketch.redefine_plane", "sketch": "F3", "plane": on_top(),
               "origin": "face_center"}),
    );
    assert_origin(&doc, "F3", [35.0, 20.0, 10.0]);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_origin(&doc, "F3", [50.0, 30.0, 0.0]);
    // An origin made after the sketch is refused with the reason.
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_point",
               "definition": {"type": "fixed", "point": [1, 2, 3]}}}),
    );
    let error = rejected(
        &mut doc,
        json!({"cmd": "sketch.redefine_plane", "sketch": "F3", "origin": {"point": "F5"}}),
    );
    assert!(
        error.contains("Sketch2 cannot take its origin from Point1")
            && error.contains("comes after Sketch2 in the timeline"),
        "{error}"
    );
    assert_origin(&doc, "F3", [50.0, 30.0, 0.0]);
}

#[test]
fn the_origin_is_saved_and_read_back() {
    let mut doc = off_origin_block();
    command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": on_top(), "origin": "face_center"}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": on_top(),
               "origin": {"vertex": corner(), "body": "F2.b0"}}),
    );
    let json = doc.to_json();
    let origins = sketch_origins(&serde_json::from_str(&json).unwrap());
    assert_eq!(origins.len(), 2, "{json}");
    assert!(origins.contains(&json!("face_center")), "{json}");
    assert!(
        origins.contains(&json!({"vertex": corner(), "body": "F2.b0"})),
        "{json}"
    );
    let loaded = Document::from_json(&json, MockKernel::default()).unwrap();
    assert_eq!(sketch_def(&loaded, "F3")["origin"], "face_center");
    assert_eq!(
        sketch_def(&loaded, "F4")["origin"]["vertex"],
        corner().as_str()
    );
    assert_eq!(sketch_def(&loaded, "F4")["origin"]["body"], "F2.b0");
    // A design without origins has none in its file.
    let mut plain = off_origin_block();
    command(
        &mut plain,
        json!({"cmd": "sketch.create", "plane": on_top()}),
    );
    let json = plain.to_json();
    assert!(
        sketch_origins(&serde_json::from_str(&json).unwrap()).is_empty(),
        "{json}"
    );
}

/// The sketch origins anywhere in a design file: the `origin` of each
/// sketch definition (an object with a `plane`). A face sketch's placed
/// frame has an `origin` too, a point, inside its plane.
fn sketch_origins(value: &Value) -> Vec<Value> {
    let mut found = Vec::new();
    match value {
        Value::Object(map) => {
            if map.contains_key("plane")
                && let Some(origin) = map.get("origin")
            {
                found.push(origin.clone());
            }
            for inner in map.values() {
                found.extend(sketch_origins(inner));
            }
        }
        Value::Array(items) => {
            for inner in items {
                found.extend(sketch_origins(inner));
            }
        }
        _ => {}
    }
    found
}

#[test]
fn an_origin_that_is_not_found_says_so() {
    let mut doc = off_origin_block();
    command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": on_top(),
               "origin": {"vertex": corner(), "body": "F2.b0"}}),
    );
    assert_eq!(feature_error(&doc, "F3"), None);
    // A vertex the kernel has no place for: refused with the reason, the
    // sketch as it was.
    let missing = VertexName::new([
        top().parse().unwrap(),
        side("c1[c4,c2]").parse().unwrap(),
        side("c2[c1,c3]").parse().unwrap(),
    ])
    .unwrap()
    .to_string();
    let error = rejected(
        &mut doc,
        json!({"cmd": "sketch.redefine_plane", "sketch": "F3",
               "origin": {"vertex": missing, "body": "F2.b0"}}),
    );
    assert!(
        error.contains("Sketch2 cannot use this plane and origin")
            && error.contains("the sketch's origin"),
        "{error}"
    );
    assert_origin(&doc, "F3", [50.0, 30.0, 10.0]);
    // Read where the vertex is not found any more: the sketch fails and
    // says why.
    let mut loaded = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    loaded.recompute();
    let error = feature_error(&loaded, "F3").expect("the sketch fails");
    assert!(error.contains("the sketch's origin"), "{error}");
    // The plane's own origin again mends it.
    let result = command(
        &mut loaded,
        json!({"cmd": "sketch.redefine_plane", "sketch": "F3", "origin": "plane"}),
    );
    assert!(result["origin"].is_null(), "{result}");
    assert_eq!(feature_error(&loaded, "F3"), None);
    assert_origin(&loaded, "F3", [0.0, 0.0, 10.0]);
}
