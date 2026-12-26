// SPDX-License-Identifier: MIT
//! Flatten (mitcad#6260) on the mock kernel: what the kernel is asked for
//! (the faces, the cut edges, the seam's point given as a point, a vertex or
//! a place on an edge, the placement), the new surface body and its folds,
//! the net following its source, saved and opened, and what is refused
//! before or by the kernel. The geometry is `geometry.flatten`'s
//! (`geometry/tests/test_flatten.cpp`) and `cli.flatten_net`'s.

use mitcad_model_commands::prelude::*;
use serde_json::{Value, json};

use mitcad_model::datum::CurveGeometry;
use mitcad_model::exchange::BodyKind;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::{Kernel, KernelError};
use mitcad_model::test_support::{Block, block, corner, def, side, top_edge};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::FaceName;
use mitcad_model::{Document, FeatureStatus};

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

fn refused(doc: &mut Document<MockKernel>, value: Value) -> String {
    match doc.add_feature(&def(value.clone()), None) {
        Ok(added) => panic!("{value} was added as {}", added.uid),
        Err(e) => e.to_string(),
    }
}

fn ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    let status = doc.status(uid).cloned().expect("recomputed");
    assert!(status.is_ok(), "{uid}: {status:?}");
}

fn failure(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match doc.status(uid).cloned().expect("recomputed") {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("{uid} did not fail: {other:?}"),
    }
}

fn body(text: &str) -> BodyUid {
    text.parse().unwrap()
}

/// The last call of `flatten_faces`, as the mock kernel records it.
fn asked(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|s| s.starts_with("flatten "))
        .cloned()
        .expect("flatten_faces was called")
}

/// Makes the mock kernel measure along the block's edges, `edge` a straight
/// line of 60 mm along x.
fn measured_edge(kernel: &MockKernel, edge: &str) {
    kernel.edge_paths.set(true);
    kernel.edge_curves.borrow_mut().insert(
        edge.to_owned(),
        CurveGeometry::Line {
            start: [0.0, 0.0, 20.0],
            end: [60.0, 0.0, 20.0],
        },
    );
}

/// Two walls of the block of 60 x 40 x 20 (F2.b0) that share an upright
/// edge, and that edge.
fn walls(b: &Block) -> ([FaceName; 2], String) {
    (
        [side(b.extrude, 1, 0), side(b.extrude, 1, 1)],
        corner(b.extrude, 1, 1).to_string(),
    )
}

#[test]
fn faces_laid_flat_are_a_new_surface_body_with_their_fold() {
    let mut b = block();
    let (faces, _) = walls(&b);
    let uid = add(
        &mut b.doc,
        json!({"type": "flatten", "body": b.body, "faces": faces}),
    );
    ok(&b.doc, uid);
    assert_eq!(
        asked(&b.doc),
        "flatten 2 faces, cut [], seam none, in place"
    );
    let flat = body("F3.b0");
    assert_eq!(b.doc.bodies().len(), 2);
    let shape = b.doc.body_shape(flat).expect("the flat body");
    assert_eq!(b.doc.kernel().body_kind(shape).unwrap(), BodyKind::Sheet);
    let names: Vec<String> = shape.faces.iter().map(ToString::to_string).collect();
    assert_eq!(
        names,
        faces
            .iter()
            .map(|f| format!("F3:flat({f})"))
            .collect::<Vec<_>>()
    );
    // Its fold, for the bend lines of its DXF, turned over with its face.
    let seen: FaceName = names[0].parse().unwrap();
    let folds = b.doc.flat_folds(flat, &seen).unwrap();
    assert_eq!(folds.len(), 1);
    assert!(folds[0].angle > 0.0);
    assert!(b.doc.flat_folds(b.body, &faces[0]).unwrap().is_empty());
    add(&mut b.doc, json!({"type": "reverse_normal", "body": flat}));
    let turned = b.doc.flat_folds(flat, &seen).unwrap();
    assert_eq!(turned.len(), 1);
    assert!(turned[0].angle < 0.0);
}

#[test]
fn a_cut_edge_and_the_placement_reach_the_kernel() {
    let mut b = block();
    let (faces, edge) = walls(&b);
    let uid = add(
        &mut b.doc,
        json!({"type": "flatten", "body": b.body, "faces": faces, "cut_edges": [edge],
               "placement": "on_xy_plane"}),
    );
    ok(&b.doc, uid);
    assert_eq!(
        asked(&b.doc),
        format!("flatten 2 faces, cut [{edge}], seam none, on xy")
    );
    let seen: FaceName = format!("F3:flat({})", faces[0]).parse().unwrap();
    assert!(b.doc.flat_folds(body("F3.b0"), &seen).unwrap().is_empty());
    // A whole body: every face.
    let whole = add(&mut b.doc, json!({"type": "flatten", "body": b.body}));
    ok(&b.doc, whole);
    assert_eq!(
        asked(&b.doc),
        "flatten 6 faces, cut [], seam none, in place"
    );
}

