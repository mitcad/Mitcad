// SPDX-License-Identifier: MIT
//! Reference Geometry collections (mitcad#3360, cloud report #1122) with
//! the mock kernel: a whole solid of one component, a face of a block in a
//! second component and an edge of another block there become one named
//! body of the active component, each member where its occurrence places
//! it, never sewn; the members stay usable by later features and follow
//! their sources; the body is exported with its name, its curves included;
//! detached it keeps its shape, linked again it follows; the collection
//! and its link state survive saving, reopening, undo and redo. A body of
//! curves only is one body too, written to STEP and refused, in words,
//! where a format cannot hold curves.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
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
fn top_edge(doc: &Document<MockKernel>, body: BodyUid) -> String {
    let shape = doc.body_shape(body).unwrap();
    let (a, b) = shape
        .edges
        .iter()
        .find(|(_, b)| b.to_string().contains(":end("))
        .or_else(|| {
            shape
                .edges
                .iter()
                .find(|(a, _)| a.to_string().contains(":end("))
        })
        .expect("an edge of the top face")
        .clone();
    EdgeName::new(a, b).to_string()
}

/// A's block (O1, at (100, 0, 10)) taken whole; C (O2, at (0, 0, 40))
/// holds two blocks, the face of the first and the edge of the second
/// picked; the active B (O3, at (0, 50, -3)) holds the collection. What A
/// is moved by into B is (100, -50, 13), C (0, -50, 43).
struct Design {
    doc: Document<MockKernel>,
    a: (FeatureUid, BodyUid, String),
    c_face: (FeatureUid, BodyUid, String),
    c_edge: (FeatureUid, BodyUid, String),
    edge: String,
    b: ComponentUid,
}

fn design() -> Design {
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("A"), shift(100.0, 0.0, 10.0), true)
        .unwrap();
    let a = block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("C"), shift(0.0, 0.0, 40.0), true)
        .unwrap();
    let c_face = block(&mut doc);
    let c_edge = block(&mut doc);
    let edge = top_edge(&doc, c_edge.1);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (b, _) = doc
        .create_component(Some("B"), shift(0.0, 50.0, -3.0), true)
        .unwrap();
    assert_eq!(doc.active_component(), b);
    allow_attachments(&mut doc);
    Design {
        doc,
        a,
        c_face,
        c_edge,
        edge,
        b,
    }
}

