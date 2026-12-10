// SPDX-License-Identifier: MIT
//! Chamfer's vertex form (mitcad#3943) in documents with the mock kernel:
//! what reaches the kernel, the names of the new faces whatever the order
//! of the vertices, save and reload, numbers, parameter names and
//! expressions edited and recomputed, Undo and Redo, and invalid forms,
//! values and corners that change nothing. The geometry is checked with the
//! OCCT kernel by geometry.vertex_chamfer and cli.vertex_chamfer.

use serde_json::{Value, json};

use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{Block, block, def, side};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName, VertexName};
use mitcad_model::{Document, FeatureStatus, ModelError};
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, value: Value) -> Result<FeatureUid, ModelError> {
    doc.add_feature(&def(value), None).map(|added| added.uid)
}

fn specs(doc: &Document<MockKernel>) -> Vec<String> {
    doc.kernel().specs.borrow().clone()
}

fn last_cut(doc: &Document<MockKernel>) -> String {
    specs(doc)
        .into_iter()
        .rev()
        .find(|s| s.starts_with("vertex_chamfer "))
        .expect("a vertex chamfer call")
}

fn faces(doc: &Document<MockKernel>, body: BodyUid) -> Vec<String> {
    doc.body_shape(body)
        .unwrap()
        .faces
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// The feature's definition as the `feature` query gives it.
fn saved_def(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let answer: Value = serde_json::from_str(
        &doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
            .unwrap(),
    )
    .unwrap();
    answer["def"].clone()
}

/// The block's top (the far cap of Extrude1).
fn top(b: &Block) -> FaceName {
    FaceName::end(b.extrude, b.region.clone())
}

/// The vertex at the top of the block's corner i (between lines i - 1 and
/// i of the rectangle).
fn top_corner(b: &Block, i: usize) -> VertexName {
    VertexName::new([
        side(b.extrude, 1, (i + 3) % 4),
        side(b.extrude, 1, i),
        top(b),
    ])
    .unwrap()
}

/// The three edges at the top of corner i: the vertical one, then the top
/// edges of lines i - 1 and i.
fn corner_edges(b: &Block, i: usize) -> [EdgeName; 3] {
    let before = side(b.extrude, 1, (i + 3) % 4);
    let after = side(b.extrude, 1, i);
    [
        EdgeName::new(before.clone(), after.clone()),
        EdgeName::new(before, top(b)),
        EdgeName::new(after, top(b)),
    ]
}

fn vertex_face(feature: FeatureUid, vertex: &VertexName) -> String {
    format!("{feature}:vertex({vertex})")
}

#[test]
fn corners_reach_the_kernel_and_are_named_after_their_vertices() {
    let mut b = block();
    let (v0, v2) = (top_corner(&b, 0), top_corner(&b, 2));
    let [e0, e1, e2] = corner_edges(&b, 2);
    let uid = add(
        &mut b.doc,
        json!({"type": "chamfer", "body": b.body, "vertices": [
            {"vertex": v0, "distance": 5},
            {"vertex": v2, "distances": [
                {"edge": e0, "distance": 2}, {"edge": e1, "distance": 4},
                {"edge": e2, "distance": 6}]}]}),
    )
    .unwrap();
    assert_eq!(b.status(uid), FeatureStatus::Ok);
    assert_eq!(
        last_cut(&b.doc),
        format!("vertex_chamfer {uid} {v0}=5; {v2}=[{e0}:2, {e1}:4, {e2}:6]")
    );
    let named = faces(&b.doc, b.body);
    for vertex in [&v0, &v2] {
        assert!(named.contains(&vertex_face(uid, vertex)), "{named:?}");
    }
    // The body's own faces keep their names.
    assert!(named.contains(&top(&b).to_string()), "{named:?}");

    // The same corners listed the other way round: the same names.
    let mut other = block();
    let again = add(
        &mut other.doc,
        json!({"type": "chamfer", "body": other.body, "vertices": [
            {"vertex": v2, "distances": [
                {"edge": e2, "distance": 6}, {"edge": e0, "distance": 2},
                {"edge": e1, "distance": 4}]},
            {"vertex": v0, "distance": 5}]}),
    )
    .unwrap();
    assert_eq!(again, uid);
    let mut first = faces(&b.doc, b.body);
    let mut second = faces(&other.doc, other.body);
    first.sort();
    second.sort();
    assert_eq!(first, second);

    // Saved and opened again: the feature as it was, recomputed alike.
    let saved = b.doc.to_json();
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    opened.recompute();
    assert_eq!(opened.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(saved_def(&opened, uid), saved_def(&b.doc, uid));
    assert_eq!(faces(&opened, b.body), faces(&b.doc, b.body));
    let FeatureDef::Chamfer(chamfer) = &opened.feature(uid).unwrap().def else {
        panic!("a chamfer");
    };
    assert!(chamfer.sets.is_empty());
    assert_eq!(chamfer.vertices.len(), 2);
}

#[test]
fn numbers_names_and_expressions_edit_recompute_undo_and_redo() {
    let mut b = block();
    b.doc.add_parameter("cb", 3.0, "").unwrap();
    let v1 = top_corner(&b, 1);
    let [e0, e1, e2] = corner_edges(&b, 1);
    let uid = add(
        &mut b.doc,
        json!({"type": "chamfer", "body": b.body,
               "vertices": [{"vertex": v1, "distance": "cb"}]}),
    )
    .unwrap();
    assert_eq!(last_cut(&b.doc), format!("vertex_chamfer {uid} {v1}=3"));
    b.doc.set_parameter("cb", 4.0).unwrap();
    assert_eq!(last_cut(&b.doc), format!("vertex_chamfer {uid} {v1}=4"));

    let edited = json!({"type": "chamfer", "body": b.body, "vertices": [{"vertex": v1,
        "distances": [{"edge": e0, "distance": "cb * 2"}, {"edge": e1, "distance": 1.5},
                      {"edge": e2, "distance": "cb + 1"}]}]});
    b.doc.edit_feature(uid, &def(edited)).unwrap();
    assert_eq!(b.status(uid), FeatureStatus::Ok);
    assert_eq!(
        last_cut(&b.doc),
        format!("vertex_chamfer {uid} {v1}=[{e0}:8, {e1}:1.5, {e2}:5]")
    );
    b.doc.set_parameter("cb", 2.0).unwrap();
    assert_eq!(
        last_cut(&b.doc),
        format!("vertex_chamfer {uid} {v1}=[{e0}:4, {e1}:1.5, {e2}:3]")
    );
    let three = saved_def(&b.doc, uid);
    assert!(three["vertices"][0]["distances"].is_array(), "{three}");

    // Undo takes the edit back (the parameter's change first), Redo
    // repeats it.
    b.doc.undo().unwrap();
    b.doc.undo().unwrap();
    let before = saved_def(&b.doc, uid);
    assert!(before["vertices"][0]["distances"].is_null(), "{before}");
    assert!(!before["vertices"][0]["distance"].is_null(), "{before}");
    b.doc.redo().unwrap();
    assert_eq!(
        saved_def(&b.doc, uid)["vertices"][0]["distances"]
            .as_array()
            .map(Vec::len),
        Some(3)
    );
    // Undo of the creation (after the edit and the first change of the
    // parameter) removes it, Redo makes it again.
    b.doc.undo().unwrap();
    b.doc.undo().unwrap();
    b.doc.undo().unwrap();
    assert!(b.doc.feature(uid).is_none());
    assert!(!faces(&b.doc, b.body).contains(&vertex_face(uid, &v1)));
    b.doc.redo().unwrap();
    assert_eq!(b.status(uid), FeatureStatus::Ok);
    assert!(faces(&b.doc, b.body).contains(&vertex_face(uid, &v1)));
}

#[test]
fn invalid_creations_and_edits_change_nothing() {
    let mut b = block();
    let v1 = top_corner(&b, 1);
    let v2 = top_corner(&b, 2);
    let [e0, e1, e2] = corner_edges(&b, 1);
    let body = b.body;
    let before = b.doc.to_json();
    let depth = b.doc.undo_depth();
    let refused = [
        json!({"type": "chamfer", "body": body, "vertices": [{"vertex": v1, "distance": 0}]}),
        json!({"type": "chamfer", "body": body, "vertices": [{"vertex": v1, "distance": -1}]}),
        json!({"type": "chamfer", "body": body, "vertices": [{"vertex": v1, "distance": "nothing_named_so"}]}),
        json!({"type": "chamfer", "body": body, "vertices": [{"vertex": v1, "distance": "1 +"}]}),
        // A vertex listed twice.
        json!({"type": "chamfer", "body": body, "vertices": [
            {"vertex": v1, "distance": 1}, {"vertex": v1, "distance": 2}]}),
        // Three Distances with two of them, or with an edge twice.
        json!({"type": "chamfer", "body": body, "vertices": [{"vertex": v1, "distances": [
            {"edge": e0, "distance": 1}, {"edge": e1, "distance": 1}]}]}),
        json!({"type": "chamfer", "body": body, "vertices": [{"vertex": v1, "distances": [
            {"edge": e0, "distance": 1}, {"edge": e1, "distance": 1}, {"edge": e1, "distance": 2}]}]}),
        json!({"type": "chamfer", "body": body, "vertices": [{"vertex": v1, "distances": [
            {"edge": e0, "distance": 1}, {"edge": e1, "distance": 0}, {"edge": e2, "distance": 2}]}]}),
        // A vertex of a feature that does not come before it.
        json!({"type": "chamfer", "body": body, "vertices": [
            {"vertex": "V{F9:a|F9:b|F9:c}", "distance": 1}]}),
    ];
    for value in refused {
        let error = add(&mut b.doc, value.clone());
        assert!(error.is_err(), "{value}");
        assert_eq!(b.doc.to_json(), before, "{value}");
        assert_eq!(b.doc.undo_depth(), depth, "{value}");
    }
    // Forms the definition refuses: mixed with the edge form, empty,
    // neither or both distances.
    for value in [
        json!({"type": "chamfer", "body": body, "corner": "miter",
               "vertices": [{"vertex": v1, "distance": 1}]}),
        json!({"type": "chamfer", "body": body, "edges": [e0], "vertices": [{"vertex": v1, "distance": 1}]}),
        json!({"type": "chamfer", "body": body, "vertices": []}),
        json!({"type": "chamfer", "body": body, "vertices": [{"vertex": v1}]}),
        json!({"type": "chamfer", "body": body, "vertices": [
            {"vertex": v1, "distance": 1, "distances": [{"edge": e0, "distance": 1}]}]}),
    ] {
        assert!(
            serde_json::from_value::<FeatureDef<mitcad_model::features::ValueInput>>(value.clone())
                .is_err(),
            "{value}"
        );
    }

    // An edit to an invalid definition keeps the feature as it was.
    let uid = add(
        &mut b.doc,
        json!({"type": "chamfer", "body": body, "vertices": [{"vertex": v1, "distance": 2}]}),
    )
    .unwrap();
    let saved = b.doc.to_json();
    let depth = b.doc.undo_depth();
    for value in [
        json!({"type": "chamfer", "body": body, "vertices": [{"vertex": v1, "distance": -1}]}),
        json!({"type": "chamfer", "body": body, "vertices": [
            {"vertex": v1, "distance": 1}, {"vertex": v1, "distance": 1}]}),
    ] {
        assert!(
            b.doc.edit_feature(uid, &def(value.clone())).is_err(),
            "{value}"
        );
        assert_eq!(b.doc.to_json(), saved, "{value}");
        assert_eq!(b.doc.undo_depth(), depth, "{value}");
    }

    // An edit keeps the chamfer's form: the vertex chamfer is no edge
    // chamfer, and an edge chamfer no vertex chamfer.
    let to_edges = json!({"type": "chamfer", "body": body, "edges": [e0],
                          "size": {"type": "equal_distance", "distance": 1}});
    let error = b.doc.edit_feature(uid, &def(to_edges)).unwrap_err();
    assert!(format!("{error:?}").contains("keeps its type"), "{error:?}");
    assert_eq!(b.doc.to_json(), saved);
    let edges = add(
        &mut b.doc,
        json!({"type": "chamfer", "body": body, "edges": [e1],
               "size": {"type": "equal_distance", "distance": 1}}),
    )
    .unwrap();
    let saved = b.doc.to_json();
    let to_vertices = json!({"type": "chamfer", "body": body,
                             "vertices": [{"vertex": v1, "distance": 1}]});
    let error = b.doc.edit_feature(edges, &def(to_vertices)).unwrap_err();
    assert!(format!("{error:?}").contains("keeps its type"), "{error:?}");
    assert_eq!(b.doc.to_json(), saved);
    b.doc.undo().unwrap();

    // A corner the kernel refuses (an edge not at the vertex): the feature
    // fails and the body stays as the feature before it left it.
    let shape_before = b.history(body);
    let failed = add(
        &mut b.doc,
        json!({"type": "chamfer", "body": body, "vertices": [{"vertex": v2, "distances": [
            {"edge": e0, "distance": 1}, {"edge": e1, "distance": 1}, {"edge": e2, "distance": 1}]}]}),
    )
    .unwrap();
    let FeatureStatus::Failed(message) = b.status(failed) else {
        panic!("expected a failure, got {:?}", b.status(failed));
    };
    assert!(
        message.agent_text().contains("is not an edge at vertex"),
        "{}",
        message.agent_text()
    );
    assert_eq!(b.history(body), shape_before);
}
