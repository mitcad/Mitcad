// SPDX-License-Identifier: MIT
//! Keep Appearances of the joins of the other operation features
//! (mitcad#5765, after an extrusion's, mitcad#5763) with the mock kernel:
//! Revolve, Sweep, Loft, Pipe, Coil, Emboss, Rib, Web, Gear, Helix,
//! Thicken and Pulley. A join that merges a white and a black cube into
//! the white one keeps the black faces' look; a join into one body and the
//! option off (left out) change nothing; an edit turns it on, and the
//! preview shows the looks as the result will.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::test_support::{block, def, top_edge};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const WHITE: &str = "paint_white";
const BLACK: &str = "paint_black";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn uid(text: &str) -> BodyUid {
    text.parse().unwrap()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> String {
    let reply = command(doc, json!({"cmd": "add_feature", "def": value}));
    reply["uid"].as_str().expect("uid").to_owned()
}

/// A cube of `size` with its lowest corner at `corner`, a new body: its
/// feature's body.
fn cube(doc: &mut Document<MockKernel>, corner: [f64; 3], size: f64) -> String {
    let feature = add(
        doc,
        json!({"type": "box",
               "plane": {"type": "fixed", "origin": corner, "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
               "length": size, "width": size, "height": size, "operation": "new_body"}),
    );
    format!("{feature}.b0")
}

fn paint(doc: &mut Document<MockKernel>, body: &str, look: &str) {
    command(
        doc,
        json!({"cmd": "set_body_appearance", "uid": body, "appearance": look}),
    );
}

/// The first name of each face of a body, in the kernel's order.
fn faces(doc: &Document<MockKernel>, body: &str) -> Vec<String> {
    let shape = doc.body_shape(uid(body)).expect("the body");
    doc.kernel()
        .faces(shape)
        .unwrap()
        .into_iter()
        .map(|face| face.names[0].clone())
        .collect()
}

/// The `bodies` query's entry of a body.
fn body(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["uid"] == uid)
        .cloned()
        .unwrap_or_else(|| panic!("no body {uid}"))
}

/// The faces of a body the `bodies` query lists as keeping the look of the
/// body they came from: face -> (appearance, that body).
fn kept(doc: &Document<MockKernel>, uid: &str) -> BTreeMap<String, (String, String)> {
    body(doc, uid)["face_appearances"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| entry["kept"] == true)
        .map(|entry| {
            (
                entry["face"].as_str().unwrap().to_owned(),
                (
                    entry["appearance"].as_str().unwrap().to_owned(),
                    entry["from"].as_str().unwrap().to_owned(),
                ),
            )
        })
        .collect()
}

/// Each face in `faces` keeping `look` from `from`.
fn all(faces: &[String], look: &str, from: &str) -> BTreeMap<String, (String, String)> {
    faces
        .iter()
        .map(|face| (face.clone(), (look.to_owned(), from.to_owned())))
        .collect()
}

/// An empty design.
fn empty() -> Document<MockKernel> {
    Document::new(MockKernel::default())
}

/// `start` with a white 20 mm cube at the origin and a black one at
/// (10, 10, 10): they share the cube from 10 to 20.
fn white_and_black(start: fn() -> Document<MockKernel>) -> (Document<MockKernel>, String, String) {
    let mut doc = start();
    let white = cube(&mut doc, [0.0, 0.0, 0.0], 20.0);
    let black = cube(&mut doc, [10.0, 10.0, 10.0], 20.0);
    paint(&mut doc, &white, WHITE);
    paint(&mut doc, &black, BLACK);
    (doc, white, black)
}

/// `feature` (a join, its participants left out) joining `participants`,
/// with Keep Appearances on when `keep`.
fn joining(mut feature: Value, participants: &[&str], keep: bool) -> Value {
    feature["participants"] = json!(participants);
    if keep {
        feature["keep_appearances"] = json!(true);
    }
    feature
}

/// The cases of one feature: `tool` adds what the feature needs (sketches,
/// planes) to a design of `start` and the two cubes, and gives the
/// feature's definition as a join without participants.
fn joins_keep_looks(
    start: fn() -> Document<MockKernel>,
    tool: fn(&mut Document<MockKernel>) -> Value,
) {
    // Both cubes joined with the option on: the black faces merged into
    // the white body keep their look, the rest is the white body's.
    let (mut doc, white, black) = white_and_black(start);
    let black_faces = faces(&doc, &black);
    let value = tool(&mut doc);
    let kind = value["type"].as_str().unwrap().to_owned();
    let feature = add(&mut doc, joining(value.clone(), &[&white, &black], true));
    assert!(
        doc.body_shape(uid(&black)).is_none(),
        "{kind}: the black cube is merged into the white one"
    );
    assert_eq!(
        kept(&doc, &white),
        all(&black_faces, BLACK, &black),
        "{kind}"
    );
    assert!(
        kept(&doc, &white)
            .keys()
            .all(|face| !face.starts_with(&format!("{feature}:"))),
        "{kind}: the feature's own faces are the white body's"
    );
    assert_eq!(body(&doc, &white)["appearance"], WHITE, "{kind}");
    assert!(
        doc.to_json().contains("keep_appearances"),
        "{kind}: the option is saved"
    );

    // The preview shows the black faces' look as the result will.
    let (mut doc, white, black) = white_and_black(start);
    let value = tool(&mut doc);
    let preview = doc
        .preview_add(&def(joining(value, &[&white, &black], true)), None)
        .unwrap();
    let looks = preview
        .face_looks
        .get(&uid(&white))
        .unwrap_or_else(|| panic!("{kind}: the white body's face looks"));
    assert_eq!(looks.len(), black_faces.len(), "{kind}: {looks:?}");
    assert!(
        looks
            .iter()
            .all(|look| look.appearance == BLACK && look.kept_from == Some(uid(&black))),
        "{kind}: {looks:?}"
    );

    // A join into one body brings no other body's faces.
    let (mut doc, white, black) = white_and_black(start);
    let value = tool(&mut doc);
    add(&mut doc, joining(value, &[&white], true));
    assert!(doc.body_shape(uid(&black)).is_some(), "{kind}");
    assert!(kept(&doc, &white).is_empty(), "{kind}");

    // The option off (left out): as before, and not written.
    let (mut doc, white, black) = white_and_black(start);
    let value = tool(&mut doc);
    let feature = add(&mut doc, joining(value.clone(), &[&white, &black], false));
    assert!(doc.body_shape(uid(&black)).is_none(), "{kind}");
    assert!(
        body(&doc, &white).get("face_appearances").is_none(),
        "{kind}"
    );
    assert!(!doc.to_json().contains("keep_appearances"), "{kind}");

    // Turned on by an edit: the looks come.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": feature,
               "def": joining(value, &[&white, &black], true)}),
    );
    assert_eq!(
        kept(&doc, &white),
        all(&black_faces, BLACK, &black),
        "{kind}: edited"
    );
}

