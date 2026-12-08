// SPDX-License-Identifier: MIT
//! Extend by a negative distance and up to an object on the mock kernel
//! (mitcad#3666, GitHub mitcad/Mitcad#1236): a negative distance goes to the
//! kernel as it is (a setback), a zero one is refused; the "To Object"
//! extent takes sketch curves, a body's edge, a face, a body or a plane,
//! follows its target when the target moves, keeps it through saving and
//! reopening, and fails cleanly when the target is gone. Definitions with a
//! positive distance read as before. The geometry is checked with OCCT by
//! `geometry/tests/test_extend_setback_to.cpp` (`geometry.extend_setback_to`).

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::test_support::{Block, block, corner, def, top_edge};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

fn refused(doc: &mut Document<MockKernel>, value: Value) -> String {
    match doc.add_feature(&def(value.clone()), None) {
        Ok(added) => panic!("{value} was added as {}", added.uid),
        Err(e) => e.to_string(),
    }
}

fn failure(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match doc.status(uid).cloned().expect("recomputed") {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("{uid} did not fail: {other:?}"),
    }
}

fn ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    let status = doc.status(uid).cloned().expect("recomputed");
    assert!(status.is_ok(), "{uid}: {status:?}");
}

fn specs(doc: &Document<MockKernel>, prefix: &str) -> Vec<String> {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with(prefix))
        .cloned()
        .collect()
}

