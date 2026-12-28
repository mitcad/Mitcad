// SPDX-License-Identifier: MIT
//! Replace Component (mitcad#2640) with the mock kernel: a linked Bracket
//! (two blocks, A and B) held by two joints, one on a face of each block,
//! replaced through `replace_component`:
//!
//! - by an edited copy whose faces have the same names (block B taller):
//!   both joints stay, on the replacement's faces of the same names, and
//!   the replacement takes the name Bracket;
//! - by a design without block A: the joint on B finds B's face at the
//!   same place, the one on A finds nothing, stays (marked) and is
//!   reported;
//! - in all instances (two occurrences, both replaced, the old component
//!   gone) and in one (the other keeps the old component);
//! - undone and redone as one step;
//! - by another component of the design, and refused while that one is
//!   made after the joints.
//!
//! And (mitcad#2677):
//!
//! - a joint on a vertex the replacement renamed but kept in place stays
//!   joined, by place;
//! - a sketch's projection of the old component's face is re-pointed to
//!   the replacement's face, in This one and in All occurrences; one
//!   without a match stays, marked, and is listed;
//! - a library part chosen in a row other than its default, or with an
//!   open table's options, is inserted so.
//!
//! And (mitcad#2707):
//!
//! - a projection of a sketch the replacement has no counterpart for stays,
//!   marked on a face of the replacement no face is, and is listed, in
//!   This one and in All occurrences;
//! - in This one, a sketch projecting the component through both
//!   occurrences has the projection through the occurrence replaced
//!   re-pointed and the other kept;
//! - a sketch on a face of a derived body follows the derive to the
//!   replacement's body and still builds;
//! - a derive of a body the replacement does not have fails in words, and
//!   the design reads back.
//!
//! And (mitcad#7094): a projection that sees the face in a saved Position is
//! re-pointed, else marked and listed, as any other, and keeps the Position.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::features::{FeatureDef, GeomRef, SketchPlane};
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::VertexName;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    command(doc, cmd).unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// A block of 10 × 10 × `height` with its corner at (`x`, 0, 0) in the
/// active component: its body.
fn block(doc: &mut Document<MockKernel>, x: f64, height: f64) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [x, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], height, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

/// A bracket design: block A at the origin (unless left out) and block B,
/// `height` high, at x = 20.
fn bracket(height: f64, with_a: bool) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    if with_a {
        block(&mut doc, 0.0, 5.0);
    }
    block(&mut doc, 20.0, height);
    doc
}

/// Bracket.mitcad, and Bracket_v2.mitcad as `v2`, in a folder of their
/// own.
fn saved(name: &str, v2: &Document<MockKernel>) -> PathBuf {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    std::fs::write(dir.join("Bracket.mitcad"), bracket(5.0, true).to_json()).unwrap();
    std::fs::write(dir.join("Bracket_v2.mitcad"), v2.to_json()).unwrap();
    dir
}

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// Bracket.mitcad inserted linked: its component and occurrence.
fn insert(doc: &mut Document<MockKernel>, dir: &Path) -> (ComponentUid, OccurrenceUid) {
    let reply = run(
        doc,
        json!({"cmd": "insert_component", "path": "Bracket.mitcad", "base": base(dir)}),
    );
    (
        reply["component"].as_str().unwrap().parse().unwrap(),
        reply["occurrence"].as_str().unwrap().parse().unwrap(),
    )
}

/// The bodies of a component in order.
fn bodies(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<BodyUid> {
    let mut bodies = doc.component_bodies(component);
    bodies.sort();
    bodies
}

/// The first face of a body, given the surface `surface` in the mock.
fn first_face(doc: &Document<MockKernel>, body: BodyUid, surface: SurfaceGeometry) -> String {
    let face = doc.body_shape(body).unwrap().faces[0].to_string();
    doc.kernel()
        .surfaces
        .borrow_mut()
        .insert(face.clone(), surface);
    face
}

/// The surface the mock gives `F<n>:import(<index>)` for every feature
/// after `after`: the faces of a replacement inserted later.
fn later_surface(
    doc: &Document<MockKernel>,
    after: FeatureUid,
    index: u32,
    surface: SurfaceGeometry,
) {
    let mut surfaces = doc.kernel().surfaces.borrow_mut();
    for n in after.0 + 1..after.0 + 80 {
        surfaces.insert(format!("F{n}:import({index})"), surface.clone());
    }
}

fn plane(origin: [f64; 3], normal: [f64; 3]) -> SurfaceGeometry {
    SurfaceGeometry::Plane { origin, normal }
}

/// A rigid joint of the root from a face of `occurrence` to a point.
fn joint(
    doc: &mut Document<MockKernel>,
    occurrence: OccurrenceUid,
    body: BodyUid,
    face: &str,
    point: [f64; 3],
) -> FeatureUid {
    let reply = run(
        doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": occurrence.to_string(),
                     "geometry": {"body": body, "face": face}},
               "b": {"geometry": {"point": point}}}),
    );
    reply["uid"].as_str().unwrap().parse().unwrap()
}

/// A joint's side a: its occurrence path and its geometry.
fn side_a(doc: &Document<MockKernel>, uid: FeatureUid) -> (String, GeomRef) {
    let entry = doc
        .features()
        .find(|f| f.uid == uid)
        .unwrap_or_else(|| panic!("{uid} was deleted"));
    match &entry.def {
        FeatureDef::Joint(joint) => (joint.a.occurrence.to_string(), joint.a.geometry.clone()),
        other => panic!("{uid} is no joint: {other:?}"),
    }
}

fn face_of(geometry: &GeomRef) -> (BodyUid, String) {
    match geometry {
        GeomRef::Face { body, face } => (*body, face.to_string()),
        other => panic!("not a face: {other:?}"),
    }
}

/// The linked base feature of a component.
fn link_feature(doc: &Document<MockKernel>, component: ComponentUid) -> FeatureUid {
    doc.assembly()
        .component(component)
        .and_then(|c| c.link.as_ref())
        .map(|l| l.feature)
        .expect("a linked component")
}

