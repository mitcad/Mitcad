// SPDX-License-Identifier: MIT
//! A sketch airfoil as a profile's section (mitcad#6184, Custom Sketch
//! Profile of mitcad#5762) with the mock kernel: a named thickness that
//! changes without an edit of the sketch gives the member the section as it
//! is drawn now, the same as one made with that thickness.

use serde_json::json;

use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::kernel::BoundingBox;
use mitcad_model::sketch::EntityKind;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::*;

/// A sketch (F1) with an airfoil of this named thickness, and a member
/// 1000 mm long with its region as the section.
fn member(thickness: f64) -> (Document<MockKernel>, ComponentUid) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"})).unwrap();
    command(
        &mut doc,
        json!({"cmd": "sketch.airfoil", "sketch": "F1", "designation": "2412",
               "profile": {"thickness_ratio": format!("Thickness = {thickness}")}}),
    )
    .unwrap();
    let region = doc.sketch_output(uid()).unwrap().regions[0].key.to_string();
    let answer = place(
        &mut doc,
        json!({"part": {"section": {"sketch": "F1", "region": region}},
               "at": {"point": [0, 0, 0]}, "length": 1000}),
    );
    let member = component(&answer);
    (doc, member)
}

fn uid() -> FeatureUid {
    "F1".parse().unwrap()
}

/// The member's body's box in its component's coordinates.
fn body_box(doc: &Document<MockKernel>, member: ComponentUid) -> BoundingBox {
    doc.body_shape(BodyUid::new(derived(doc, member), 0))
        .unwrap_or_else(|| panic!("{member} has no body"))
        .bounds
        .unwrap()
}

/// The number of control points of each spline the sketch stores.
fn stored_counts(doc: &Document<MockKernel>) -> Vec<usize> {
    let FeatureDef::Sketch(def) = &doc.feature(uid()).unwrap().def else {
        panic!("F1 is not a sketch");
    };
    def.entities
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Spline { control, .. } => Some(control.len()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_member_takes_the_airfoil_as_drawn_after_a_parameter_change() {
    let (mut doc, thin) = member(0.12);
    all_ok(&doc);
    let before = body_box(&doc, thin);
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Thickness", "value": 0.15}),
    )
    .unwrap();
    all_ok(&doc);
    // Made with that thickness: other numbers of control points than the
    // changed sketch still stores.
    let (made, thick) = member(0.15);
    assert_ne!(stored_counts(&made), stored_counts(&doc));
    let (after, wanted) = (body_box(&doc, thin), body_box(&made, thick));
    assert!(
        close(after.min, wanted.min) && close(after.max, wanted.max),
        "{after:?} instead of {wanted:?}"
    );
    assert!(
        after.max[1] > before.max[1] + 1.0,
        "{after:?} from {before:?}"
    );
}
