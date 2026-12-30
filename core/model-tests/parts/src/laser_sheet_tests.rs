// SPDX-License-Identifier: MIT
//! Laser sheet's joints (mitcad#1939; reference/sheet-metal.md "Finger Joint", "T-Nut
//! Slot", "Flat Pack") in documents with the mock kernel: the refusals
//! in words. The plates and the volumes are checked with OCCT in `cli.sheet_laser_joints`
//! (`tools/cli/tests/sheet_laser_joints.json`); the joints' plans in the
//! features' own unit tests.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, ModelError};

fn add(doc: &mut Document<MockKernel>, value: Value) -> Result<FeatureUid, ModelError> {
    doc.add_feature(&def(value), None).map(|added| added.uid)
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn error(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match status(doc, uid) {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

fn plate(doc: &mut Document<MockKernel>, corner: [f64; 2], size: [f64; 3]) {
    add(
        doc,
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"},
               "corner": corner, "length": size[0], "width": size[1], "height": size[2],
               "operation": "new_body"}),
    )
    .unwrap();
}

/// A front plate 100 x 6 x 60 (F1.b0) and a side plate 6 x 80 x 60
/// (F2.b0) overlapping at the corner.
fn corner() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    plate(&mut doc, [0.0, 0.0], [100.0, 6.0, 60.0]);
    plate(&mut doc, [0.0, 0.0], [6.0, 80.0, 60.0]);
    doc
}

#[test]
fn finger_joint_refusals_are_in_words() {
    let mut doc = corner();
    plate(&mut doc, [300.0, 0.0], [6.0, 80.0, 60.0]);
    let apart = add(
        &mut doc,
        json!({"type": "finger_joint", "bodies": ["F1.b0", "F3.b0"]}),
    )
    .unwrap();
    assert!(error(&doc, apart).starts_with("the two plates do not meet"));
    let one = add(
        &mut doc,
        json!({"type": "finger_joint", "bodies": ["F1.b0"]}),
    )
    .unwrap_err()
    .to_string();
    assert!(one.contains("needs at least two plates"), "{one}");
    let narrow = add(
        &mut doc,
        json!({"type": "finger_joint", "bodies": ["F1.b0", "F2.b0"], "count": 300,
               "clearance": 0.2}),
    )
    .unwrap();
    assert!(error(&doc, narrow).contains("too narrow for the clearance"));
}
