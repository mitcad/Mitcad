// SPDX-License-Identifier: MIT
//! Point at Body Center of Mass (mitcad#4148), with the mock kernel, whose
//! `mass_properties` (with `measures`) gives a shape's bounding box's
//! centre: the point stands at the body's volume centroid as the kernel
//! measures it, the same with and without a material; it follows an
//! upstream edit, a Move of the body and its component's occurrence
//! (through `links`); saving, reopening, undo and redo keep it; it is
//! projected into a sketch and is a point of a later axis and plane; a
//! surface body is refused in words and a body gone upstream breaks it.
//! The real kernel's centroids (a box, a revolved body, an irregular
//! plate) are `tools/cli/tests/point_body_center.json`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

const TOL: f64 = 1e-9;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    let answer = doc
        .query(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn xyz(value: &Value) -> [f64; 3] {
    std::array::from_fn(|k| {
        value[k]
            .as_f64()
            .unwrap_or_else(|| panic!("{value} is not a point"))
    })
}

#[track_caller]
fn assert_at(actual: [f64; 3], expected: [f64; 3]) {
    assert!(
        (0..3).all(|k| (actual[k] - expected[k]).abs() < TOL),
        "expected {expected:?}, got {actual:?}"
    );
}

/// A document whose kernel measures shapes (their boxes' centres), for the
/// point and for Physical Properties.
fn measuring() -> Document<MockKernel> {
    let doc = Document::new(MockKernel::default());
    measure(&doc);
    doc
}

fn measure(doc: &Document<MockKernel>) {
    doc.kernel().measures.set(true);
    doc.kernel().physical.set(true);
}

/// A box of `length` x 40 x 20 at the origin.
fn box_def(length: f64) -> Value {
    json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": length,
           "width": 40, "height": 20, "operation": "new_body"})
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    let added = command(doc, json!({"cmd": "add_feature", "def": def}));
    added["uid"].as_str().unwrap().to_owned()
}

fn status(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))
}

/// A point at the center of mass of `body`; its uid, after checking that
/// it evaluates.
fn add_center(doc: &mut Document<MockKernel>, body: &str) -> String {
    let uid = add(
        doc,
        json!({"type": "construction_point",
               "definition": {"type": "body_center", "body": {"body": body}}}),
    );
    let feature = status(doc, &uid);
    assert_eq!(feature["status"], "ok", "{feature}");
    uid
}

/// Where a construction point is.
fn point(doc: &Document<MockKernel>, uid: &str) -> [f64; 3] {
    let datum = query(doc, json!({"query": "datum", "uid": uid}));
    assert_eq!(datum["type"], "point", "{datum}");
    xyz(&datum["point"])
}

/// The body's center of mass as Physical Properties gives it.
fn center_of_mass(doc: &Document<MockKernel>, body: &str) -> [f64; 3] {
    let properties = query(doc, json!({"query": "properties", "bodies": [body]}));
    xyz(&properties["bodies"][0]["center_of_mass"])
}

#[test]
fn a_point_at_a_bodys_center_of_mass_follows_the_body() {
    let mut doc = measuring();
    let block = add(&mut doc, box_def(60.0));
    let body = format!("{block}.b0");
    let center = add_center(&mut doc, &body);
    assert_at(point(&doc, &center), [30.0, 20.0, 10.0]);
    assert_at(point(&doc, &center), center_of_mass(&doc, &body));
    // Uniform density: a material changes nothing.
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": body, "material": "abs"}),
    );
    assert_at(point(&doc, &center), [30.0, 20.0, 10.0]);
    // An upstream edit: the box 80 long.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": block, "def": box_def(80.0)}),
    );
    assert_at(point(&doc, &center), [40.0, 20.0, 10.0]);
    // A Move of the body before the point (the marker after the box), then
    // the marker at the end again (after the three features).
    command(&mut doc, json!({"cmd": "set_marker", "position": 1}));
    add(
        &mut doc,
        json!({"type": "move", "bodies": [body],
               "transform": {"type": "translate_xyz", "x": 100, "y": 0, "z": 5}}),
    );
    command(&mut doc, json!({"cmd": "set_marker", "position": 3}));
    assert_eq!(status(&doc, &center)["status"], "ok");
    assert_at(point(&doc, &center), [140.0, 20.0, 15.0]);
    assert_at(point(&doc, &center), center_of_mass(&doc, &body));

    // Saved and opened again: the same definition and point.
    let saved = doc.to_json();
    assert!(saved.contains("\"body_center\""), "{saved}");
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    measure(&loaded);
    loaded.recompute();
    assert_eq!(loaded.to_json(), saved);
    assert_at(point(&loaded, &center), [140.0, 20.0, 15.0]);
}