#[test]
fn the_seam_is_a_point_or_a_place_on_an_edge() {
    let mut b = block();
    let edge = top_edge(b.extrude, 1, &b.region, 0).to_string();
    measured_edge(b.doc.kernel(), &edge);
    let faces = json!([side(b.extrude, 1, 0)]);
    let point = add(
        &mut b.doc,
        json!({"type": "flatten", "body": b.body, "faces": faces, "seam": "origin"}),
    );
    ok(&b.doc, point);
    assert_eq!(
        asked(&b.doc),
        "flatten 1 faces, cut [], seam [0, 0, 0], in place"
    );
    let on_edge = json!({"type": "flatten", "body": b.body, "faces": faces,
                         "seam_edge": {"body": b.body, "edges": [edge]}, "seam_position": 0.25});
    let placed = add(&mut b.doc, on_edge.clone());
    ok(&b.doc, placed);
    assert_eq!(
        asked(&b.doc),
        "flatten 1 faces, cut [], seam [15, 0, 20], in place"
    );

    // Outside the edge.
    let mut outside = on_edge.clone();
    outside["seam_position"] = json!(1.5);
    let outside = add(&mut b.doc, outside);
    assert!(
        failure(&b.doc, outside).contains("the seam position must be from 0 to 1 along the edge"),
        "{}",
        failure(&b.doc, outside)
    );
    // Both ways at once, an edge as a point, two edges.
    let mut both = on_edge.clone();
    both["seam"] = json!("origin");
    assert!(refused(&mut b.doc, both).contains("give a point or a place on an edge"));
    let as_point = json!({"type": "flatten", "body": b.body, "faces": faces,
                          "seam": {"body": b.body, "edge": edge}});
    assert!(refused(&mut b.doc, as_point).contains("the seam point is a vertex or a point"));
    let mut two = on_edge;
    two["seam_edge"]["edges"] = json!([edge, top_edge(b.extrude, 1, &b.region, 1).to_string()]);
    assert!(refused(&mut b.doc, two).contains("the seam point lies on one edge"));
}

#[test]
fn the_net_follows_its_source_and_is_saved() {
    let mut b = block();
    let (faces, edge) = walls(&b);
    measured_edge(b.doc.kernel(), &edge);
    let uid = add(
        &mut b.doc,
        json!({"type": "flatten", "body": b.body, "faces": faces,
               "seam_edge": {"body": b.body, "edges": [edge]}, "seam_position": "0.2",
               "placement": "on_xy_plane"}),
    );
    ok(&b.doc, uid);
    let calls = |doc: &Document<MockKernel>| {
        doc.kernel()
            .specs
            .borrow()
            .iter()
            .filter(|s| s.starts_with("flatten "))
            .count()
    };
    let before = calls(&b.doc);
    // The block higher: laid flat again.
    b.doc.set_parameter("d3", 30.0).unwrap();
    ok(&b.doc, uid);
    assert_eq!(calls(&b.doc), before + 1);

    let kernel = MockKernel::default();
    measured_edge(&kernel, &edge);
    let mut opened = Document::from_json(&b.doc.to_json(), kernel).unwrap();
    opened.recompute();
    ok(&opened, uid);
    assert_eq!(
        opened.feature(uid).unwrap().def,
        b.doc.feature(uid).unwrap().def
    );
    // The folds are there without a result kept in the file.
    let seen: FaceName = format!("F3:flat({})", faces[0]).parse().unwrap();
    assert_eq!(opened.flat_folds(body("F3.b0"), &seen).unwrap().len(), 1);
}

#[test]
fn the_kernel_s_refusal_is_the_feature_s_error() {
    let mut b = block();
    let (faces, _) = walls(&b);
    b.doc
        .kernel()
        .face_bendings
        .borrow_mut()
        .insert(faces[1].to_string(), 5.0);
    let uid = add(
        &mut b.doc,
        json!({"type": "flatten", "body": b.body, "faces": faces}),
    );
    assert!(failure(&b.doc, uid).contains(KernelError::FLATTEN_TWO_WAYS));
    // An edge the body does not have.
    let gone = add(
        &mut b.doc,
        json!({"type": "flatten", "body": b.body, "faces": [faces[0]],
               "cut_edges": ["E{F2:end(r{c9})|F2:side(c9)}"]}),
    );
    assert!(!failure(&b.doc, gone).is_empty());
}