fn component_of(reply: &Value) -> ComponentUid {
    reply["component"].as_str().unwrap().parse().unwrap()
}

#[test]
fn an_edited_copy_with_the_same_face_names_keeps_both_joints() {
    let dir = saved("2640-edited", &bracket(8.0, true));
    let mut doc = Document::new(MockKernel::default());
    let (old, occurrence) = insert(&mut doc, &dir);
    let [a, b] = bodies(&doc, old)[..] else {
        panic!("two bodies");
    };
    let face_a = first_face(&doc, a, plane([5.0, 5.0, 0.0], [0.0, 0.0, -1.0]));
    let face_b = first_face(&doc, b, plane([25.0, 5.0, 5.0], [0.0, 0.0, 1.0]));
    let first = joint(&mut doc, occurrence, a, &face_a, [5.0, 5.0, 0.0]);
    let second = joint(&mut doc, occurrence, b, &face_b, [25.0, 5.0, 5.0]);
    let old_feature = link_feature(&doc, old);

    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "path": "Bracket_v2.mitcad", "base": base(&dir)}),
    );
    assert_eq!(reply["unmatched"], 0, "{reply}");
    let references = reply["references"].as_array().unwrap();
    assert_eq!(references.len(), 2, "{reply}");
    for r in references {
        assert_eq!(r["matched"], "name", "{reply}");
    }
    // The replacement of the same kind takes the old one's name; the old
    // component went.
    let new = component_of(&reply);
    assert_eq!(reply["name"], "Bracket");
    assert_eq!(reply["removed"], true);
    assert!(!doc.assembly().exists(old));
    assert_eq!(
        doc.assembly().occurrence(occurrence).unwrap().component,
        new
    );
    // Both joints stay, on the faces of the same names.
    let new_feature = link_feature(&doc, new);
    let renamed = |face: &str| face.replace(&format!("{old_feature}:"), &format!("{new_feature}:"));
    for (uid, face, index) in [(first, &face_a, 0), (second, &face_b, 1)] {
        let (path, geometry) = side_a(&doc, uid);
        assert_eq!(path, occurrence.to_string());
        assert_eq!(
            face_of(&geometry),
            (BodyUid::new(new_feature, index), renamed(face))
        );
    }
}

#[test]
fn a_replacement_without_the_matching_block_breaks_one_joint_and_reports_it() {
    let dir = saved("2640-without", &bracket(5.0, false));
    let mut doc = Document::new(MockKernel::default());
    let (old, occurrence) = insert(&mut doc, &dir);
    let [a, b] = bodies(&doc, old)[..] else {
        panic!("two bodies");
    };
    let face_a = first_face(&doc, a, plane([5.0, 5.0, 0.0], [0.0, 0.0, -1.0]));
    let top_b = plane([25.0, 5.0, 5.0], [0.0, 0.0, 1.0]);
    let face_b = first_face(&doc, b, top_b.clone());
    // The replacement's one body is block B: its first face at B's place.
    later_surface(&doc, link_feature(&doc, old), 0, top_b);
    let on_a = joint(&mut doc, occurrence, a, &face_a, [5.0, 5.0, 0.0]);
    let on_b = joint(&mut doc, occurrence, b, &face_b, [25.0, 5.0, 5.0]);

    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "path": "Bracket_v2.mitcad", "base": base(&dir)}),
    );
    assert_eq!(reply["unmatched"], 1, "{reply}");
    let references = reply["references"].as_array().unwrap();
    let row = |uid: FeatureUid| {
        references
            .iter()
            .find(|r| r["feature"] == uid.to_string())
            .unwrap_or_else(|| panic!("{uid} not reported: {reply}"))
    };
    assert_eq!(row(on_b)["matched"], "geometry", "{reply}");
    assert_eq!(row(on_a)["matched"], Value::Null, "{reply}");
    let message = row(on_a)["message"].as_str().unwrap();
    assert!(message.contains("no face that matches it"), "{message}");
    // In words: no ids in the message.
    assert!(!message.contains("import("), "{message}");
    let new = component_of(&reply);
    let new_feature = link_feature(&doc, new);
    // The joint on B is on the replacement's face at B's place.
    let (_, geometry) = side_a(&doc, on_b);
    assert_eq!(
        face_of(&geometry),
        (
            BodyUid::new(new_feature, 0),
            format!("{new_feature}:import(0)")
        )
    );
    // The joint on A stays, marked: on a face no face of the replacement
    // is, which names the face it had.
    let (path, geometry) = side_a(&doc, on_a);
    assert_eq!(path, occurrence.to_string());
    let (body, face) = face_of(&geometry);
    assert_eq!(body, BodyUid::new(new_feature, 0));
    assert_eq!(face, format!("{new_feature}:replaced({face_a})"));
}

#[test]
fn all_instances_replaces_both_occurrences_and_this_one_only_its_own() {
    let dir = saved("2640-instances", &bracket(8.0, true));
    let mut doc = Document::new(MockKernel::default());
    let (old, first) = insert(&mut doc, &dir);
    let copied = run(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": first.to_string(),
               "transform": {"translation": [0.0, 50.0, 0.0]}}),
    );
    let second: OccurrenceUid = copied["occurrence"].as_str().unwrap().parse().unwrap();
    let placed = |doc: &Document<MockKernel>, o: OccurrenceUid| {
        doc.assembly().occurrence(o).unwrap().transform
    };
    let at_second = placed(&doc, second);

    // This One: the other keeps the old component.
    let mut one = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    let reply = run(
        &mut one,
        json!({"cmd": "replace_component", "occurrence": second.to_string(), "all": false,
               "path": "Bracket_v2.mitcad", "base": base(&dir)}),
    );
    let new = component_of(&reply);
    assert_eq!(reply["removed"], false);
    assert_eq!(reply["name"], "Bracket_v2");
    assert_eq!(reply["occurrences"], json!([second.to_string()]));
    assert_eq!(one.assembly().occurrence(first).unwrap().component, old);
    assert_eq!(one.assembly().occurrence(second).unwrap().component, new);
    assert_eq!(one.assembly().occurrence_name(second), "Bracket_v2:1");
    assert_eq!(placed(&one, second), at_second);

    // All Instances: both, at their places; the old component goes.
    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": second.to_string(),
               "path": "Bracket_v2.mitcad", "base": base(&dir)}),
    );
    let new = component_of(&reply);
    assert_eq!(reply["removed"], true);
    assert_eq!(
        reply["occurrences"],
        json!([first.to_string(), second.to_string()])
    );
    for o in [first, second] {
        assert_eq!(doc.assembly().occurrence(o).unwrap().component, new);
    }
    assert_eq!(placed(&doc, second), at_second);
    assert!(!doc.assembly().exists(old));
    assert_eq!(doc.assembly().occurrences_of(new).count(), 2);
}

