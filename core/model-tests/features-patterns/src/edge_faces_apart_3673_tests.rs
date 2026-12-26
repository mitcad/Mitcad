// SPDX-License-Identifier: MIT
//! An edge a feature found before, whose two faces are still on the body
//! but no longer meet after a change, is refused as gone because they no
//! longer meet; an edge between faces that never met (a name that was never
//! an edge) keeps the general refusal (mitcad#3673, a follow-up of
//! mitcad#3554: a vise's rounding whose edges a parameter change took away,
//! the groove's end moving off the jaw's end).
//!
//! What tells the two apart is what the feature found in the recomputes
//! before (`recompute::Cache::found_edges`): the timeline as it is now has
//! neither edge.

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::notice::NoticePlace;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName};
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

const RECT: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
/// The block's front face (line c1 between c4 and c2), its right face (c2
/// between c1 and c3) and its back face (c3 between c2 and c4).
const FRONT: &str = "F2:side(c1[c4,c2])";
const RIGHT: &str = "F2:side(c2[c1,c3])";
const BACK: &str = "F2:side(c3[c2,c4])";
const GONE: &str = "an edge is gone: the two faces it ran between no longer meet";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn status(doc: &Document<MockKernel>, uid: u64) -> FeatureStatus {
    doc.status(FeatureUid(uid)).cloned().expect("recomputed")
}

fn name(text: &str) -> FaceName {
    text.parse().unwrap()
}

/// The one side face of Extrude1 (F2) on `curve`, as the body has it now.
fn side(doc: &Document<MockKernel>, curve: &str) -> FaceName {
    let prefix = format!("F2:side({curve}[");
    let found: Vec<FaceName> = doc
        .body_shape(BodyUid::new(FeatureUid(2), 0))
        .expect("the body")
        .faces
        .iter()
        .filter(|f| f.to_string().starts_with(&prefix))
        .cloned()
        .collect();
    assert_eq!(found.len(), 1, "{prefix}: {found:?}");
    found[0].clone()
}

/// Sketch1 (F1) with a 60 x 40 rectangle (c1..c4) extruded 10 by Extrude1 (F2).
fn block(kernel: MockKernel) -> Document<MockKernel> {
    let mut doc = Document::new(kernel);
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": 60, "height": 40}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": RECT}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}),
    );
    assert_eq!(status(&doc, 2), FeatureStatus::Ok);
    doc
}

fn block_with_fillet(edges: &[EdgeName]) -> Document<MockKernel> {
    let mut doc = block(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "fillet", "body": "F2.b0",
               "edges": edges, "radius": 2}}),
    );
    doc
}

/// The failure of the feature following Extrude1.
fn failure(doc: &Document<MockKernel>) -> mitcad_model::notice::FeatureError {
    match status(doc, 3) {
        FeatureStatus::Failed(error) => error,
        other => panic!("the feature is {other:?}"),
    }
}

fn round_sketch_corner(doc: &mut Document<MockKernel>) {
    command(
        doc,
        json!({"cmd": "sketch.fillet", "sketch": "F1", "a": "c1", "b": "c2", "radius": 3}),
    );
    assert_eq!(status(doc, 2), FeatureStatus::Ok);
}