#[test]
fn a_point_at_a_bodys_center_of_mass_is_one_undo_step() {
    let mut doc = measuring();
    let block = add(&mut doc, box_def(60.0));
    let center = add_center(&mut doc, &format!("{block}.b0"));
    command(&mut doc, json!({"cmd": "undo"}));
    let undone = doc.to_json();
    assert!(!undone.contains("\"body_center\""), "{undone}");
    command(&mut doc, json!({"cmd": "redo"}));
    assert_at(point(&doc, &center), [30.0, 20.0, 10.0]);
}

#[test]
fn a_point_at_a_bodys_center_of_mass_is_a_point_for_sketches_axes_and_planes() {
    let mut doc = measuring();
    let block = add(&mut doc, box_def(60.0));
    let center = add_center(&mut doc, &format!("{block}.b0"));
    // Projected into a sketch on XY: a projected point at (30, 20) that
    // follows the body.
    let sketch = command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let sketch = sketch["uid"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": sketch, "source": {"datum": center},
               "linked": true}),
    );
    let projected = |doc: &Document<MockKernel>| {
        let s = query(doc, json!({"query": "sketch", "uid": sketch}));
        let points: Vec<Value> = s["entities"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["type"] == "point")
            .cloned()
            .collect();
        assert_eq!(points.len(), 1, "{s}");
        [
            points[0]["at"][0].as_f64().unwrap(),
            points[0]["at"][1].as_f64().unwrap(),
            0.0,
        ]
    };
    assert_at(projected(&doc), [30.0, 20.0, 0.0]);
    // An axis from the origin through it and a plane parallel to XY
    // through it.
    let axis = add(
        &mut doc,
        json!({"type": "construction_axis",
               "definition": {"type": "two_points", "point1": "origin", "point2": center}}),
    );
    let plane = add(
        &mut doc,
        json!({"type": "construction_plane",
               "definition": {"type": "offset_through_point", "plane": "xy", "point": center}}),
    );
    let datum =
        |doc: &Document<MockKernel>, uid: &str| query(doc, json!({"query": "datum", "uid": uid}));
    let length = (30.0f64 * 30.0 + 20.0 * 20.0 + 10.0 * 10.0).sqrt();
    assert_at(
        xyz(&datum(&doc, &axis)["direction"]),
        [30.0 / length, 20.0 / length, 10.0 / length],
    );
    assert!((xyz(&datum(&doc, &plane)["origin"])[2] - 10.0).abs() < TOL);
    // The body changes upstream: the sketch's point, the axis and the
    // plane follow.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": block, "def": {"type": "box", "plane": "xy",
               "corner": [0, 0], "length": 60, "width": 40, "height": 40,
               "operation": "new_body"}}),
    );
    assert_at(projected(&doc), [30.0, 20.0, 0.0]);
    assert!((xyz(&datum(&doc, &plane)["origin"])[2] - 20.0).abs() < TOL);
    let length = (30.0f64 * 30.0 + 20.0 * 20.0 + 20.0 * 20.0).sqrt();
    assert_at(
        xyz(&datum(&doc, &axis)["direction"]),
        [30.0 / length, 20.0 / length, 20.0 / length],
    );
}