#[test]
fn a_replacement_is_one_undo_step_and_redoes() {
    let dir = saved("2640-undo", &bracket(8.0, true));
    let mut doc = Document::new(MockKernel::default());
    let (old, occurrence) = insert(&mut doc, &dir);
    let a = bodies(&doc, old)[0];
    let face = first_face(&doc, a, plane([5.0, 5.0, 0.0], [0.0, 0.0, -1.0]));
    let uid = joint(&mut doc, occurrence, a, &face, [5.0, 5.0, 0.0]);
    let depth = doc.undo_depth();
    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "path": "Bracket_v2.mitcad", "base": base(&dir)}),
    );
    let new = component_of(&reply);
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(doc.undo_label(), Some("Replace Bracket with Bracket_v2"));
    let replaced = side_a(&doc, uid);

    run(&mut doc, json!({"cmd": "undo"}));
    assert!(doc.assembly().exists(old));
    assert!(!doc.assembly().exists(new));
    assert_eq!(
        doc.assembly().occurrence(occurrence).unwrap().component,
        old
    );
    assert_eq!(face_of(&side_a(&doc, uid).1), (a, face.clone()));

    run(&mut doc, json!({"cmd": "redo"}));
    assert!(!doc.assembly().exists(old));
    assert_eq!(
        doc.assembly().occurrence(occurrence).unwrap().component,
        new
    );
    assert_eq!(side_a(&doc, uid), replaced);
}

/// Old and New, each a block in a component of its own placed in the
/// root, New made before the joint on Old when `new_first`.
fn two_components(new_first: bool) -> (Document<MockKernel>, OccurrenceUid, FeatureUid) {
    let mut doc = Document::new(MockKernel::default());
    let make = |doc: &mut Document<MockKernel>, name: &str| {
        let (_, occurrence) = doc
            .create_component(Some(name), Transform::IDENTITY, true)
            .unwrap();
        let body = block(doc, 0.0, 5.0);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        (occurrence, body)
    };
    let (old, body) = make(&mut doc, "Old");
    if new_first {
        make(&mut doc, "New");
    }
    let face = doc.body_shape(body).unwrap().faces[0].to_string();
    let uid = joint(&mut doc, old, body, &face, [0.0, 0.0, 0.0]);
    if !new_first {
        make(&mut doc, "New");
    }
    (doc, old, uid)
}

#[test]
fn another_component_of_the_design_takes_the_joint_when_it_is_made_before_it() {
    let (mut doc, occurrence, uid) = two_components(true);
    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "with": "New"}),
    );
    assert_eq!(reply["name"], "New");
    assert_eq!(reply["unmatched"], 0, "{reply}");
    let new = component_of(&reply);
    assert_eq!(doc.assembly().occurrences_of(new).count(), 2);
    // The joint is on New's body now.
    let (body, _) = face_of(&side_a(&doc, uid).1);
    assert_eq!(
        doc.features()
            .find(|f| f.uid == body.feature)
            .unwrap()
            .component,
        new
    );

    // Made after the joint: refused, nothing changed.
    let (mut late, occurrence, _) = two_components(false);
    let before = late.to_json();
    let error = command(
        &mut late,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "with": "New"}),
    )
    .unwrap_err();
    assert!(error.contains("is made after"), "{error}");
    assert_eq!(late.to_json(), before);
}

// Vertices by place, other features' picks and library rows (mitcad#2677).

/// `text` with the feature `from` of its faces' names as `to`.
fn renamed(text: &str, from: FeatureUid, to: FeatureUid) -> String {
    text.replace(&format!("{from}:"), &format!("{to}:"))
}

#[test]
fn a_joint_on_a_vertex_the_replacement_renamed_in_place_stays_joined() {
    let dir = saved("2677-vertex", &bracket(8.0, true));
    let mut doc = Document::new(MockKernel::default());
    let (old, occurrence) = insert(&mut doc, &dir);
    let a = bodies(&doc, old)[0];
    let faces: Vec<_> = doc.body_shape(a).unwrap().faces.clone();
    assert!(faces.len() >= 4, "{faces:?}");
    let corner = [0.0, 0.0, 0.0];
    let vertex = VertexName::new(faces[..3].iter().cloned())
        .unwrap()
        .to_string();
    let old_feature = link_feature(&doc, old);
    {
        let mut points = doc.kernel().vertex_points.borrow_mut();
        points.insert(vertex.clone(), corner);
        // The replacement names the corner after other faces: its vertex
        // of the old name is nowhere, the renamed one at the same place.
        for n in old_feature.0 + 1..old_feature.0 + 80 {
            let other = VertexName::new(faces[1..4].iter().map(|f| {
                renamed(&f.to_string(), old_feature, FeatureUid(n))
                    .parse()
                    .unwrap()
            }))
            .unwrap();
            points.insert(other.to_string(), corner);
        }
    }
    let reply = run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": occurrence.to_string(),
                     "geometry": {"body": a, "vertex": vertex}},
               "b": {"geometry": {"point": corner}}}),
    );
    let uid: FeatureUid = reply["uid"].as_str().unwrap().parse().unwrap();

    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "path": "Bracket_v2.mitcad", "base": base(&dir)}),
    );
    assert_eq!(reply["unmatched"], 0, "{reply}");
    let references = reply["references"].as_array().unwrap();
    assert_eq!(references.len(), 1, "{reply}");
    assert_eq!(references[0]["matched"], "geometry", "{reply}");
    assert!(
        references[0]["message"]
            .as_str()
            .unwrap()
            .contains("point at the same place"),
        "{reply}"
    );
    // On the replacement's vertex at the corner, of its new name.
    let new_feature = link_feature(&doc, component_of(&reply));
    let expected = VertexName::new(faces[1..4].iter().map(|f| {
        renamed(&f.to_string(), old_feature, new_feature)
            .parse()
            .unwrap()
    }))
    .unwrap();
    let (path, geometry) = side_a(&doc, uid);
    assert_eq!(path, occurrence.to_string());
    assert_eq!(
        geometry,
        GeomRef::Vertex {
            body: BodyUid::new(new_feature, 0),
            vertex: expected
        }
    );
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A sketch of the root projecting `face` of `body` where `occurrence`
/// places it: its uid.
fn projection(
    doc: &mut Document<MockKernel>,
    occurrence: OccurrenceUid,
    body: BodyUid,
    face: &str,
) -> FeatureUid {
    *doc.kernel().curves.borrow_mut() = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]
        .iter()
        .zip([[10.0, 0.0], [10.0, 10.0], [0.0, 10.0], [0.0, 0.0]])
        .map(|(a, b)| Curve3::Line {
            start: [a[0], a[1], 5.0],
            end: [b[0], b[1], 5.0],
        })
        .collect();
    let sketch: FeatureUid = run(doc, json!({"cmd": "sketch.create"}))["uid"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    run(
        doc,
        json!({"cmd": "sketch.project", "sketch": sketch, "source": face, "body": body,
               "linked": true, "occurrence": occurrence.to_string()}),
    );
    sketch
}

