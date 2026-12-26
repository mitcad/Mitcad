// SPDX-License-Identifier: MIT
//! Hole callouts on shaft grooves (mitcad#6397) on the mock kernel: the
//! lines of a retaining ring's groove (its designation, then its width and
//! bottom diameter with their tolerance classes) and of a keyway (the key,
//! then its width with the Fit's class and its depth with its limits), on
//! any of the groove's faces, following the shaft to another size; a hub's
//! keyway, a typed value, which has no tolerance of the table's, and a
//! custom groove. The model's callouts and the drawings' own write the same
//! lines (`hole_callouts.rs`).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::features::{SketchPlane, ValueInput};
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{FaceName, SegmentKey};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// A document with a shaft of the diameter `shaft_d` (25 mm), 60 long up z:
/// its body and its side.
fn shaft() -> (Document<MockKernel>, String, String) {
    let mut doc = Document::new(MockKernel::default());
    // The callouts measure their picks, and the mock's round faces are as
    // wide as the bounds, which a cut leaves as they are.
    doc.kernel().measures_selections.set(true);
    doc.kernel().cuts_keep_bounds.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "shaft_d", "expression": "25 mm"}),
    );
    let (body, side) = bar(&mut doc, &ValueInput::Name("shaft_d".into()), 60.0);
    (doc, body, side)
}

fn bar(doc: &mut Document<MockKernel>, diameter: &ValueInput, length: f64) -> (String, String) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let added = doc.add_circle(sketch, [0.0, 0.0], diameter).unwrap();
    let uid = doc
        .add_feature(
            &extrude(sketch, &[&added.region], length, "new_body", &[]),
            None,
        )
        .unwrap()
        .uid;
    let side = FaceName::side(uid, SegmentKey::closed(added.curves[0]));
    (format!("{uid}.b0"), side.to_string())
}

/// The kernel's answer for a round face: a groove's bottom, a bore's wall.
fn round(doc: &Document<MockKernel>, face: &str, diameter: f64, length: f64, internal: bool) {
    doc.kernel().face_cylinders.borrow_mut().insert(
        face.to_owned(),
        Cylinder {
            axis: Axis {
                origin: [0.0; 3],
                direction: [0.0, 0.0, 1.0],
            },
            radius: diameter / 2.0,
            length,
            internal,
        },
    );
}

fn groove(doc: &mut Document<MockKernel>, body: &str, face: &str, extra: Value) -> FeatureUid {
    let mut value = json!({"type": "shaft_groove", "body": body, "face": face});
    for (k, v) in extra.as_object().unwrap() {
        value[k] = v.clone();
    }
    let added = command(doc, json!({"cmd": "add_feature", "def": value}));
    let uid = added["uid"].as_str().unwrap().parse().unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    uid
}

/// A hole callout added on a face; its name.
fn callout(doc: &mut Document<MockKernel>, body: &str, face: &str) -> String {
    let added = command(
        doc,
        json!({"cmd": "add_annotation", "kind": "hole_callout",
               "a": {"body": body, "face": face}, "at": [12.0, 0.0, 3.0]}),
    );
    added["name"].as_str().unwrap().to_owned()
}

/// The lines it writes now.
fn lines(doc: &Document<MockKernel>, name: &str) -> Value {
    let answer = doc
        .query(&json!({"query": "annotations"}).to_string())
        .unwrap();
    let annotations: Value = serde_json::from_str(&answer).unwrap();
    annotations
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == name)
        .map(|a| a["label"]["lines"].clone())
        .unwrap_or_else(|| panic!("no {name} in {annotations}"))
}

fn set_shaft(doc: &mut Document<MockKernel>, diameter: &str) {
    command(
        doc,
        json!({"cmd": "set_parameter", "name": "shaft_d", "expression": diameter}),
    );
}

#[test]
fn a_ring_groove_writes_its_ring_and_follows_the_shaft() {
    let (mut doc, body, side) = shaft();
    let uid = groove(
        &mut doc,
        &body,
        &side,
        json!({"kind": "retaining_ring", "standard": "din_471"}),
    );
    round(&doc, &format!("{uid}:bottom"), 23.9, 1.3, false);
    let bottom = callout(&mut doc, &body, &format!("{uid}:bottom"));
    // Its flat wall is the groove's too.
    let wall = callout(&mut doc, &body, &format!("{uid}:wall_b"));
    let expected = json!(["DIN 471 - 25", "1.3 H13 × Ø23.9 h12"]);
    assert_eq!(lines(&doc, &bottom), expected);
    assert_eq!(lines(&doc, &wall), expected);

    set_shaft(&mut doc, "30 mm");
    assert_eq!(
        lines(&doc, &bottom),
        json!(["DIN 471 - 30", "1.6 H13 × Ø28.6 h12"])
    );

    // A typed width has no tolerance of the table's.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": uid,
               "def": {"type": "shaft_groove", "body": body, "face": side,
                       "kind": "retaining_ring", "standard": "din_471", "width": 2}}),
    );
    assert_eq!(
        lines(&doc, &bottom),
        json!(["DIN 471 - 30", "2 × Ø28.6 h12"])
    );
}

#[test]
fn a_keyway_writes_its_key_and_follows_the_shaft() {
    let (mut doc, body, side) = shaft();
    let uid = groove(
        &mut doc,
        &body,
        &side,
        json!({"kind": "keyway", "offset": 5, "length": 32}),
    );
    let bottom = callout(&mut doc, &body, &format!("{uid}:bottom"));
    assert_eq!(
        lines(&doc, &bottom),
        json!(["DIN 6885-1 - 8 × 7 × 32", "8 N9 ↧ 4 +0.2/0"])
    );
    // A hub's, by the shaft's: the key without its length, the hub's class
    // and depth.
    let (hub, wall) = bar(&mut doc, &num(60.0), 20.0);
    round(&doc, &wall, 25.0, 20.0, true);
    let inside = groove(
        &mut doc,
        &hub,
        &wall,
        json!({"kind": "keyway", "mate": uid, "fit": "tight"}),
    );
    let mated = callout(&mut doc, &hub, &format!("{inside}:side_a"));
    assert_eq!(
        lines(&doc, &mated),
        json!(["DIN 6885-1 - 8 × 7", "8 P9 ↧ 3.3 +0.2/0"])
    );

    set_shaft(&mut doc, "35 mm");
    assert_eq!(
        lines(&doc, &bottom),
        json!(["DIN 6885-1 - 10 × 8 × 32", "10 N9 ↧ 5 +0.2/0"])
    );
    assert_eq!(
        lines(&doc, &mated),
        json!(["DIN 6885-1 - 10 × 8", "10 P9 ↧ 3.3 +0.2/0"])
    );
}

#[test]
fn a_custom_groove_writes_its_sizes() {
    let (mut doc, body, side) = shaft();
    let uid = groove(
        &mut doc,
        &body,
        &side,
        json!({"kind": "custom", "width": 3, "diameter": 20, "offset": 10}),
    );
    round(&doc, &format!("{uid}:bottom"), 20.0, 3.0, false);
    let bottom = callout(&mut doc, &body, &format!("{uid}:bottom"));
    assert_eq!(lines(&doc, &bottom), json!(["3 × Ø20"]));
}
