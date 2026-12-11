// SPDX-License-Identifier: MIT
//! A Combine Join whose union lost a body names it (mitcad#4219, MitCad
//! Cloud #1559): "the union lost material of the shapes it joins" alone
//! did not tell the reporter which body to move. The geometry kernel lists
//! the inputs its union lost in the error's detail
//! (`KernelError::UNION_LOST_INPUTS`, the target first, then the tools)
//! with a point inside each; the Join's message names those bodies and
//! what they could not be joined to as the browser names them and says
//! what to do, its places the kernel's points, its detail the bodies' ids
//! and the kernel's text. The feature fails as before: the target keeps
//! its shape and the tools stay. A failure that lists no body is the
//! kernel's message as it was. The mock kernel fails the union with the
//! text the geometry writes.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::KernelError;
use mitcad_model::notice::NoticePlace;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const LOST: &str = "the union lost material of the shapes it joins";

fn cube(corner: [f64; 2], size: f64) -> Value {
    json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": corner,
           "length": size, "width": size, "height": size, "operation": "new_body"})
}

/// A hemisphere's stand-in (`F1.b0`, renamed `Hemi_BOTTOM` as the
/// reporter's was) and two small blocks set into it (`F2.b0`, `F3.b0`,
/// with their default names).
fn bodies() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for (corner, size) in [([0.0, 0.0], 20.0), ([2.0, 2.0], 4.0), ([12.0, 2.0], 4.0)] {
        doc.add_feature(&def(cube(corner, size)), None).unwrap();
    }
    doc.rename_body(uid("F1.b0"), "Hemi_BOTTOM").unwrap();
    doc
}

fn uid(body: &str) -> BodyUid {
    body.parse().unwrap()
}

/// The text the geometry kernel's union fails with when it lost the
/// inputs `lost` (geometry/src/union_groups.cpp, lost_inputs_error).
fn lost_text(lost: &str) -> String {
    format!(
        "{LOST}\n[placed: {{\"message\":\"{LOST}\",\"detail\":\"{LOST}; {}{lost}\",\"places\":[{{\"kind\":\"point\",\"at\":[3,4,1]}}]}}]",
        KernelError::UNION_LOST_INPUTS
    )
}

fn join(doc: &mut Document<MockKernel>, tools: &[&str]) -> FeatureUid {
    let value = json!({"type": "combine", "target": "F1.b0", "tools": tools,
                       "operation": "join"});
    let reply: Value = serde_json::from_str(
        &doc.command(&json!({"cmd": "add_feature", "def": value}).to_string())
            .unwrap(),
    )
    .unwrap();
    reply["uid"].as_str().expect("uid").parse().unwrap()
}

fn history(doc: &Document<MockKernel>, body: &str) -> String {
    doc.body_shape(uid(body)).unwrap().history.clone()
}

/// The failure of the feature: its message, detail and places.
fn failure(doc: &Document<MockKernel>, feature: FeatureUid) -> mitcad_model::notice::FeatureError {
    match doc.status(feature).cloned().expect("recomputed") {
        FeatureStatus::Failed(error) => error,
        other => panic!("expected a failure, got {other:?}"),
    }
}

const SAID: &str = "the joined body would leave it out, as can happen where their faces touch or lie exactly on each other";

#[test]
fn the_lost_inputs_are_read_from_the_kernels_text() {
    assert_eq!(KernelError::union_lost_inputs(&lost_text("1")), [1]);
    assert_eq!(KernelError::union_lost_inputs(&lost_text("0, 2")), [0, 2]);
    assert_eq!(
        KernelError::union_lost_inputs("x; inputs it lost: 3, 12"),
        [3, 12]
    );
    assert!(KernelError::union_lost_inputs(LOST).is_empty());
}

#[test]
fn a_join_that_loses_its_one_tool_names_it_and_the_target() {
    let mut doc = bodies();
    let target = doc.body_name(uid("F1.b0"));
    let tool = doc.body_name(uid("F2.b0"));
    assert_eq!(target, "Hemi_BOTTOM");
    let before = (history(&doc, "F1.b0"), history(&doc, "F2.b0"));
    doc.kernel()
        .fail_text
        .borrow_mut()
        .insert("unite", lost_text("1"));
    let feature = join(&mut doc, &["F2.b0"]);
    let error = failure(&doc, feature);
    assert_eq!(
        error.message,
        format!("{tool} could not be joined to {target}: {SAID}; move it by a small amount")
    );
    // The kernel's point inside the lost body is painted; agents read the
    // bodies' ids and the kernel's own text.
    assert_eq!(
        error.places,
        [NoticePlace::Point {
            at: [3.0, 4.0, 1.0]
        }]
    );
    assert!(error.detail.contains("F2.b0"), "{}", error.detail);
    assert!(error.detail.contains("F1.b0"), "{}", error.detail);
    assert!(error.detail.contains(LOST), "{}", error.detail);
    // Nothing stored: the target as it was, the tool still there.
    assert_eq!((history(&doc, "F1.b0"), history(&doc, "F2.b0")), before);
}

#[test]
fn a_join_of_several_tools_names_each_lost_one_and_offers_a_combine_of_its_own() {
    let mut doc = bodies();
    let target = doc.body_name(uid("F1.b0"));
    let second = doc.body_name(uid("F2.b0"));
    let third = doc.body_name(uid("F3.b0"));
    doc.kernel()
        .fail_text
        .borrow_mut()
        .insert("unite", lost_text("2"));
    let feature = join(&mut doc, &["F2.b0", "F3.b0"]);
    assert_eq!(
        failure(&doc, feature).message,
        format!(
            "{third} could not be joined to {target}: {SAID}; move it by a small amount or join it in a separate Combine"
        )
    );

    // Both tools lost.
    doc.kernel()
        .fail_text
        .borrow_mut()
        .insert("unite", lost_text("1, 2"));
    let feature = join(&mut doc, &["F2.b0", "F3.b0"]);
    assert_eq!(
        failure(&doc, feature).message,
        format!(
            "{second} and {third} could not be joined to {target}: the joined body would leave them out, as can happen where their faces touch or lie exactly on each other; move them by a small amount or join them in a separate Combine"
        )
    );
}

#[test]
fn a_join_that_loses_its_target_names_the_target_and_the_tool() {
    let mut doc = bodies();
    let target = doc.body_name(uid("F1.b0"));
    let tool = doc.body_name(uid("F2.b0"));
    doc.kernel()
        .fail_text
        .borrow_mut()
        .insert("unite", lost_text("0"));
    let feature = join(&mut doc, &["F2.b0"]);
    assert_eq!(
        failure(&doc, feature).message,
        format!("{target} could not be joined to {tool}: {SAID}; move it by a small amount")
    );
}

#[test]
fn a_union_failure_that_names_no_body_keeps_the_kernels_message() {
    let mut doc = bodies();
    doc.kernel()
        .fail_text
        .borrow_mut()
        .insert("unite", LOST.to_owned());
    let feature = join(&mut doc, &["F2.b0"]);
    assert_eq!(failure(&doc, feature).message, LOST);
}