#[test]
fn a_point_at_the_center_of_mass_of_another_components_body_follows_its_occurrence() {
    let mut doc = measuring();
    let (_, occurrence) = doc
        .create_component(
            Some("Plate"),
            Transform::translation([0.0, 0.0, 50.0]),
            true,
        )
        .unwrap();
    let block = add(&mut doc, box_def(60.0));
    let body = format!("{block}.b0");
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let mut links = serde_json::Map::new();
    links.insert(body.clone(), json!({"source": occurrence.to_string()}));
    let links = Value::Object(links);
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_point",
               "definition": {"type": "body_center", "body": {"body": body}},
               "links": links}}),
    );
    let center = added["uid"].as_str().unwrap().to_owned();
    let feature = status(&doc, &center);
    assert_eq!(feature["status"], "ok", "{feature}");
    assert_eq!(feature["def"]["links"], links, "the link is kept");
    assert_at(point(&doc, &center), [30.0, 20.0, 60.0]);
    // The occurrence moves: the point follows.
    doc.set_occurrence_transform(occurrence, Transform::translation([10.0, 0.0, 50.0]), false)
        .unwrap();
    assert_at(point(&doc, &center), [40.0, 20.0, 60.0]);
    // Saved and opened again.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    measure(&loaded);
    loaded.recompute();
    assert_at(point(&loaded, &center), [40.0, 20.0, 60.0]);
}

/// Sketch1's 60 x 40 rectangle extruded 20 (`test_support::block`): the
/// point follows when the sketch's dimensions change.
#[test]
fn a_point_at_a_bodys_center_of_mass_follows_an_edit_of_its_sketch() {
    let mut b = mitcad_model::test_support::block();
    measure(&b.doc);
    let body = b.body.to_string();
    let center = add_center(&mut b.doc, &body);
    let before = point(&b.doc, &center);
    assert_at(before, [30.0, 20.0, 10.0]);
    assert_at(before, center_of_mass(&b.doc, &body));
    // Both of the rectangle's dimensions 80 (where the solver keeps the
    // rectangle is its own matter): the point moves with the body's center
    // of mass, still halfway up.
    b.doc.set_parameter("d1", 80.0).unwrap();
    b.doc.set_parameter("d2", 80.0).unwrap();
    assert_eq!(status(&b.doc, &center)["status"], "ok");
    let after = point(&b.doc, &center);
    assert!(
        (0..2).any(|k| (after[k] - before[k]).abs() > 1.0),
        "{before:?} -> {after:?}"
    );
    assert!((after[2] - 10.0).abs() < TOL, "{after:?}");
    assert_at(after, center_of_mass(&b.doc, &body));
}

#[test]
fn a_point_at_a_bodys_center_of_mass_needs_a_solid_body() {
    let mut b = mitcad_model::test_support::block();
    b.doc.kernel().measures.set(true);
    let region = b.region.to_string();
    let sheet = add(
        &mut b.doc,
        json!({"type": "extrude", "profiles": [{"sketch": b.sketch.to_string(), "region": region}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body",
               "surface": true}),
    );
    let uid = add(
        &mut b.doc,
        json!({"type": "construction_point",
               "definition": {"type": "body_center", "body": {"body": format!("{sheet}.b0")}}}),
    );
    let feature = status(&b.doc, &uid);
    assert_ne!(feature["status"], "ok", "{feature}");
    let error = feature["error"].to_string();
    assert!(error.contains("needs a solid body"), "{feature}");
    // Not a body: refused before it is added.
    let refused = b
        .doc
        .command(
            &json!({"cmd": "add_feature", "def": {"type": "construction_point",
                    "definition": {"type": "body_center", "body": "origin"}}})
            .to_string(),
        )
        .map(|r| panic!("a point is no body: {r}"))
        .unwrap_err()
        .to_string();
    assert!(refused.contains("is not a solid body"), "{refused}");
}

#[test]
fn a_point_at_the_center_of_mass_of_a_body_gone_upstream_is_broken() {
    let mut doc = measuring();
    let block = add(&mut doc, box_def(60.0));
    let body = format!("{block}.b0");
    let center = add_center(&mut doc, &body);
    // The body removed before the point.
    command(&mut doc, json!({"cmd": "set_marker", "position": 1}));
    add(&mut doc, json!({"type": "remove_body", "bodies": [body]}));
    command(&mut doc, json!({"cmd": "set_marker", "position": 3}));
    let feature = status(&doc, &center);
    assert_eq!(feature["status"], "error", "{feature}");
}