fn mixed(design: &Design) -> Value {
    json!({"type": "reference_faces", "sources": [
        {"body": design.a.1, "link": {"source": "O1"}, "whole": true},
        {"body": design.c_face.1, "link": {"source": "O2"}, "faces": [design.c_face.2]},
        {"body": design.c_edge.1, "link": {"source": "O2"}, "edges": [design.edge]}]})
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

fn distance_of(doc: &Document<MockKernel>, extrude: FeatureUid) -> String {
    let def = query(doc, json!({"query": "feature", "uid": extrude.to_string()}));
    def["def"]["extent"]["distance"]
        .as_str()
        .or_else(|| def["def"]["distance"].as_str())
        .unwrap_or_else(|| panic!("no distance parameter: {def}"))
        .to_owned()
}

fn written_names(doc: &Document<MockKernel>) -> Vec<String> {
    let written = doc.kernel().written.borrow().last().cloned().unwrap();
    written.2.into_iter().map(|(name, _)| name).collect()
}

#[test]
fn a_solid_a_face_and_an_edge_of_three_bodies_become_one_named_body_that_follows_them() {
    let design = design();
    let def = mixed(&design);
    let Design {
        mut doc,
        a,
        c_face,
        b,
        ..
    } = design;
    let uid = uid_of(&command(
        &mut doc,
        json!({"cmd": "add_feature", "def": def}),
    ));
    assert!(doc.status(uid).unwrap().is_ok(), "{:?}", doc.status(uid));
    assert_eq!(doc.feature(uid).unwrap().component, b);
    let body = BodyUid::new(uid, 0);
    assert_eq!(doc.body_component(body), Some(b));
    // One body, the only one the feature makes: the three members side by
    // side, each moved into B by its occurrence, never sewn.
    assert_eq!(
        doc.bodies().iter().filter(|v| v.uid.feature == uid).count(),
        1
    );
    let shape = doc.body_shape(body).unwrap().clone();
    assert!(shape.history.starts_with("compound("), "{}", shape.history);
    assert_eq!(shape.parts.len(), 3, "{}", shape.history);
    let whole = &shape.parts[0];
    assert!(
        whole.history.ends_with(",100,-50,13,inst1)"),
        "{}",
        whole.history
    );
    assert!(
        shape.parts[1].history.starts_with("moved(offset_surface(")
            && shape.parts[1].history.ends_with(",0,-50,43,inst2)"),
        "{}",
        shape.parts[1].history
    );
    assert!(
        shape.parts[2].history.starts_with("moved(curves(1,")
            && shape.parts[2].history.ends_with(",0,-50,43,inst3)"),
        "{}",
        shape.parts[2].history
    );
    // The whole solid keeps all its faces, renamed for the collection; the
    // face is the face's copy; the edge a free curve, without faces.
    let a_faces = doc.body_shape(a.1).unwrap().faces.len();
    assert_eq!(whole.faces.len(), a_faces);
    assert!(
        whole
            .faces
            .iter()
            .all(|f| f.to_string().starts_with(&format!("{uid}:inst1("))),
        "{:?}",
        whole.faces
    );
    assert_eq!(
        shape.parts[1]
            .faces
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        [format!("{uid}:inst2({uid}:offset({}))", c_face.2)]
    );
    assert!(shape.parts[2].faces.is_empty());
    assert_eq!(shape.faces.len(), a_faces + 1);
    assert_eq!(doc.kernel().free_curve_count(&shape).unwrap(), 1);
    assert_eq!(source_link(&doc, uid), json!("linked"));

    // Its members stay usable: a later Offset Surface of a face of the
    // whole solid and one of the copied face.
    let whole_face = whole.faces[0].to_string();
    let copied_face = shape.parts[1].faces[0].to_string();
    for face in [&whole_face, &copied_face] {
        let later = uid_of(&command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "offset_surface", "body": body,
                   "faces": [face], "distance": 1}}),
        ));
        assert!(
            doc.status(later).unwrap().is_ok(),
            "{face}: {:?}",
            doc.status(later)
        );
    }

    // Named in the Browser, it is exported with that name: alone, and with
    // the whole design, where its sources are written beside it.
    command(
        &mut doc,
        json!({"cmd": "rename_body", "uid": body, "name": "BC_MIXED"}),
    );
    command(
        &mut doc,
        json!({"cmd": "export", "path": "mixed.step", "bodies": ["BC_MIXED"]}),
    );
    assert_eq!(written_names(&doc), ["BC_MIXED"]);
    command(&mut doc, json!({"cmd": "export", "path": "design.step"}));
    let names = written_names(&doc);
    assert_eq!(
        names.iter().filter(|n| n.as_str() == "BC_MIXED").count(),
        1,
        "{names:?}"
    );
    // Every body of the design, the sources among them.
    assert_eq!(names.len(), doc.bodies().len(), "{names:?}");
    assert!(names.len() >= 4, "{names:?}");

    // A's block made higher, then C moved up: the members follow.
    let a_top =
        |doc: &Document<MockKernel>| doc.body_shape(body).unwrap().parts[0].bounds.unwrap().max[2];
    let before = a_top(&doc);
    doc.set_parameter(&distance_of(&doc, a.0), 8.0).unwrap();
    assert!((a_top(&doc) - before - 3.0).abs() < 1e-9, "{}", a_top(&doc));
    doc.set_occurrence_transform(OccurrenceUid(2), shift(0.0, 0.0, 60.0), false)
        .unwrap();
    let moved = doc.body_shape(body).unwrap().clone();
    assert!(
        moved.parts[1].history.ends_with(",0,-50,63,inst2)"),
        "{}",
        moved.history
    );
    assert!(
        moved.parts[2].history.ends_with(",0,-50,63,inst3)"),
        "{}",
        moved.history
    );
    assert!(doc.status(uid).unwrap().is_ok());

    // Saved and reopened: the same members and names.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.recompute();
    assert!(
        loaded.status(uid).unwrap().is_ok(),
        "{:?}",
        loaded.status(uid)
    );
    assert_eq!(loaded.body_shape(body).unwrap().faces, moved.faces);
    assert_eq!(loaded.body_name(body), "BC_MIXED");
    assert_eq!(loaded.to_json(), saved);
}