/// A sketch's first projection: its source, body and link.
fn projected(doc: &Document<MockKernel>, sketch: FeatureUid) -> (Value, Value, Value) {
    let s = query(doc, json!({"query": "sketch", "uid": sketch}));
    let p = &s["projections"][0];
    (p["source"].clone(), p["body"].clone(), p["link"].clone())
}

/// The row of the answer's references for a feature.
fn row_of(reply: &Value, uid: FeatureUid) -> Value {
    reply["references"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["feature"] == uid.to_string())
        .unwrap_or_else(|| panic!("{uid} not reported: {reply}"))
        .clone()
}

#[test]
fn a_projection_of_the_old_component_follows_to_the_replacement_in_both_modes() {
    let dir = saved("2677-projection", &bracket(8.0, true));
    let mut doc = Document::new(MockKernel::default());
    let (old, first) = insert(&mut doc, &dir);
    let copied = run(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": first.to_string(),
               "transform": {"translation": [0.0, 50.0, 0.0]}}),
    );
    let second: OccurrenceUid = copied["occurrence"].as_str().unwrap().parse().unwrap();
    let b = bodies(&doc, old)[1];
    let face_b = doc.body_shape(b).unwrap().faces[0].to_string();
    let sketch = projection(&mut doc, second, b, &face_b);
    let old_feature = link_feature(&doc, old);
    let (_, _, link) = projected(&doc, sketch);

    for all in [false, true] {
        let mut copy = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
        copy.kernel()
            .curves
            .borrow_mut()
            .clone_from(&doc.kernel().curves.borrow());
        copy.recompute();
        let reply = run(
            &mut copy,
            json!({"cmd": "replace_component", "occurrence": second.to_string(), "all": all,
                   "path": "Bracket_v2.mitcad", "base": base(&dir)}),
        );
        assert_eq!(reply["unmatched"], 0, "{reply}");
        let row = row_of(&reply, sketch);
        assert_eq!(row["matched"], "name", "{reply}");
        assert_eq!(row["slot"], "projections 1", "{reply}");
        let new_feature = link_feature(&copy, component_of(&reply));
        // On the replacement's face of the same name, through the same
        // occurrence.
        let (source, body, now) = projected(&copy, sketch);
        assert_eq!(
            source,
            renamed(&face_b, old_feature, new_feature),
            "all: {all}"
        );
        assert_eq!(body, BodyUid::new(new_feature, 1).to_string(), "all: {all}");
        assert_eq!(now, link, "all: {all}");
        assert_eq!(
            copy.status(sketch)
                .and_then(|s| s.error().map(ToString::to_string)),
            None
        );
        // This one: the other occurrence keeps the old component.
        assert_eq!(
            copy.assembly().occurrence(first).unwrap().component == old,
            !all
        );
    }
}

#[test]
fn a_projection_without_a_match_stays_marked_and_is_listed() {
    let dir = saved("2677-unmatched", &bracket(5.0, false));
    let mut doc = Document::new(MockKernel::default());
    let (old, occurrence) = insert(&mut doc, &dir);
    let [a, _] = bodies(&doc, old)[..] else {
        panic!("two bodies");
    };
    // Block A's face is round; the replacement (block B alone) has a flat
    // face of that name: no match by name, none by place.
    let face_a = first_face(
        &doc,
        a,
        SurfaceGeometry::Cylinder {
            origin: [5.0, 5.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radius: 2.0,
        },
    );
    later_surface(
        &doc,
        link_feature(&doc, old),
        0,
        plane([25.0, 5.0, 5.0], [0.0, 0.0, 1.0]),
    );
    let sketch = projection(&mut doc, occurrence, a, &face_a);

    // All occurrences: the old component goes, the sketch stays.
    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "path": "Bracket_v2.mitcad", "base": base(&dir)}),
    );
    assert_eq!(reply["removed"], true, "{reply}");
    assert_eq!(reply["unmatched"], 1, "{reply}");
    let row = row_of(&reply, sketch);
    assert_eq!(row["matched"], Value::Null, "{reply}");
    let message = row["message"].as_str().unwrap();
    assert!(message.contains("no face that matches it"), "{message}");
    assert!(!message.contains("import("), "{message}");
    assert!(doc.features().any(|f| f.uid == sketch));
    // Marked: on a face no face of the replacement is, which names the
    // face it had.
    let new_feature = link_feature(&doc, component_of(&reply));
    let (source, body, _) = projected(&doc, sketch);
    assert_eq!(source, format!("{new_feature}:replaced({face_a})"));
    assert_eq!(body, BodyUid::new(new_feature, 0).to_string());
}

