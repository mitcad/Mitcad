// SPDX-License-Identifier: MIT
//! A crash inside the kernel's profile offset (mitcad#4364, GitHub
//! mitcad/Mitcad#1510) with the mock kernel: the geometry runs the offset
//! as an operation of its own, so a crash inside OCCT comes back as the
//! error "profile offset: <what OCCT said>" (geometry.profile_offset_crash
//! shows that on OCCT). Here the kernel answers so: the Extrude with a
//! Profile Offset of the reporter's sketch (one circle of diameter 1) shows
//! that error in its preview and when added, the design goes on, and the
//! feature builds once the kernel offsets again; a design saved with such a
//! feature opens and recomputes with the feature in error.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::RegionKey;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

/// What the geometry's guard makes of a segmentation fault inside OCCT's
/// offset (`detail::run("profile offset", …)`, guard.cpp's signal text).
const CRASHED: &str = "profile offset: SIGSEGV 'segmentation violation' detected.";

/// Sketch1 (F1) on XY with one circle of diameter 1 at the origin, and its
/// region.
fn small_circle() -> (Document<MockKernel>, RegionKey) {
    let mut doc = Document::new(MockKernel::default());
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    assert_eq!(sketch, FeatureUid(1));
    let disc = doc
        .add_circle(sketch, [0.0, 0.0], &num(1.0))
        .unwrap()
        .region;
    (doc, disc)
}

fn extrusion(region: &RegionKey, distance: f64) -> Value {
    json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": region}],
           "extent": {"type": "distance", "distance": 10}, "operation": "new_body",
           "profile_offset": {"distance": distance, "inward": true}})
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

fn crashes(doc: &Document<MockKernel>) {
    doc.kernel()
        .fail_text
        .borrow_mut()
        .insert("offset_regions", CRASHED.to_owned());
}

fn offsets_again(doc: &Document<MockKernel>) {
    doc.kernel().fail_text.borrow_mut().remove("offset_regions");
}

fn body(uid: FeatureUid) -> BodyUid {
    format!("{uid}.b0").parse().unwrap()
}

#[test]
fn a_crash_in_the_profile_offset_is_the_extrusions_error() {
    let (mut doc, disc) = small_circle();
    crashes(&doc);
    // The preview shows the offset's error and builds nothing.
    let command = json!({"cmd": "add_feature", "def": extrusion(&disc, 0.1)});
    let answer: Value = serde_json::from_str(&doc.preview(&command.to_string()).unwrap()).unwrap();
    assert_ne!(answer["status"], json!("ok"), "{answer}");
    assert!(answer.to_string().contains("profile offset"), "{answer}");
    assert!(doc.preview_body(body(FeatureUid(2))).is_none());
    // Added, the feature is in error with the same words, and the design
    // goes on.
    let uid = doc
        .add_feature(&def(extrusion(&disc, 0.1)), None)
        .unwrap()
        .uid;
    assert_eq!(uid, FeatureUid(2));
    let message = error(&doc, uid);
    assert!(message.contains("profile offset"), "{message}");
    assert!(doc.body_shape(body(uid)).is_none());
    // The kernel was asked (the commit may reuse the preview's result).
    assert!(doc.kernel().count("offset_regions") >= 1);

    // Once the kernel offsets again, an edit builds the feature.
    offsets_again(&doc);
    let edit = json!({"cmd": "edit_feature", "uid": "F2", "def": extrusion(&disc, 0.2)});
    doc.command(&edit.to_string()).unwrap();
    assert_eq!(
        status(&doc, uid),
        FeatureStatus::Ok,
        "{:?}",
        status(&doc, uid)
    );
    assert!(doc.body_shape(body(uid)).is_some());
    // A circle of radius 0.5 less 0.2.
    let last = doc
        .kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|spec| spec.starts_with("offset_regions "))
        .cloned()
        .unwrap_or_default();
    assert_eq!(last, "offset_regions -0.2: C0.3");
}

#[test]
fn a_design_saved_with_the_offset_recomputes_with_the_crash_as_its_error() {
    let (mut doc, disc) = small_circle();
    let uid = doc
        .add_feature(&def(extrusion(&disc, 0.1)), None)
        .unwrap()
        .uid;
    assert_eq!(
        status(&doc, uid),
        FeatureStatus::Ok,
        "{:?}",
        status(&doc, uid)
    );
    let saved = doc.to_json();

    // Opened where the kernel's offset crashes: the feature is in error,
    // the sketch still fine.
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    crashes(&opened);
    opened.recompute();
    assert_eq!(status(&opened, FeatureUid(1)), FeatureStatus::Ok);
    let message = error(&opened, uid);
    assert!(message.contains("profile offset"), "{message}");

    // Opened where it does not: built as saved.
    let mut again = Document::from_json(&saved, MockKernel::default()).unwrap();
    again.recompute();
    assert_eq!(
        status(&again, uid),
        FeatureStatus::Ok,
        "{:?}",
        status(&again, uid)
    );
}