#[test]
fn a_detached_collection_keeps_its_members_until_it_is_linked_again() {
    let design = design();
    let def = mixed(&design);
    let Design { mut doc, a, .. } = design;
    let uid = uid_of(&command(
        &mut doc,
        json!({"cmd": "add_feature", "def": def}),
    ));
    let body = BodyUid::new(uid, 0);
    let faces = doc.body_shape(body).unwrap().faces.clone();

    // Detached: the shape it had, its faces' names and its curve kept.
    let answer = command(&mut doc, json!({"cmd": "detach_reference", "feature": uid}));
    assert_eq!(answer["linked"], json!(false));
    assert_eq!(source_link(&doc, uid), json!("detached"));
    let kept = doc.body_shape(body).unwrap().clone();
    assert_eq!(kept.faces, faces);
    assert_eq!(doc.kernel().free_curve_count(&kept).unwrap(), 1);

    // The sources change and move: the kept shape stays.
    doc.set_parameter(&distance_of(&doc, a.0), 8.0).unwrap();
    doc.set_occurrence_transform(OccurrenceUid(1), shift(100.0, 0.0, 20.0), false)
        .unwrap();
    assert_eq!(doc.body_shape(body).unwrap(), &kept);
    assert!(doc.status(uid).unwrap().is_ok());

    // Saved and reopened: still detached, the same shape.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.recompute();
    assert!(loaded.status(uid).unwrap().is_ok());
    assert_eq!(loaded.body_shape(body).unwrap().faces, faces);
    assert_eq!(source_link(&loaded, uid), json!("detached"));

    // Linked again: it follows A where it is now.
    command(&mut doc, json!({"cmd": "link_reference", "feature": uid}));
    let linked = doc.body_shape(body).unwrap().clone();
    assert!(
        linked.parts[0].history.ends_with(",100,-50,23,inst1)"),
        "{}",
        linked.history
    );
    assert_eq!(linked.faces, faces);
    assert_eq!(source_link(&doc, uid), json!("linked"));

    // Undo and redo restore each link change and the collection itself.
    assert_eq!(doc.undo().as_deref(), Some("Link ReferenceFaces1"));
    assert_eq!(doc.body_shape(body).unwrap(), &kept);
    assert_eq!(doc.redo().as_deref(), Some("Link ReferenceFaces1"));
    assert_eq!(source_link(&doc, uid), json!("linked"));
    doc.undo();
    doc.undo();
    doc.undo();
    assert_eq!(doc.undo().as_deref(), Some("Detach ReferenceFaces1"));
    assert_eq!(source_link(&doc, uid), json!("linked"));
    doc.undo();
    assert!(doc.body_shape(body).is_none());
    doc.redo();
    assert_eq!(doc.body_shape(body).unwrap().faces, faces);
    assert!(doc.status(uid).unwrap().is_ok());
}