/// The block (Body1, F2.b0) and a surface body of walls round its sketch's
/// rectangle (F3.b0), 10 high.
fn block_and_walls() -> (Block, BodyUid) {
    let mut b = block();
    let walls = add(
        &mut b.doc,
        json!({"type": "extrude", "profiles": [{"sketch": b.sketch, "region": b.region}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body",
               "surface": true}),
    );
    ok(&b.doc, walls);
    (b, "F3.b0".parse().unwrap())
}

fn line(doc: &mut Document<MockKernel>, sketch: FeatureUid, a: [f64; 2], b: [f64; 2]) -> String {
    let value = json!({"cmd": "sketch.add_line", "sketch": sketch, "start": a, "end": b});
    let result: Value = serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap();
    result["made"][0].as_str().unwrap().to_owned()
}

#[test]
fn a_negative_distance_sets_the_boundary_back_and_zero_is_refused() {
    let (mut b, walls) = block_and_walls();
    let edge = corner(FeatureUid(3), 1, 1).to_string();
    let back = add(
        &mut b.doc,
        json!({"type": "extend_surface", "body": walls, "edges": [edge], "distance": -3}),
    );
    ok(&b.doc, back);
    // The body keeps its id: no new body.
    assert_eq!(b.doc.bodies().len(), 2);
    // A positive distance extends as before, in its mode.
    let grown = add(
        &mut b.doc,
        json!({"type": "extend_surface", "body": walls, "edges": [edge], "distance": 4,
               "mode": "curvature"}),
    );
    ok(&b.doc, grown);
    assert_eq!(
        specs(&b.doc, "extend_surface("),
        [
            "extend_surface(1 edges, 0 openings, -3, natural)",
            "extend_surface(1 edges, 0 openings, 4, curvature)",
        ]
    );
    // Old definitions are written back as they were.
    let saved = b.doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded
        .command(&json!({"cmd": "recompute"}).to_string())
        .unwrap();
    ok(&loaded, grown);
    let error = refused(
        &mut b.doc,
        json!({"type": "extend_surface", "body": walls, "edges": [edge], "distance": 0}),
    );
    assert!(error.contains("must not be zero"), "{error}");
}

#[test]
fn extend_runs_up_to_curves_an_edge_a_face_a_body_or_a_plane() {
    let (mut b, walls) = block_and_walls();
    let edge = corner(FeatureUid(3), 1, 1).to_string();
    let sketch_line = line(&mut b.doc, b.sketch, [-10.0, 60.0], [70.0, 60.0]);
    let block_edge = top_edge(b.extrude, 1, &b.region, 0);
    b.doc.kernel().named_curves.borrow_mut().insert(
        block_edge.to_string(),
        Curve3::Line {
            start: [0.0, 0.0, 20.0],
            end: [60.0, 0.0, 20.0],
        },
    );
    let cases = [
        (
            json!({"sketch": b.sketch, "curves": [sketch_line]}),
            "1 curves",
        ),
        (
            json!({"body": b.body, "edge": block_edge.to_string()}),
            "1 curves",
        ),
        (
            json!({"body": b.body, "face": format!("F2:end({})", b.region)}),
            &*format!("face F2:end({})", b.region),
        ),
        (json!({"body": b.body}), "body"),
        // The plane's normal as the mock writes it.
        (json!("xy"), "plane "),
    ];
    for (to, target) in cases {
        let uid = add(
            &mut b.doc,
            json!({"type": "extend_surface", "body": walls, "edges": [edge], "to": to,
                   "mode": "tangent"}),
        );
        ok(&b.doc, uid);
        let made = specs(&b.doc, "extend_surface_to").last().unwrap().clone();
        assert!(
            made.starts_with(&format!("extend_surface_to(1 edges, 0 openings, {target}"))
                && made.ends_with(", tangent)"),
            "{made}"
        );
        b.doc.undo();
    }
    // A distance and an object, neither, or the body itself are refused.
    let both = refused(
        &mut b.doc,
        json!({"type": "extend_surface", "body": walls, "edges": [edge], "distance": 2,
               "to": "xy"}),
    );
    assert!(both.contains("not both"), "{both}");
    let neither = refused(
        &mut b.doc,
        json!({"type": "extend_surface", "body": walls, "edges": [edge]}),
    );
    assert!(neither.contains("a distance or an object"), "{neither}");
    let itself = refused(
        &mut b.doc,
        json!({"type": "extend_surface", "body": walls, "edges": [edge], "to": {"body": walls}}),
    );
    assert!(itself.contains("up to itself"), "{itself}");
    // A vertex bounds nothing.
    let vertex = refused(
        &mut b.doc,
        json!({"type": "extend_surface", "body": walls, "edges": [edge],
               "to": {"sketch": b.sketch, "point": "p1"}}),
    );
    assert!(vertex.contains("the object to extend up to"), "{vertex}");
}

#[test]
fn an_extend_up_to_a_face_follows_it_and_keeps_it_through_saving() {
    let (mut b, walls) = block_and_walls();
    let edge = corner(FeatureUid(3), 1, 1).to_string();
    let face = format!("F2:end({})", b.region);
    let uid = add(
        &mut b.doc,
        json!({"type": "extend_surface", "body": walls, "edges": [edge],
               "to": {"body": b.body, "face": face}}),
    );
    ok(&b.doc, uid);
    let made = specs(&b.doc, "extend_surface_to").len();
    // The block made taller moves the face: the extend is made again.
    b.doc.set_parameter("d3", 30.0).unwrap();
    ok(&b.doc, uid);
    assert!(specs(&b.doc, "extend_surface_to").len() > made);
    // Saved and opened again, the target is the same face.
    let saved = b.doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert!(
        file.to_string().contains(&format!("\"face\":\"{face}\"")),
        "{file}"
    );
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded
        .command(&json!({"cmd": "recompute"}).to_string())
        .unwrap();
    ok(&loaded, uid);
    assert_eq!(
        specs(&loaded, "extend_surface_to").last().unwrap(),
        &format!("extend_surface_to(1 edges, 0 openings, face {face}, natural)")
    );
}

#[test]
fn an_extend_up_to_a_target_that_is_gone_fails_cleanly() {
    let (mut b, walls) = block_and_walls();
    let edge = corner(FeatureUid(3), 1, 1).to_string();
    // A face of the block that it does not have.
    let uid = add(
        &mut b.doc,
        json!({"type": "extend_surface", "body": walls, "edges": [edge],
               "to": {"body": b.body, "face": "F2:side(c9)"}}),
    );
    let error = failure(&b.doc, uid);
    assert!(!error.is_empty());
    assert!(specs(&b.doc, "extend_surface_to").is_empty(), "{error}");
}
