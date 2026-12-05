// SPDX-License-Identifier: MIT
//! Reference Geometry, the rest of mitcad#3360 (mitcad#3441), with the
//! mock kernel:
//!
//! - A curve of a Reference Geometry body has a name of its own, the pair
//!   of `<F>:inst1(<F>:curve(<edge>))`, so a later sweep takes it as its
//!   path and Project as its source; both keep it through an edit of the
//!   source block, undo and redo, and saving and reopening.
//! - A whole-design STEP export of a design whose sub-component holds only
//!   a faces-only Reference Geometry body asks for a part of its own named
//!   after the body; a component holding only an ordinary body does not.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::features::reference_geometry::curve_edge;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::kernel::{Curve3, Kernel};
use mitcad_model::test_support::allow_attachments;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::EdgeName;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap()
}

fn uid_of(answer: &Value) -> FeatureUid {
    answer["uid"].as_str().unwrap().parse().unwrap()
}

/// A 10 x 10 x 5 block in the active component: its extrude, body and top
/// face.
fn block(doc: &mut Document<MockKernel>) -> (FeatureUid, BodyUid, String) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    (uid, BodyUid::new(uid, 0), format!("{uid}:end({region})"))
}

/// An edge of the body's top face, by its two faces.
fn top_edge(doc: &Document<MockKernel>, body: BodyUid) -> EdgeName {
    let shape = doc.body_shape(body).unwrap();
    let (a, b) = shape
        .edges
        .iter()
        .find(|(a, b)| a.to_string().contains(":end(") || b.to_string().contains(":end("))
        .expect("an edge of the top face")
        .clone();
    EdgeName::new(a, b)
}

fn distance_of(doc: &Document<MockKernel>, extrude: FeatureUid) -> String {
    let def = query(doc, json!({"query": "feature", "uid": extrude.to_string()}));
    def["def"]["extent"]["distance"]
        .as_str()
        .or_else(|| def["def"]["distance"].as_str())
        .unwrap_or_else(|| panic!("no distance parameter: {def}"))
        .to_owned()
}

fn last_spec(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .last()
        .cloned()
        .unwrap_or_default()
}

/// The points of a sketch's entities, sorted.
fn points(doc: &Document<MockKernel>, sketch: FeatureUid) -> Vec<[f64; 2]> {
    let s = query(doc, json!({"query": "sketch", "uid": sketch.to_string()}));
    let mut at: Vec<[f64; 2]> = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "point")
        .map(|e| [e["at"][0].as_f64().unwrap(), e["at"][1].as_f64().unwrap()])
        .collect();
    at.sort_by(|a, b| a.partial_cmp(b).unwrap());
    at
}

/// The curve's line, which the mock kernel gives for its name.
fn give_line(kernel: &MockKernel, curve: &EdgeName) {
    kernel.named_curves.borrow_mut().insert(
        curve.to_string(),
        Curve3::Line {
            start: [0.0, 0.0, 5.0],
            end: [10.0, 0.0, 5.0],
        },
    );
}

fn ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    assert!(
        doc.status(uid).is_some_and(|s| s.is_ok()),
        "{uid}: {:?}",
        doc.status(uid)
    );
}