/// A new sketch on `plane`, its uid.
fn sketch_on(doc: &mut Document<MockKernel>, plane: &str) -> String {
    command(doc, json!({"cmd": "sketch.create", "plane": plane}))["uid"]
        .as_str()
        .expect("a sketch uid")
        .to_owned()
}

/// A circle of `diameter` at `center` in `sketch`, its region.
fn circle(doc: &mut Document<MockKernel>, sketch: &str, center: [f64; 2], diameter: f64) -> String {
    let made = command(
        doc,
        json!({"cmd": "sketch.add_circle", "sketch": sketch, "center": center,
               "diameter": diameter}),
    );
    made["region"].as_str().expect("a region").to_owned()
}

/// A line from `start` to `end` in `sketch`, its curve.
fn line(doc: &mut Document<MockKernel>, sketch: &str, start: [f64; 2], end: [f64; 2]) -> String {
    let made = command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": sketch, "start": start, "end": end}),
    );
    made["made"][0].as_str().expect("a curve").to_owned()
}

/// A circle of diameter 10 at (0, 50) on XY as a profile.
fn profile(doc: &mut Document<MockKernel>) -> Value {
    let sketch = sketch_on(doc, "xy");
    let region = circle(doc, &sketch, [0.0, 50.0], 10.0);
    json!([{"sketch": sketch, "region": region}])
}

#[test]
fn a_revolution_joining_several_bodies_keeps_their_looks() {
    joins_keep_looks(empty, |doc| {
        let profiles = profile(doc);
        json!({"type": "revolve", "profiles": profiles, "axis": "x",
               "extent": {"type": "full"}, "operation": "join"})
    });
}

#[test]
fn a_sweep_joining_several_bodies_keeps_their_looks() {
    joins_keep_looks(empty, |doc| {
        let path = sketch_on(doc, "xy");
        let along = line(doc, &path, [0.0, 0.0], [40.0, 0.0]);
        let sketch = sketch_on(doc, "yz");
        let region = circle(doc, &sketch, [0.0, 0.0], 10.0);
        json!({"type": "sweep", "profiles": [{"sketch": sketch, "region": region}],
               "path": {"sketch": path, "curves": [along]}, "operation": "join"})
    });
}

