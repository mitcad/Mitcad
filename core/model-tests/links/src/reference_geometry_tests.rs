// SPDX-License-Identifier: MIT
//! Reference Faces and Reference Edges (mitcad#3200, GitHub
//! mitcad/Mitcad#716) with the mock kernel: a face of another component's
//! solid becomes a surface body, and the refusals; an edge chain of another
//! component's block becomes a curve feature that keeps its shape detached
//! and follows when linked again; a lost source is explained. Faces of two
//! components in one body are in `reference_collection_3360_tests`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Curve3;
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

fn rejected(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string()).unwrap_err().to_string()
}

fn shift(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

fn uid_of(answer: &Value) -> FeatureUid {
    answer["uid"].as_str().unwrap().parse().unwrap()
}

/// A 10 x 10 x 5 block in the active component: its extrude, body and top
/// face (z = 5 in the component).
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

/// A block placed by A:1 (O1) at (100, 0, 10) and one by C:1 (O2) at
/// (0, 0, 40), and the active, empty B:1 (O3) at (0, 50, -3): what A's
/// block is moved by into B is (100, -50, 13), C's (0, -50, 43).
struct Design {
    doc: Document<MockKernel>,
    a: (FeatureUid, BodyUid, String),
    c: (FeatureUid, BodyUid, String),
}

fn design() -> Design {
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("A"), shift(100.0, 0.0, 10.0), true)
        .unwrap();
    let a = block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("C"), shift(0.0, 0.0, 40.0), true)
        .unwrap();
    let c = block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (b, _) = doc
        .create_component(Some("B"), shift(0.0, 50.0, -3.0), true)
        .unwrap();
    assert_eq!(doc.active_component(), b);
    allow_attachments(&mut doc);
    Design { doc, a, c }
}

fn source_link(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let timeline = query(doc, json!({"query": "timeline"}));
    timeline["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == json!(uid.to_string()))
        .unwrap()["source_link"]
        .clone()
}

#[test]
fn a_reference_of_one_body_s_faces_and_the_refusals() {
    let Design { mut doc, a, c, .. } = design();
    let (_, a_body, a_face) = a;
    let (_, _, c_face) = c;
    // One source: its copy alone, no compound.
    let uid = uid_of(&command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "reference_faces", "sources": [
            {"body": a_body, "link": {"source": "O1"}, "faces": [a_face]}]}}),
    ));
    assert!(doc.status(uid).unwrap().is_ok(), "{:?}", doc.status(uid));
    let shape = doc.body_shape(BodyUid::new(uid, 0)).unwrap();
    assert!(
        shape.history.starts_with("moved(offset_surface("),
        "{}",
        shape.history
    );
    assert_eq!(shape.faces.len(), 1);

    let add = |sources: Value| json!({"cmd": "add_feature", "def": {"type": "reference_faces", "sources": sources}});
    // (mitcad#3360: a source may also be a whole body or edges.)
    let error = rejected(&mut doc, add(json!([])));
    assert!(error.contains("nothing is selected"), "{error}");
    let error = rejected(
        &mut doc,
        add(json!([{"body": a_body, "link": {"source": "O1"}}])),
    );
    assert!(error.contains("needs the whole body"), "{error}");
    let error = rejected(
        &mut doc,
        add(json!([{"body": a_body, "link": {"source": "O1"}, "faces": [a_face, a_face]}])),
    );
    assert!(error.contains("listed more than once"), "{error}");
    let error = rejected(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "reference_edges", "sources": [
            {"body": a_body, "link": {"source": "O1"}, "faces": [a_face]}]}}),
    );
    assert!(error.contains("takes edges of each body"), "{error}");
    // Detaching another feature, linking a linked reference: refused.
    let error = rejected(
        &mut doc,
        json!({"cmd": "detach_reference", "feature": a_body.feature}),
    );
    assert!(
        error.contains("only a reference of faces or edges"),
        "{error}"
    );
    let error = rejected(&mut doc, json!({"cmd": "link_reference", "feature": uid}));
    assert!(error.contains("linked to its sources already"), "{error}");

    // A face the source body does not have (one of C's block): the feature
    // says to select the faces again.
    let gone = c_face;
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": uid, "def": {"type": "reference_faces", "sources": [
            {"body": a_body, "link": {"source": "O1"}, "faces": [gone]}]}}),
    );
    let status = doc.status(uid).unwrap().clone();
    let error = status.failure().expect("failed").clone();
    assert!(
        error.message.contains("select its faces again"),
        "{error:?}"
    );
}