const V1: &str = "1111111111111111111111111111111111111111";

/// A board `Length` long (50 mm to 300 mm by 10 mm, an open table's
/// option) with the rows Short (100 mm, the default) and Long (200 mm).
fn board() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Length", "expression": "100 mm",
               "min": "50 mm", "max": "300 mm", "step": "10 mm"}),
    );
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(
        &mitcad_model::test_support::def(
            json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                   "extent": {"type": "distance", "distance": "Length"},
                   "operation": "new_body"}),
        ),
        None,
    )
    .unwrap();
    run(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Length"], "default": "Short",
            "rows": [{"name": "Short", "values": {"Length": "100 mm"}},
                     {"name": "Long", "values": {"Length": "200 mm"}}]}}),
    );
    doc
}

/// The library in memory: the board at one version.
struct Boards {
    text: String,
}

impl LinkResolver for Boards {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        if request.rev != V1 {
            return Err(format!("version {} is not here", request.rev));
        }
        Ok(LibrarySource {
            text: self.text.clone(),
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-boards".to_owned(),
            url: "https://example.org/boards.git".to_owned(),
            library_name: "Test boards".to_owned(),
            component: request.component.clone(),
            authors: vec!["Board makers".to_owned()],
            path: "boards/board.mitcad".to_owned(),
            name: "Board".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: String::new(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: Default::default(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

fn board_part(config: Option<&str>) -> Value {
    let mut part = json!({"id": "test-boards", "url": "https://example.org/boards.git",
                          "rev": V1, "component": "board"});
    if let Some(config) = config {
        part["config"] = json!(config);
    }
    part
}

/// A design with the board inserted in its default row: its occurrence.
fn with_board() -> (Document<MockKernel>, OccurrenceUid) {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Boards {
        text: board().to_json(),
    })));
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "library": board_part(None)}),
    );
    let occurrence = reply["occurrence"].as_str().unwrap().parse().unwrap();
    (doc, occurrence)
}

#[test]
fn a_library_part_replaces_in_the_row_and_with_the_options_chosen() {
    // Another row than the default.
    let (mut doc, occurrence) = with_board();
    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "library": board_part(Some("Long"))}),
    );
    let new = component_of(&reply);
    let library = doc
        .assembly()
        .component(new)
        .and_then(|c| c.library.clone())
        .expect("a library part");
    assert_eq!(library.config.as_deref(), Some("Long"));
    assert_eq!(
        doc.assembly().occurrence(occurrence).unwrap().component,
        new
    );

    // An open table's options.
    let (mut doc, occurrence) = with_board();
    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "library": board_part(None), "parameters": {"Length": "150 mm"}}),
    );
    let new = component_of(&reply);
    let options = doc.component_options(new).expect("a part with options");
    assert_eq!(
        options.parameters,
        BTreeMap::from([("Length".to_owned(), "150 mm".to_owned())])
    );

    // Options are not for another component of the design.
    let error = command(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "with": reply["name"], "parameters": {"Length": "150 mm"}}),
    )
    .unwrap_err();
    assert!(error.contains("options are for"), "{error}");
}

// Unmatched sketches kept, picks through both occurrences, derived faces
// further down, a missing body in words (mitcad#2707).

/// The sketches of a component, in timeline order.
fn sketches_of(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<FeatureUid> {
    doc.features()
        .filter(|f| f.component == component && matches!(f.def, FeatureDef::Sketch(_)))
        .map(|f| f.uid)
        .collect()
}

/// New (one block) and Old (two blocks: two sketches) as components of
/// the design, New made first, Old placed twice; a root sketch projects
/// Old's second sketch through Old's first occurrence. The design, Old's
/// occurrences, the root sketch and New's body.
fn projected_sketch() -> (
    Document<MockKernel>,
    [OccurrenceUid; 2],
    FeatureUid,
    BodyUid,
) {
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("New"), Transform::IDENTITY, true)
        .unwrap();
    let new_body = block(&mut doc, 0.0, 5.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (old, first) = doc
        .create_component(Some("Old"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut doc, 0.0, 5.0);
    block(&mut doc, 20.0, 5.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let copied = run(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": first.to_string(),
               "transform": {"translation": [0.0, 50.0, 0.0]}}),
    );
    let second: OccurrenceUid = copied["occurrence"].as_str().unwrap().parse().unwrap();
    mitcad_model::test_support::allow_attachments(&mut doc);
    let source = sketches_of(&doc, old)[1];
    let sketch: FeatureUid = run(&mut doc, json!({"cmd": "sketch.create"}))["uid"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    run(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": sketch, "source": {"sketch": source},
               "linked": true, "occurrence": first.to_string()}),
    );
    (doc, [first, second], sketch, new_body)
}

#[test]
fn a_projection_of_a_sketch_the_replacement_does_not_have_stays_marked_in_both_modes() {
    let (doc, [first, second], sketch, new_body) = projected_sketch();
    let before = query(&doc, json!({"query": "sketch", "uid": sketch}));
    let count = before["projections"].as_array().unwrap().len();
    assert!(count > 0, "{before}");
    for all in [false, true] {
        let mut copy = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
        // A design read is evaluated before its bodies are there.
        copy.recompute();
        // New's sketch stands for Old's first; Old's second has none.
        let reply = run(
            &mut copy,
            json!({"cmd": "replace_component", "occurrence": first.to_string(), "all": all,
                   "with": "New"}),
        );
        assert_eq!(reply["removed"], all, "{reply}");
        let row = row_of(&reply, sketch);
        assert_eq!(row["matched"], Value::Null, "{reply}");
        let message = row["message"].as_str().unwrap();
        assert!(message.contains("no sketch geometry"), "{message}");
        assert!(message.contains("marked as broken"), "{message}");
        assert!(!message.contains('F'), "{message}");
        // Kept, each projection on a face of New's body that no face is,
        // through the same occurrence.
        assert!(copy.features().any(|f| f.uid == sketch));
        let after = query(&copy, json!({"query": "sketch", "uid": sketch}));
        let projections = after["projections"].as_array().unwrap();
        assert_eq!(projections.len(), count, "{after}");
        for (p, was) in projections
            .iter()
            .zip(before["projections"].as_array().unwrap())
        {
            assert_eq!(
                p["source"],
                format!("{}:replaced", new_body.feature),
                "all: {all}"
            );
            assert_eq!(p["body"], new_body.to_string(), "all: {all}");
            assert_eq!(p["link"], was["link"], "all: {all}");
        }
        // This one: the other occurrence keeps Old.
        let old_kept = copy
            .assembly()
            .occurrence(second)
            .is_some_and(|o| copy.assembly().name(o.component) == "Old");
        assert_eq!(old_kept, !all);
    }
}

