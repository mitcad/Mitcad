// SPDX-License-Identifier: MIT
//! Rebuild Surface (mitcad#6976) on the mock kernel: what the kernel is
//! asked for (the faces, the tolerance, the fewest control points or a
//! chosen degree and spans, the edges' continuity), the body and its faces
//! kept, the preview's report for the panel's readout, saved and opened,
//! and what is refused before or by the kernel. The geometry is
//! `geometry.rebuild_surface`'s (`geometry/tests/test_rebuild_surface.cpp`)
//! and `cli.rebuild_surface`'s.

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::KernelError;
use mitcad_model::test_support::{Block, block, def};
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

fn ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    let status = doc.status(uid).cloned().expect("recomputed");
    assert!(status.is_ok(), "{uid}: {status:?}");
}

fn faces(doc: &Document<MockKernel>, body: BodyUid) -> Vec<String> {
    doc.body_shape(body)
        .expect("the body")
        .faces
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// The last call of `rebuild_surface`, as the mock kernel records it.
fn asked(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|s| s.starts_with("rebuild_surface("))
        .cloned()
        .expect("rebuild_surface was called")
}

fn preview(doc: &mut Document<MockKernel>, value: &Value) -> Value {
    let command = json!({"cmd": "add_feature", "def": value});
    serde_json::from_str(&doc.preview(&command.to_string()).unwrap()).unwrap()
}

/// The block (F2) and the walls of its profile as a surface body, F3.b0.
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

#[test]
fn faces_are_rebuilt_in_their_body() {
    let (mut b, walls) = block_and_walls();
    let names = faces(&b.doc, walls);
    // Every face, the fewest control points, tangent at the edges.
    let uid = add(
        &mut b.doc,
        json!({"type": "rebuild_surface", "body": walls, "tolerance": 0.02}),
    );
    ok(&b.doc, uid);
    assert_eq!(
        asked(&b.doc),
        "rebuild_surface(0 faces, 0.02, automatic, g1)"
    );
    // The body keeps its id and its faces their names.
    assert_eq!(b.doc.bodies().len(), 2);
    assert_eq!(faces(&b.doc, walls), names);
    assert!(
        b.doc
            .body_shape(walls)
            .unwrap()
            .history
            .starts_with("rebuilt(")
    );
    b.doc.undo();
    // One face, a chosen degree and spans, its curvature kept too.
    let uid = add(
        &mut b.doc,
        json!({"type": "rebuild_surface", "body": walls, "faces": [names[1]], "tolerance": "0.05 mm",
               "degree": 5, "spans_u": 12, "spans_v": 1, "continuity": "g2"}),
    );
    ok(&b.doc, uid);
    assert_eq!(
        asked(&b.doc),
        "rebuild_surface(1 faces, 0.05, degree 5, 12 x 1 spans, g2)"
    );

    let mut opened = Document::from_json(&b.doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    ok(&opened, uid);
    assert_eq!(
        opened.feature(uid).unwrap().def,
        b.doc.feature(uid).unwrap().def
    );
}

#[test]
fn the_preview_reports_what_became_of_each_face() {
    let (mut b, walls) = block_and_walls();
    let names = faces(&b.doc, walls);
    b.doc
        .kernel()
        .face_bendings
        .borrow_mut()
        .insert(names[1].clone(), 5.0);
    let report = preview(
        &mut b.doc,
        &json!({"type": "rebuild_surface", "body": walls, "faces": [names[0], names[1]],
                "tolerance": 0.02}),
    );
    assert_eq!(report["status"], "ok", "{report}");
    assert_eq!(
        report["rebuilt_faces"],
        json!([{"face": names[0], "outcome": "rebuilt", "before": [77, 6], "after": [8, 6],
                "deviation": 0.01, "at": [0.0, 0.0, 0.0]},
               {"face": names[1], "outcome": "other_surface", "before": [0, 0], "after": [0, 0],
                "deviation": 0.0, "at": [0.0, 0.0, 0.0]}])
    );
    // A preview that failed reports its reason alone, another feature none.
    let failed = preview(
        &mut b.doc,
        &json!({"type": "rebuild_surface", "body": walls, "tolerance": 0.0005}),
    );
    assert_eq!(failed["status"], "error", "{failed}");
    assert!(failed.get("rebuilt_faces").is_none(), "{failed}");
    let other = preview(
        &mut b.doc,
        &json!({"type": "fair_surface", "body": walls, "tolerance": 0.1}),
    );
    assert!(other.get("rebuilt_faces").is_none(), "{other}");
}

#[test]
fn a_rebuild_that_cannot_be_is_refused() {
    let (mut b, walls) = block_and_walls();
    // The kernel's refusal is the feature's error.
    let uid = add(
        &mut b.doc,
        json!({"type": "rebuild_surface", "body": walls, "tolerance": 0.0005}),
    );
    let Some(FeatureStatus::Failed(error)) = b.doc.status(uid).cloned() else {
        panic!("{uid} did not fail");
    };
    assert_eq!(error.message, KernelError::REBUILD_SURFACE_NONE_WITHIN);
    b.doc.undo();
    let rebuild = |more: Value| {
        let mut value = json!({"type": "rebuild_surface", "body": walls, "tolerance": 0.02});
        for (key, field) in more.as_object().unwrap() {
            value[key] = field.clone();
        }
        value
    };
    let cases = [
        (
            json!({"tolerance": 0}),
            "the rebuild tolerance must be greater than zero",
        ),
        (json!({"degree": 3}), "a degree and spans both ways"),
        (
            json!({"spans_u": 3, "spans_v": 3}),
            "a degree and spans both ways",
        ),
        (
            json!({"degree": 1, "spans_u": 3, "spans_v": 3}),
            "a whole number from 2 to 7, got 1",
        ),
        (
            json!({"degree": 3, "spans_u": 3, "spans_v": 0}),
            "a whole number from 1 to 200, got 0",
        ),
        (json!({"faces": ["F2:nothing"]}), "F2:nothing"),
    ];
    for (more, expected) in cases {
        let value = rebuild(more);
        let error = match value.get("faces") {
            // (A face the body does not have fails when it is computed.)
            Some(_) => {
                let uid = add(&mut b.doc, value);
                match b.doc.status(uid).cloned() {
                    Some(FeatureStatus::Failed(error)) => error.agent_text().to_owned(),
                    other => panic!("{uid}: {other:?}"),
                }
            }
            None => refused(&mut b.doc, value),
        };
        assert!(error.contains(expected), "{error}");
    }
}
