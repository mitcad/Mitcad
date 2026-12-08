// SPDX-License-Identifier: MIT
//! An edge whose two faces are both still on the body but no longer meet
//! is refused in words as gone, not as a name the body lacks (mitcad#3554:
//! a vise's jaw stays where the file's fixed lines put it while a
//! parameter moves the groove's end away from it, and the edges a
//! rounding named between the two ends are no more; the source design
//! refuses the same change for the same reason).

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName};
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

const RECT: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn status(doc: &Document<MockKernel>, uid: u64) -> FeatureStatus {
    doc.status(FeatureUid(uid)).cloned().expect("recomputed")
}

/// Sketch1 (F1) with a 60 x 40 rectangle (c1..c4) extruded 10 by Extrude1
/// (F2).
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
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

#[test]
fn an_edge_between_faces_that_no_longer_meet_is_refused_as_gone() {
    let mut doc = block();
    let name = |text: &str| -> FaceName { text.parse().unwrap() };
    // The block's start and end: both on the body, never meeting.
    let edge = EdgeName::new(
        name(&format!("F2:start({RECT})")),
        name(&format!("F2:end({RECT})")),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "fillet", "body": "F2.b0",
               "edges": [edge], "radius": 2}}),
    );
    let FeatureStatus::Failed(error) = status(&doc, 3) else {
        panic!("the fillet did not fail");
    };
    // The person reads why in words, without names.
    assert_eq!(
        error.message, "an edge is gone: the two faces it ran between no longer meet",
        "{error:?}"
    );
    assert!(!error.message.contains("F2"), "{error:?}");
    // Agents read the edge and its faces.
    assert!(
        error.agent_text().starts_with(&format!(
            "edge {edge} is gone: its faces F2:start({RECT}) and F2:end({RECT}) are on the body \
             but no longer meet"
        )),
        "{}",
        error.agent_text()
    );
}

#[test]
fn an_edge_whose_face_is_not_on_the_body_is_still_a_missing_name() {
    let mut doc = block();
    let name = |text: &str| -> FaceName { text.parse().unwrap() };
    let edge = EdgeName::new(name(&format!("F2:end({RECT})")), name("F9:side(c1)"));
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "fillet", "body": "F2.b0",
               "edges": [edge], "radius": 2}}),
    );
    let FeatureStatus::Failed(error) = status(&doc, 3) else {
        panic!("the fillet did not fail");
    };
    assert!(!error.message.contains("no longer meet"), "{error:?}");
}
