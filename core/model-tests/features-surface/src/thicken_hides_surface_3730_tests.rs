// SPDX-License-Identifier: MIT
//! Thicken hides the surface bodies it thickens (mitcad#3730, GitHub
//! mitcad/Mitcad#1299): a ruled surface thickened as a new body is hidden
//! in the Thicken's own undo step and the solid is shown; undo shows the
//! surface again; a surface shown again by its eye stays shown through an
//! edit that keeps the Thicken's surfaces, a recompute and a reopen, and is
//! hidden again by another Thicken of it. The bodies a Thicken joins to
//! stay as they are, and so does a body whose eye follows a condition.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{Block, block, def, top_edge};
use mitcad_model::testing::MockKernel;

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    let uid = doc.add_feature(&def(value.clone()), None).unwrap().uid;
    let status = doc.status(uid).cloned().expect("recomputed");
    assert!(status.is_ok(), "{value}: {status:?}");
    uid
}

fn body(text: &str) -> BodyUid {
    text.parse().unwrap()
}

/// The body's eye.
fn shown(doc: &Document<MockKernel>, uid: BodyUid) -> bool {
    doc.body_attributes(uid).visible
}

/// The bodies the view draws.
fn drawn(doc: &Document<MockKernel>) -> Vec<BodyUid> {
    let mut bodies: Vec<BodyUid> = doc
        .instances()
        .iter()
        .filter(|i| i.visible)
        .map(|i| i.body)
        .collect();
    bodies.sort();
    bodies.dedup();
    bodies
}

/// Saved and opened again.
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    opened
}

fn thicken(strip: BodyUid, thickness: f64) -> Value {
    json!({"type": "thicken", "bodies": [strip], "thickness": thickness,
           "operation": "new_body"})
}

/// Block (Body1, F2.b0) with a ruled surface (F3) 5 mm wide off its top
/// edges: the strip F3.b0, a surface body.
fn block_and_strip() -> (Document<MockKernel>, BodyUid, BodyUid) {
    let Block {
        mut doc,
        extrude,
        region,
        body: solid,
        ..
    } = block();
    let edges: Vec<String> = (0..4)
        .map(|i| top_edge(extrude, 1, &region, i).to_string())
        .collect();
    add(
        &mut doc,
        json!({"type": "ruled_surface", "body": solid, "edges": edges,
               "face": format!("F2:end({region})"), "distance": 5, "mode": "tangent"}),
    );
    let strip = body("F3.b0");
    assert!(shown(&doc, strip));
    assert_eq!(drawn(&doc), [solid, strip]);
    (doc, solid, strip)
}

#[test]
fn a_thickened_ruled_surface_hides_and_its_solid_shows() {
    let (mut doc, solid, strip) = block_and_strip();
    let thickened = add(&mut doc, thicken(strip, 2.0));
    let plate = BodyUid::new(thickened, 0);
    // The surface is hidden, the solid made of it shown; the surface is
    // still a body of the design.
    assert!(!shown(&doc, strip));
    assert!(shown(&doc, plate));
    assert!(doc.body_shape(strip).is_some());
    assert_eq!(drawn(&doc), [solid, plate]);
    // In the Thicken's own undo step: undo shows the surface again and
    // takes the solid away, redo hides it again.
    doc.undo().expect("the Thicken's undo step");
    assert!(doc.feature(thickened).is_none());
    assert!(shown(&doc, strip));
    assert_eq!(drawn(&doc), [solid, strip]);
    doc.redo().expect("the Thicken again");
    assert!(!shown(&doc, strip));
    assert_eq!(drawn(&doc), [solid, plate]);

    // Its eye shows it again; an edit that keeps the Thicken's surfaces
    // (another thickness), a recompute and a reopen leave it shown.
    doc.set_body_visible(strip, true).unwrap();
    assert_eq!(drawn(&doc), [solid, strip, plate]);
    doc.edit_feature(thickened, &def(thicken(strip, 3.0)))
        .unwrap();
    assert!(shown(&doc, strip));
    doc.recompute();
    assert!(shown(&doc, strip));
    let mut doc = reopened(&doc);
    assert!(shown(&doc, strip));
    assert_eq!(drawn(&doc), [solid, strip, plate]);

    // Another Thicken of it is a new use: the surface hides again.
    let again = add(&mut doc, thicken(strip, -2.0));
    assert!(!shown(&doc, strip));
    assert_eq!(drawn(&doc), [solid, plate, BodyUid::new(again, 0)]);
}

#[test]
fn a_thicken_joined_to_a_body_hides_only_its_surface() {
    let (mut doc, solid, strip) = block_and_strip();
    add(
        &mut doc,
        json!({"type": "thicken", "bodies": [strip], "thickness": 2,
               "operation": "join", "participants": [solid]}),
    );
    // The body joined to stays shown; the surface hides.
    assert!(shown(&doc, solid));
    assert!(!shown(&doc, strip));
    assert_eq!(drawn(&doc), [solid]);
}

#[test]
fn a_surface_hidden_or_shown_by_a_condition_keeps_it() {
    let (mut doc, solid, strip) = block_and_strip();
    // A surface already hidden stays hidden through the undo of the
    // Thicken: hiding by hand was its own step.
    doc.set_body_visible(strip, false).unwrap();
    add(&mut doc, thicken(strip, 2.0));
    assert!(!shown(&doc, strip));
    doc.undo().expect("the Thicken's undo step");
    assert!(!shown(&doc, strip));
    doc.undo().expect("the hiding's undo step");
    assert!(shown(&doc, strip));
    // A surface whose eye follows a condition (mitcad#800) keeps it.
    doc.add_parameter_expression("Variant", "'Full'", None, "")
        .unwrap();
    doc.bind_body_visible(strip, "Variant == 'Full'").unwrap();
    let condition = doc.body_attributes(strip).visible_when.clone();
    assert!(condition.is_some());
    let thickened = add(&mut doc, thicken(strip, 2.0));
    assert_eq!(doc.body_attributes(strip).visible_when, condition);
    assert!(shown(&doc, strip));
    assert_eq!(drawn(&doc), [solid, strip, BodyUid::new(thickened, 0)]);
}