#[test]
fn a_collection_of_curves_only_is_one_body_written_where_curves_can_be() {
    let Design {
        mut doc,
        c_edge,
        edge,
        ..
    } = design();
    let uid = uid_of(&command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "reference_faces", "sources": [
            {"body": c_edge.1, "link": {"source": "O2"}, "edges": [edge]}]}}),
    ));
    assert!(doc.status(uid).unwrap().is_ok(), "{:?}", doc.status(uid));
    let body = BodyUid::new(uid, 0);
    let shape = doc.body_shape(body).unwrap().clone();
    assert!(
        shape.history.starts_with("moved(curves(1,") && shape.history.ends_with(",0,-50,43,inst1)"),
        "{}",
        shape.history
    );
    assert!(shape.faces.is_empty());
    assert!(doc.bodies().iter().any(|v| v.uid == body));
    command(
        &mut doc,
        json!({"cmd": "rename_body", "uid": body, "name": "BC_CURVES"}),
    );

    // STEP and BRep hold curves: written by name, alone and with the
    // design.
    command(
        &mut doc,
        json!({"cmd": "export", "path": "curves.step", "bodies": ["BC_CURVES"]}),
    );
    assert_eq!(written_names(&doc), ["BC_CURVES"]);
    command(&mut doc, json!({"cmd": "export", "path": "design.step"}));
    assert!(written_names(&doc).contains(&"BC_CURVES".to_owned()));
    command(
        &mut doc,
        json!({"cmd": "export", "path": "curves.brep", "bodies": ["BC_CURVES"]}),
    );
    assert_eq!(written_names(&doc), ["BC_CURVES"]);

    // A mesh format cannot: listed, it is refused in words; with the whole
    // design it is left out and the other bodies are written.
    let error = rejected(
        &mut doc,
        json!({"cmd": "export", "path": "curves.obj", "bodies": ["BC_CURVES"]}),
    );
    assert!(error.contains("holds only curves"), "{error}");
    assert!(error.contains("STEP, IGES or BRep"), "{error}");
    command(&mut doc, json!({"cmd": "export", "path": "design.obj"}));
    let names = written_names(&doc);
    assert!(!names.contains(&"BC_CURVES".to_owned()), "{names:?}");
    assert_eq!(names.len(), 3, "{names:?}");

    // Detached and reopened, the curve stays.
    command(&mut doc, json!({"cmd": "detach_reference", "feature": uid}));
    let def = query(&doc, json!({"query": "feature", "uid": uid.to_string()}));
    assert_eq!(def["def"]["detached"]["faces"], json!([]), "{def}");
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.recompute();
    assert!(
        loaded.status(uid).unwrap().is_ok(),
        "{:?}",
        loaded.status(uid)
    );
    let kept = loaded.body_shape(body).unwrap();
    assert_eq!(loaded.kernel().free_curve_count(kept).unwrap(), 1);
}

#[test]
fn faces_and_edges_of_one_body_and_the_refusals() {
    let Design {
        mut doc,
        c_edge,
        edge,
        ..
    } = design();
    // Faces and edges of one body: the face copy and the curve, one source.
    let face = doc.body_shape(c_edge.1).unwrap().faces[0].to_string();
    let uid = uid_of(&command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "reference_faces", "sources": [
            {"body": c_edge.1, "link": {"source": "O2"}, "faces": [face], "edges": [edge]}]}}),
    ));
    assert!(doc.status(uid).unwrap().is_ok(), "{:?}", doc.status(uid));
    let shape = doc.body_shape(BodyUid::new(uid, 0)).unwrap();
    assert!(
        shape.history.starts_with("moved(compound(offset_surface("),
        "{}",
        shape.history
    );
    assert_eq!(shape.faces.len(), 1);
    assert_eq!(doc.kernel().free_curve_count(shape).unwrap(), 1);

    let add = |sources: Value| json!({"cmd": "add_feature", "def": {"type": "reference_faces", "sources": sources}});
    let error = rejected(&mut doc, add(json!([])));
    assert!(error.contains("nothing is selected"), "{error}");
    let error = rejected(
        &mut doc,
        add(json!([{"body": c_edge.1, "link": {"source": "O2"}}])),
    );
    assert!(error.contains("needs the whole body"), "{error}");
    let error = rejected(
        &mut doc,
        add(json!([{"body": c_edge.1, "link": {"source": "O2"}, "whole": true, "edges": [edge]}])),
    );
    assert!(
        error.contains("takes whole needs no faces or edges"),
        "{error}"
    );
    let error = rejected(
        &mut doc,
        add(json!([{"body": c_edge.1, "link": {"source": "O2"}, "edges": [edge, edge]}])),
    );
    assert!(error.contains("listed more than once"), "{error}");
    // A reference of edges still takes edges only.
    let error = rejected(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "reference_edges", "sources": [
            {"body": c_edge.1, "link": {"source": "O2"}, "whole": true}]}}),
    );
    assert!(error.contains("takes edges of each body"), "{error}");
}