#[test]
fn this_one_re_points_the_picks_through_it_and_keeps_those_through_the_other() {
    let dir = saved("2707-both", &bracket(8.0, true));
    let mut doc = Document::new(MockKernel::default());
    let (old, first) = insert(&mut doc, &dir);
    let copied = run(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": first.to_string(),
               "transform": {"translation": [0.0, 50.0, 0.0]}}),
    );
    let second: OccurrenceUid = copied["occurrence"].as_str().unwrap().parse().unwrap();
    let b = bodies(&doc, old)[1];
    let face_b = doc.body_shape(b).unwrap().faces[0].to_string();
    // One sketch, the same face through both occurrences.
    let sketch = projection(&mut doc, second, b, &face_b);
    run(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": sketch, "source": face_b, "body": b,
               "linked": true, "occurrence": first.to_string()}),
    );
    let before = query(&doc, json!({"query": "sketch", "uid": sketch}));
    assert_eq!(
        before["projections"].as_array().unwrap().len(),
        2,
        "{before}"
    );
    let old_feature = link_feature(&doc, old);

    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": second.to_string(), "all": false,
               "path": "Bracket_v2.mitcad", "base": base(&dir)}),
    );
    let new_feature = link_feature(&doc, component_of(&reply));
    // Listed once: the pick through the occurrence replaced.
    let rows: Vec<&Value> = reply["references"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["feature"] == sketch.to_string())
        .collect();
    assert_eq!(rows.len(), 1, "{reply}");
    assert_eq!(rows[0]["slot"], "projections 1", "{reply}");
    assert_eq!(rows[0]["matched"], "name", "{reply}");
    let after = query(&doc, json!({"query": "sketch", "uid": sketch}));
    let p = &after["projections"];
    // Through the occurrence replaced: the replacement's face.
    assert_eq!(p[0]["source"], renamed(&face_b, old_feature, new_feature));
    assert_eq!(p[0]["body"], BodyUid::new(new_feature, 1).to_string());
    assert_eq!(p[0]["link"], before["projections"][0]["link"]);
    // Through the one that keeps the component: as it was.
    assert_eq!(p[1], before["projections"][1], "{after}");
    assert_eq!(doc.assembly().occurrence(first).unwrap().component, old);
}

/// A root sketch projecting `face` of `body`, a body of the root's own.
fn own_projection(doc: &mut Document<MockKernel>, body: BodyUid, face: &str) -> FeatureUid {
    *doc.kernel().curves.borrow_mut() = vec![Curve3::Line {
        start: [0.0, 0.0, 5.0],
        end: [10.0, 0.0, 5.0],
    }];
    let sketch: FeatureUid = run(doc, json!({"cmd": "sketch.create"}))["uid"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    run(
        doc,
        json!({"cmd": "sketch.project", "sketch": sketch, "source": face, "body": body,
               "linked": true}),
    );
    sketch
}

/// A derive in the root of `body` of the component `occurrence` places:
/// its uid.
fn derive(doc: &mut Document<MockKernel>, occurrence: OccurrenceUid, body: BodyUid) -> FeatureUid {
    let reply = run(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "derive", "bodies": [body],
               "links": {body.to_string(): {"source": occurrence.to_string()}}}}),
    );
    reply["uid"].as_str().unwrap().parse().unwrap()
}

fn error_of(doc: &Document<MockKernel>, uid: FeatureUid) -> Option<String> {
    doc.status(uid)
        .and_then(|s| s.error().map(ToString::to_string))
}

#[test]
fn a_face_of_a_derived_body_further_down_follows_the_derive_to_the_replacement() {
    let dir = saved("2707-derived", &bracket(8.0, true));
    let mut doc = Document::new(MockKernel::default());
    let (old, occurrence) = insert(&mut doc, &dir);
    let b = bodies(&doc, old)[1];
    let uid = derive(&mut doc, occurrence, b);
    let derived = BodyUid::new(uid, 0);
    // The derived body's face is named after B's.
    let face = doc.body_shape(derived).unwrap().faces[0].to_string();
    assert!(face.starts_with(&format!("{uid}:")), "{face}");
    let old_feature = link_feature(&doc, old);
    assert!(face.contains(&format!("({old_feature}:")), "{face}");
    let sketch = own_projection(&mut doc, derived, &face);
    assert_eq!(error_of(&doc, sketch), None);

    // All occurrences: the old component goes, the sketch stays.
    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "path": "Bracket_v2.mitcad", "base": base(&dir)}),
    );
    assert_eq!(reply["unmatched"], 0, "{reply}");
    assert_eq!(row_of(&reply, uid)["matched"], "name", "{reply}");
    assert_eq!(row_of(&reply, sketch)["matched"], "name", "{reply}");
    let new_feature = link_feature(&doc, component_of(&reply));
    assert!(doc.features().any(|f| f.uid == sketch));
    // The derive derives the replacement's B; the sketch's face is the
    // derived replacement's face of the same name, and it builds.
    let (source, body, _) = projected(&doc, sketch);
    assert_eq!(source, renamed(&face, old_feature, new_feature));
    assert_eq!(body, derived.to_string());
    let derived_now = doc.body_shape(derived).unwrap();
    assert!(
        derived_now.faces.iter().any(|f| f.to_string() == source),
        "{source} not in {:?}",
        derived_now.faces
    );
    assert_eq!(error_of(&doc, uid), None);
    assert_eq!(error_of(&doc, sketch), None);
}