#[test]
fn a_curve_of_a_reference_geometry_body_is_a_path_and_a_project_source_that_stay() {
    let mut doc = Document::new(MockKernel::default());
    let (block_uid, block_body, top) = block(&mut doc);
    let edge = top_edge(&doc, block_body);
    // The block's top face and one of its edges as one body.
    let uid = uid_of(&command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "reference_faces", "sources": [
            {"body": block_body, "faces": [top], "edges": [edge.to_string()]}]}}),
    ));
    ok(&doc, uid);
    let collection = BodyUid::new(uid, 0);

    // The curve's name: the pair of its own name, the copy of the edge in
    // the source's instance.
    let curve = curve_edge(uid, 0, &edge);
    let own = format!("{uid}:inst1({uid}:curve({edge}))");
    assert_eq!(curve.to_string(), format!("E{{{own}|{own}}}"));
    let shape = doc.body_shape(collection).unwrap().clone();
    assert_eq!(doc.kernel().count_edges(&shape, &curve), 1);
    // Listed among the body's edges, as a pick of it is named.
    let listed = doc.kernel().edges(&shape).unwrap();
    assert!(
        listed
            .iter()
            .any(|e| e.name.as_deref() == Some(curve.to_string().as_str())),
        "{listed:?}"
    );
    give_line(doc.kernel(), &curve);

    // A sweep along it.
    let profile = doc.add_sketch(SketchPlane::Yz).unwrap().uid;
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": profile, "center": [0, 0], "diameter": 2}),
    );
    let sweep = uid_of(&command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sweep",
               "profiles": [{"sketch": profile, "region": "r{c1}"}],
               "path": {"body": collection, "edges": [curve.to_string()]},
               "operation": "new_body"}}),
    ));
    ok(&doc, sweep);
    assert!(
        last_spec(&doc).contains(&format!("path {curve}")),
        "{}",
        last_spec(&doc)
    );
    // It refers to the reference that makes the curve.
    assert!(
        doc.feature(sweep)
            .unwrap()
            .def
            .references()
            .features
            .contains(&uid)
    );

    // Project, linked: the line seen from above.
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": sketch, "source": curve.to_string(),
               "body": collection, "linked": true}),
    );
    let projected = points(&doc, sketch);
    assert!(projected.contains(&[0.0, 0.0]), "{projected:?}");
    assert!(projected.contains(&[10.0, 0.0]), "{projected:?}");
    let s = query(&doc, json!({"query": "sketch", "uid": sketch.to_string()}));
    assert_eq!(
        s["projections"][0]["source"],
        json!(curve.to_string()),
        "{s}"
    );

    // The block made higher: the reference is made again, the curve keeps
    // its name, and the sweep and the projection still find it.
    let distance = distance_of(&doc, block_uid);
    doc.set_parameter(&distance, 8.0).unwrap();
    ok(&doc, uid);
    let edited = doc.body_shape(collection).unwrap().clone();
    assert_ne!(edited, shape);
    assert_eq!(doc.kernel().count_edges(&edited, &curve), 1);
    ok(&doc, sweep);
    ok(&doc, sketch);
    assert_eq!(points(&doc, sketch), projected);

    // Undo and redo the edit, and the sweep.
    doc.undo();
    assert_eq!(
        doc.kernel()
            .count_edges(doc.body_shape(collection).unwrap(), &curve),
        1
    );
    ok(&doc, sweep);
    ok(&doc, sketch);
    doc.redo();
    assert_eq!(doc.body_shape(collection).unwrap(), &edited);
    ok(&doc, sweep);
    let sweeps = |doc: &Document<MockKernel>| {
        doc.bodies()
            .iter()
            .filter(|b| b.uid.feature == sweep)
            .count()
    };
    assert_eq!(sweeps(&doc), 1);

    // Saved and reopened: the same names, the sweep along the curve and
    // the projection of it.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    give_line(loaded.kernel(), &curve);
    loaded.recompute();
    ok(&loaded, uid);
    ok(&loaded, sweep);
    ok(&loaded, sketch);
    assert_eq!(
        loaded
            .kernel()
            .count_edges(loaded.body_shape(collection).unwrap(), &curve),
        1
    );
    assert!(
        last_spec(&loaded).contains(&format!("path {curve}"))
            || loaded
                .kernel()
                .specs
                .borrow()
                .iter()
                .any(|s| s.contains(&format!("path {curve}"))),
        "{:?}",
        loaded.kernel().specs.borrow()
    );
    assert_eq!(points(&loaded, sketch), projected);
    assert_eq!(loaded.to_json(), saved);
}

#[test]
fn a_faces_only_reference_geometry_body_alone_in_a_component_is_a_part_of_its_own() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().step_trees.set(true);
    // A: an ordinary block alone. C: the source block. B: the collection
    // of C's top face alone.
    doc.create_component(Some("A"), Transform::translation([100.0, 0.0, 0.0]), true)
        .unwrap();
    let (_, a_body, _) = block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("C"), Transform::translation([0.0, 0.0, 40.0]), true)
        .unwrap();
    let (_, c_body, c_top) = block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("B"), Transform::translation([0.0, 50.0, 0.0]), true)
        .unwrap();
    allow_attachments(&mut doc);
    let uid = uid_of(&command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "reference_faces", "sources": [
            {"body": c_body, "link": {"source": "O2"}, "faces": [c_top]}]}}),
    ));
    ok(&doc, uid);
    let collection = BodyUid::new(uid, 0);
    command(
        &mut doc,
        json!({"cmd": "rename_body", "uid": collection, "name": "BC_FACES"}),
    );
    command(
        &mut doc,
        json!({"cmd": "rename_body", "uid": a_body, "name": "Plain"}),
    );

    command(&mut doc, json!({"cmd": "export", "path": "design.step"}));
    let trees = doc.kernel().written_trees.borrow();
    let (_, definitions) = trees.last().expect("a tree written");
    let products = doc.kernel().written_body_products.borrow();
    let products = products.last().unwrap();
    assert_eq!(products.len(), definitions.len());
    let of = |body: &str| {
        definitions
            .iter()
            .position(|d| d.bodies.len() == 1 && d.bodies[0].0 == body)
            .unwrap_or_else(|| panic!("no definition holding {body} alone: {definitions:?}"))
    };
    // The collection alone in B: a part of its own named after it.
    let b = of("BC_FACES");
    assert_eq!(definitions[b].name, "B");
    assert!(products[b]);
    // The ordinary body alone in A, and the design: as before.
    assert!(!products[of("Plain")]);
    assert!(!products[0]);
    assert_eq!(products.iter().filter(|p| **p).count(), 1);
}