#[test]
fn an_edge_whose_faces_no_longer_meet_is_refused_as_gone() {
    // The block's corner edge between its front and its right face.
    let corner = EdgeName::new(name(FRONT), name(RIGHT));
    let mut doc = block_with_fillet(std::slice::from_ref(&corner));
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);

    // A rounded corner in the sketch between c1 and c2: the front and the
    // right face are still on the body (by their curves, under new names)
    // but the round's face lies between them, so they no longer meet and
    // the edge is gone. The timeline as it is now never had it.
    round_sketch_corner(&mut doc);
    let (front, right) = (side(&doc, "c1"), side(&doc, "c2"));
    assert_ne!(front.to_string(), FRONT);
    assert_ne!(right.to_string(), RIGHT);
    let check = |doc: &Document<MockKernel>, when: &str| {
        let error = failure(doc);
        // The person reads why, in words, without names.
        assert_eq!(error.message, GONE, "{when}: {error:?}");
        assert!(!error.message.contains("F2"), "{when}: {error:?}");
        // The two faces are painted, and the edge.
        for place in [
            NoticePlace::face(front.to_string()).in_body("F2.b0"),
            NoticePlace::face(right.to_string()).in_body("F2.b0"),
            NoticePlace::edge(corner.to_string()).in_body("F2.b0"),
        ] {
            assert!(
                error.places.contains(&place),
                "{when}: {place:?} in {error:?}"
            );
        }
        // Agents read the edge and its faces as the body has them.
        let detail = format!(
            "edge {corner} is gone: its faces {front} and {right} are on the body but no \
             longer meet"
        );
        assert!(
            error.agent_text().starts_with(&detail),
            "{when}: {}",
            error.agent_text()
        );
    };
    check(&doc, "after the sketch change");

    // Undone, the fillet finds its edge again; redone, it is gone again.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    command(&mut doc, json!({"cmd": "redo"}));
    check(&doc, "redone");

    // Recompute All evaluates every feature again and says the same.
    command(&mut doc, json!({"cmd": "recompute", "all": true}));
    check(&doc, "after Recompute All");

    // Saving only after the edge was lost keeps the earlier observation
    // even though reopening cannot build the fillet once on its old inputs.
    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    check(&reopened, "after reopening without cached results");

    // Saving during a rollback with the original marker is equivalent.
    // The feature still knows the missing edge when it is evaluated again.
    doc.set_marker(2).unwrap();
    assert_eq!(doc.to_json_with_marker(3), saved);
    let mut rolled = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    rolled.set_marker(3).unwrap();
    check(
        &rolled,
        "after reopening a rolled-back design and restoring its marker",
    );

    // A replacement pick drops evidence about the removed edge even
    // though the feature still fails.
    let never = EdgeName::new(name(FRONT), name(BACK));
    command(
        &mut reopened,
        json!({"cmd": "edit_feature", "uid": "F3", "def": {"type": "fillet",
               "body": "F2.b0", "edges": [never], "radius": 2}}),
    );
    assert!(!reopened.to_json().contains("\"found_edges\""));
}

#[test]
fn a_pipe_reports_when_faces_along_its_edge_path_no_longer_meet() {
    let kernel = MockKernel::default();
    kernel.box_edge_curves.set(true);
    let mut doc = block(kernel);
    let corner = EdgeName::new(name(FRONT), name(RIGHT));
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "pipe",
               "path": {"body": "F2.b0", "edges": [corner]}, "size": 0.2,
               "operation": "new_body"}}),
    );
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);

    round_sketch_corner(&mut doc);
    let error = failure(&doc);
    assert!(error.message.ends_with(GONE), "{error:?}");
    assert!(!error.message.contains("F2"), "{error:?}");
    for curve in ["c1", "c2"] {
        let face = side(&doc, curve);
        assert!(
            error
                .places
                .contains(&NoticePlace::face(face.to_string()).in_body("F2.b0")),
            "{face}: {error:?}"
        );
    }
}

#[test]
fn an_edge_between_faces_that_never_met_keeps_the_general_refusal() {
    // The block's front and back faces: both on the body, never meeting.
    let never = EdgeName::new(name(FRONT), name(BACK));
    let doc = block_with_fillet(std::slice::from_ref(&never));
    let error = failure(&doc);
    assert_eq!(error.message, "the body has no such edge", "{error:?}");
    assert!(
        error
            .agent_text()
            .starts_with(&format!("the body has no edge {never}")),
        "{}",
        error.agent_text()
    );

    // So does an edge of a face that is not on the body at all.
    let absent = EdgeName::new(name(BACK), name("F2:side(c9[c7,c8])"));
    let error = failure(&block_with_fillet(std::slice::from_ref(&absent)));
    assert_eq!(error.message, "the body has no such edge", "{error:?}");
    assert!(
        !error.agent_text().contains("no longer meet"),
        "{}",
        error.agent_text()
    );

    // A fillet that found another edge before, given that name too: the
    // name it never found keeps the general refusal.
    let corner = EdgeName::new(name(FRONT), name(RIGHT));
    let mut doc = block_with_fillet(std::slice::from_ref(&corner));
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F3", "def": {"type": "fillet",
               "body": "F2.b0", "edges": [never, corner], "radius": 2}}),
    );
    let error = failure(&doc);
    assert_eq!(error.message, "the body has no such edge", "{error:?}");
    assert!(
        !error.agent_text().contains("no longer meet"),
        "{}",
        error.agent_text()
    );
}