#[test]
fn a_derive_of_a_body_the_replacement_does_not_have_says_so_in_words() {
    let dir = saved("2707-missing", &bracket(5.0, false));
    let mut doc = Document::new(MockKernel::default());
    let (old, occurrence) = insert(&mut doc, &dir);
    // The replacement has one body: none for the second.
    let b = bodies(&doc, old)[1];
    let uid = derive(&mut doc, occurrence, b);
    assert_eq!(error_of(&doc, uid), None);

    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "path": "Bracket_v2.mitcad", "base": base(&dir)}),
    );
    let row = row_of(&reply, uid);
    assert_eq!(row["matched"], Value::Null, "{reply}");
    assert!(
        row["message"]
            .as_str()
            .unwrap()
            .contains("no body that matches it"),
        "{reply}"
    );
    // Kept, failing in words: no number stands for the body.
    assert!(doc.features().any(|f| f.uid == uid));
    let error = error_of(&doc, uid).expect("the derive fails");
    assert!(error.contains("does not have"), "{error}");
    assert!(!error.contains("4294967"), "{error}");
    // The design reads back.
    let again = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert!(again.features().any(|f| f.uid == uid));
}

// The replacement's own name in All occurrences (mitcad#3130).

/// Bracket inserted twice (Bracket:1 and Bracket:2): the design and both
/// occurrences.
fn two_brackets(dir: &Path) -> (Document<MockKernel>, ComponentUid, [OccurrenceUid; 2]) {
    let mut doc = Document::new(MockKernel::default());
    let (old, first) = insert(&mut doc, dir);
    let copied = run(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": first.to_string(),
               "transform": {"translation": [0.0, 50.0, 0.0]}}),
    );
    let second = copied["occurrence"].as_str().unwrap().parse().unwrap();
    (doc, old, [first, second])
}

fn names(doc: &Document<MockKernel>, occurrences: [OccurrenceUid; 2]) -> [String; 2] {
    occurrences.map(|o| doc.assembly().occurrence_name(o))
}

#[test]
fn all_occurrences_keep_the_name_or_take_the_replacements_when_it_is_given() {
    let dir = saved("3130-names", &bracket(8.0, true));
    let (doc, old, occurrences) = two_brackets(&dir);
    assert_eq!(names(&doc, occurrences), ["Bracket:1", "Bracket:2"]);
    let replace = |name: Option<&str>| {
        let mut cmd = json!({"cmd": "replace_component", "occurrence": occurrences[1].to_string(),
                             "path": "Bracket_v2.mitcad", "base": base(&dir)});
        if let Some(name) = name {
            cmd["name"] = json!(name);
        }
        cmd
    };

    // Left out: the linked replacement keeps the old name and says which
    // name it was inserted with.
    let mut kept = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    let reply = run(&mut kept, replace(None));
    assert_eq!(reply["name"], "Bracket");
    assert_eq!(reply["inserted_name"], "Bracket_v2", "{reply}");
    assert_eq!(names(&kept, occurrences), ["Bracket:1", "Bracket:2"]);

    // Given that name: every occurrence shows the replacement's name and
    // its own number, now and once saved and opened again.
    let mut named = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    let depth = named.undo_depth();
    let reply = run(&mut named, replace(Some("Bracket_v2")));
    let new = component_of(&reply);
    assert_eq!(reply["name"], "Bracket_v2");
    assert_eq!(reply["inserted_name"], Value::Null, "{reply}");
    assert_eq!(reply["removed"], true);
    assert_eq!(names(&named, occurrences), ["Bracket_v2:1", "Bracket_v2:2"]);
    let reopened = Document::from_json(&named.to_json(), MockKernel::default()).unwrap();
    assert_eq!(
        names(&reopened, occurrences),
        ["Bracket_v2:1", "Bracket_v2:2"]
    );

    // One undo step gives back the old component and its names.
    assert_eq!(named.undo_depth(), depth + 1);
    assert_eq!(named.undo_label(), Some("Replace Bracket with Bracket_v2"));
    run(&mut named, json!({"cmd": "undo"}));
    assert!(named.assembly().exists(old));
    assert!(!named.assembly().exists(new));
    assert_eq!(names(&named, occurrences), ["Bracket:1", "Bracket:2"]);

    // The name is checked as an inserted component's: one in use is
    // refused, nothing changed.
    let mut taken = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    let error = command(&mut taken, replace(Some("Bracket"))).unwrap_err();
    assert!(error.contains("already named"), "{error}");
    assert!(taken.assembly().exists(old));
    assert_eq!(names(&taken, occurrences), ["Bracket:1", "Bracket:2"]);
    assert_eq!(
        taken.assembly().components.len(),
        doc.assembly().components.len()
    );

    // This one: the replacement has its own name, nothing to choose.
    let mut one = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    let mut cmd = replace(None);
    cmd["all"] = json!(false);
    let reply = run(&mut one, cmd);
    assert_eq!(reply["name"], "Bracket_v2");
    assert_eq!(reply["inserted_name"], Value::Null, "{reply}");
    assert_eq!(names(&one, occurrences), ["Bracket:1", "Bracket_v2:1"]);
}

#[test]
fn a_library_part_offers_its_rows_name_and_none_named_as_the_old_one() {
    // A library part is named with its row: Board Short. In another row it
    // keeps that name and offers its own, Board Long.
    let (mut doc, occurrence) = with_board();
    assert_eq!(doc.assembly().occurrence_name(occurrence), "Board Short:1");
    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "library": board_part(Some("Long"))}),
    );
    assert_eq!(reply["name"], "Board Short");
    assert_eq!(reply["inserted_name"], "Board Long", "{reply}");
    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "library": board_part(Some("Long")), "name": "Board Long"}),
    );
    assert_eq!(reply["name"], "Board Long");
    assert_eq!(doc.assembly().occurrence_name(occurrence), "Board Long:1");

    // In the same row it is inserted as Board Short (1) beside Board
    // Short: its own name is the old one, nothing to offer.
    let (mut doc, occurrence) = with_board();
    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "library": board_part(None)}),
    );
    assert_eq!(reply["name"], "Board Short");
    assert_eq!(reply["inserted_name"], Value::Null, "{reply}");

    // Another component of the design keeps its name.
    let (mut doc, occurrence, _) = two_components(true);
    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "with": "New"}),
    );
    assert_eq!(reply["name"], "New");
    assert_eq!(reply["inserted_name"], Value::Null, "{reply}");
}