#[test]
fn a_loft_joining_several_bodies_keeps_their_looks() {
    joins_keep_looks(empty, |doc| {
        let start = sketch_on(doc, "yz");
        let first = circle(doc, &start, [0.0, 5.0], 4.0);
        let plane = add(
            doc,
            json!({"type": "construction_plane", "definition": {"type": "offset",
                   "plane": "yz", "distance": 50}}),
        );
        let end = sketch_on(doc, &plane);
        let second = circle(doc, &end, [0.0, 5.0], 4.0);
        json!({"type": "loft", "sections": [
                   {"type": "profile", "sketch": start, "region": first},
                   {"type": "profile", "sketch": end, "region": second}],
               "operation": "join"})
    });
}

#[test]
fn a_pipe_joining_several_bodies_keeps_their_looks() {
    joins_keep_looks(empty, |doc| {
        let path = sketch_on(doc, "xy");
        let along = line(doc, &path, [0.0, 0.0], [40.0, 0.0]);
        json!({"type": "pipe", "path": {"sketch": path, "curves": [along]}, "size": 8,
               "operation": "join"})
    });
}

#[test]
fn a_coil_joining_several_bodies_keeps_their_looks() {
    joins_keep_looks(empty, |_| {
        json!({"type": "coil", "plane": "xy", "diameter": 40,
               "helix": {"type": "revolutions_and_height", "revolutions": 4, "height": 30},
               "section_size": 4, "operation": "join"})
    });
}

#[test]
fn an_emboss_raised_into_several_bodies_keeps_their_looks() {
    // A raise (the default mode) is the emboss's join.
    joins_keep_looks(empty, |doc| {
        let profiles = profile(doc);
        json!({"type": "emboss", "profiles": profiles, "depth": 2})
    });
}

#[test]
fn a_rib_and_a_web_joining_several_bodies_keep_their_looks() {
    // Always joins: no operation of their own.
    joins_keep_looks(empty, |doc| wall(doc, "rib"));
    joins_keep_looks(empty, |doc| wall(doc, "web"));
}

/// A rib or web of a line on XY, 2 thick and 6 deep.
fn wall(doc: &mut Document<MockKernel>, kind: &str) -> Value {
    let sketch = sketch_on(doc, "xy");
    let curve = line(doc, &sketch, [0.0, 0.0], [40.0, 0.0]);
    json!({"type": kind, "curves": {"sketch": sketch, "curves": [curve]},
           "thickness": 2, "extent": {"type": "depth", "depth": 6}})
}

#[test]
fn a_gear_joining_several_bodies_keeps_their_looks() {
    joins_keep_looks(empty, |_| {
        json!({"type": "gear", "kind": "spur", "plane": "xy", "module": 2, "teeth": 20,
               "face_width": 10, "operation": "join"})
    });
}

#[test]
fn a_helix_joining_several_bodies_keeps_their_looks() {
    joins_keep_looks(empty, |doc| {
        let profiles = profile(doc);
        json!({"type": "helix", "profiles": profiles, "axis": "x", "pitch": 20,
               "revolutions": 2, "operation": "join"})
    });
}

/// Block (F2.b0) with a ruled surface (F3) 5 mm wide off its top edges:
/// the strip F3.b0, a surface body to thicken.
fn block_and_strip() -> Document<MockKernel> {
    let b = block();
    let mut doc = b.doc;
    let edges: Vec<String> = (0..4)
        .map(|i| top_edge(b.extrude, 1, &b.region, i).to_string())
        .collect();
    add(
        &mut doc,
        json!({"type": "ruled_surface", "body": b.body, "edges": edges,
               "face": format!("F2:end({})", b.region), "distance": 5, "mode": "tangent"}),
    );
    doc
}

#[test]
fn a_thickened_surface_joining_several_bodies_keeps_their_looks() {
    joins_keep_looks(
        block_and_strip,
        |_| json!({"type": "thicken", "bodies": ["F3.b0"], "thickness": 2, "operation": "join"}),
    );
}

#[test]
fn a_pulley_joining_several_bodies_keeps_their_looks() {
    joins_keep_looks(empty, |_| {
        json!({"type": "pulley", "kind": "toothed", "profile": "gt2_2mm", "plane": "xy",
               "teeth": 20, "belt_width": 6, "operation": "join"})
    });
}