#[test]
fn a_detached_reference_whose_source_is_gone_says_what_to_select_again() {
    let Design { mut doc, a, .. } = design();
    let (a_extrude, a_body, a_face) = a;
    let uid = uid_of(&command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "reference_faces", "sources": [
            {"body": a_body, "link": {"source": "O1"}, "faces": [a_face]}]}}),
    ));
    command(&mut doc, json!({"cmd": "detach_reference", "feature": uid}));
    // Detached, it refers to nothing: its source may go.
    command(&mut doc, json!({"cmd": "delete_feature", "uid": a_extrude}));
    assert!(doc.status(uid).unwrap().is_ok(), "{:?}", doc.status(uid));
    // Linking it again is refused with what to select, and it stays
    // detached.
    let error = rejected(&mut doc, json!({"cmd": "link_reference", "feature": uid}));
    assert!(error.contains("cannot be linked to its sources"), "{error}");
    assert!(error.contains("select"), "{error}");
    assert_eq!(source_link(&doc, uid), json!("detached"));
    assert!(doc.status(uid).unwrap().is_ok());
}

#[test]
fn an_edge_chain_of_another_component_becomes_a_curve_that_can_be_detached() {
    let Design { mut doc, a, .. } = design();
    let (_, a_body, _) = a;
    // Two edges of A's block that meet, with their lines in A.
    let shape = doc.body_shape(a_body).unwrap().clone();
    let top_face = shape
        .faces
        .iter()
        .find(|f| f.to_string().contains(":end("))
        .unwrap()
        .clone();
    let edges: Vec<EdgeName> = shape
        .edges
        .iter()
        .filter(|(_, b)| *b == top_face)
        .take(2)
        .map(|(a, b)| EdgeName::new(a.clone(), b.clone()))
        .collect();
    assert_eq!(edges.len(), 2);
    let lines = [
        Curve3::Line {
            start: [0.0, 0.0, 5.0],
            end: [10.0, 0.0, 5.0],
        },
        Curve3::Line {
            start: [10.0, 0.0, 5.0],
            end: [10.0, 10.0, 5.0],
        },
    ];
    for (edge, line) in edges.iter().zip(&lines) {
        doc.kernel()
            .named_curves
            .borrow_mut()
            .insert(edge.to_string(), line.clone());
    }
    let names: Vec<String> = edges.iter().map(ToString::to_string).collect();
    let uid = uid_of(&command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "reference_edges", "sources": [
            {"body": a_body, "link": {"source": "O1"}, "edges": names}]}}),
    ));
    assert!(doc.status(uid).unwrap().is_ok(), "{:?}", doc.status(uid));
    assert_eq!(doc.feature(uid).unwrap().name, "ReferenceEdges1");
    // A curve feature: paths and Project take it, in B's coordinates.
    let curve = |doc: &Document<MockKernel>| -> Value {
        let curves = query(doc, json!({"query": "feature_curves"}));
        curves
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["uid"] == json!(uid.to_string()))
            .cloned()
            .unwrap_or_else(|| panic!("no curve of {uid}: {curves}"))
    };
    let first = curve(&doc);
    let points = |curve: &Value| -> Vec<[f64; 3]> {
        curve["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| std::array::from_fn(|i| p[i].as_f64().unwrap()))
            .collect()
    };
    let has = |curve: &Value, point: [f64; 3]| {
        points(curve)
            .iter()
            .any(|p| (0..3).all(|i| (p[i] - point[i]).abs() < 1e-9))
    };
    assert!(has(&first, [100.0, -50.0, 18.0]), "{first}");
    assert!(has(&first, [110.0, -50.0, 18.0]), "{first}");
    assert!(has(&first, [110.0, -40.0, 18.0]), "{first}");

    // Detached: A moves, the curve stays; linked again it follows.
    command(&mut doc, json!({"cmd": "detach_reference", "feature": uid}));
    let def = query(&doc, json!({"query": "feature", "uid": uid.to_string()}));
    assert_eq!(
        def["def"]["detached"]["curves"].as_array().unwrap().len(),
        2,
        "{def}"
    );
    doc.set_occurrence_transform(OccurrenceUid(1), shift(100.0, 0.0, 20.0), false)
        .unwrap();
    assert_eq!(curve(&doc), first);
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(curve(&loaded), first);
    command(&mut doc, json!({"cmd": "link_reference", "feature": uid}));
    let relinked = curve(&doc);
    assert!(has(&relinked, [100.0, -50.0, 28.0]), "{relinked}");
    assert!(!has(&relinked, [100.0, -50.0, 18.0]), "{relinked}");
    assert_eq!(doc.undo().as_deref(), Some("Link ReferenceEdges1"));
    assert_eq!(curve(&doc), first);
}