/// All occurrences replaced by a component already placed (mitcad#6486): an
/// occurrence whose number the replacement's own has takes the next free
/// one, so that the design opens again; the others keep theirs.
#[test]
fn all_occurrences_replaced_by_a_placed_component_have_numbers_of_their_own() {
    let (mut doc, first, _) = two_components(true);
    let copied = run(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": first.to_string(),
               "transform": {"translation": [0.0, 50.0, 0.0]}}),
    );
    let second: OccurrenceUid = copied["occurrence"].as_str().unwrap().parse().unwrap();
    assert_eq!(names(&doc, [first, second]), ["Old:1", "Old:2"]);
    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": first.to_string(),
               "with": "New"}),
    );
    assert_eq!(names(&doc, [first, second]), ["New:3", "New:2"], "{reply}");
    let opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(names(&opened, [first, second]), ["New:3", "New:2"]);
}

/// Has the first projection of `sketch` see its source in a saved Position
/// (`Low`, which keeps a parameter): the Position's id.
fn seen_in_a_position(doc: &mut Document<MockKernel>, sketch: FeatureUid) -> Value {
    run(
        doc,
        json!({"cmd": "add_parameter", "name": "travel", "expression": "40 mm"}),
    );
    let low = run(
        doc,
        json!({"cmd": "capture_assembly_position", "name": "Low", "parameters": ["travel"]}),
    );
    run(
        doc,
        json!({"cmd": "set_projection_position", "sketch": sketch, "projection": 0,
               "position": "Low"}),
    );
    let id = low["id"].clone();
    assert!(id.is_u64(), "{low}");
    assert_eq!(projected(doc, sketch).2["position"], id);
    id
}

#[test]
fn a_projection_seen_in_a_saved_position_follows_and_keeps_the_position() {
    let dir = saved("7094-position", &bracket(8.0, true));
    let mut doc = Document::new(MockKernel::default());
    let (old, first) = insert(&mut doc, &dir);
    let copied = run(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": first.to_string(),
               "transform": {"translation": [0.0, 50.0, 0.0]}}),
    );
    let second: OccurrenceUid = copied["occurrence"].as_str().unwrap().parse().unwrap();
    let b = bodies(&doc, old)[1];
    let face_b = doc.body_shape(b).unwrap().faces[0].to_string();
    let sketch = projection(&mut doc, second, b, &face_b);
    let position = seen_in_a_position(&mut doc, sketch);
    let old_feature = link_feature(&doc, old);
    let (_, _, link) = projected(&doc, sketch);

    for all in [false, true] {
        let mut copy = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
        copy.kernel()
            .curves
            .borrow_mut()
            .clone_from(&doc.kernel().curves.borrow());
        copy.recompute();
        let reply = run(
            &mut copy,
            json!({"cmd": "replace_component", "occurrence": second.to_string(), "all": all,
                   "path": "Bracket_v2.mitcad", "base": base(&dir)}),
        );
        assert_eq!(reply["unmatched"], 0, "{reply}");
        let row = row_of(&reply, sketch);
        assert_eq!(row["matched"], "name", "{reply}");
        assert_eq!(row["slot"], "projections 1", "{reply}");
        let new_feature = link_feature(&copy, component_of(&reply));
        let (source, body, now) = projected(&copy, sketch);
        assert_eq!(
            source,
            renamed(&face_b, old_feature, new_feature),
            "all: {all}"
        );
        assert_eq!(body, BodyUid::new(new_feature, 1).to_string(), "all: {all}");
        assert_eq!(now["position"], position, "all: {all}");
        assert_eq!(now, link, "all: {all}");
        assert_eq!(error_of(&copy, sketch), None, "all: {all}");
    }
}

#[test]
fn a_projection_seen_in_a_saved_position_without_a_match_is_marked_and_listed() {
    let dir = saved("7094-unmatched", &bracket(5.0, false));
    let mut doc = Document::new(MockKernel::default());
    let (old, occurrence) = insert(&mut doc, &dir);
    let a = bodies(&doc, old)[0];
    // A round face; the replacement has a flat one of that name.
    let face_a = first_face(
        &doc,
        a,
        SurfaceGeometry::Cylinder {
            origin: [5.0, 5.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radius: 2.0,
        },
    );
    later_surface(
        &doc,
        link_feature(&doc, old),
        0,
        plane([25.0, 5.0, 5.0], [0.0, 0.0, 1.0]),
    );
    let sketch = projection(&mut doc, occurrence, a, &face_a);
    let position = seen_in_a_position(&mut doc, sketch);
    let (_, _, link) = projected(&doc, sketch);

    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "path": "Bracket_v2.mitcad", "base": base(&dir)}),
    );
    assert_eq!(reply["removed"], true, "{reply}");
    assert_eq!(reply["unmatched"], 1, "{reply}");
    let row = row_of(&reply, sketch);
    assert_eq!(row["matched"], Value::Null, "{reply}");
    assert_eq!(row["slot"], "projections 1", "{reply}");
    let message = row["message"].as_str().unwrap();
    assert!(message.contains("no face that matches it"), "{message}");
    let new_feature = link_feature(&doc, component_of(&reply));
    let (source, body, now) = projected(&doc, sketch);
    assert_eq!(source, format!("{new_feature}:replaced({face_a})"));
    assert_eq!(body, BodyUid::new(new_feature, 0).to_string());
    assert_eq!(now["position"], position);
    assert_eq!(now, link);
}
