// SPDX-License-Identifier: MIT
//! A region under an Equation Curve as a profile's section (mitcad#6210,
//! Custom Sketch Profile of mitcad#5762) with the mock kernel: a parameter
//! of the curve that changes without an edit of the sketch gives the member
//! the section as it is drawn now, the same as one made with that value.

use serde_json::json;

use mitcad_model::Document;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::kernel::BoundingBox;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::*;

/// A sketch (F1) of an arch `height` mm high over a line 20 mm long, and a
/// member 1000 mm long with its region as the section; the number of the
/// arch's points too. A changed parameter keeps that number and a new curve
/// takes as many as its tolerance needs, so the tolerance here is one that
/// the fewest points meet at every height: the same height is then the same
/// spline, made or changed.
fn member(height: f64) -> (Document<MockKernel>, ComponentUid, usize) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"})).unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "h", "expression": format!("{height} mm")}),
    )
    .unwrap();
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.equation_curve", "sketch": "F1", "y": "h * (1 - x^2 / 100)",
               "start": -10, "end": 10, "tolerance": 1}),
    )
    .unwrap();
    let points = made["points"].as_array().unwrap();
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": points[points.len() - 1],
               "end": points[0]}),
    )
    .unwrap();
    let uid: FeatureUid = "F1".parse().unwrap();
    let region = doc.sketch_output(uid).unwrap().regions[0].key.to_string();
    let answer = place(
        &mut doc,
        json!({"part": {"section": {"sketch": "F1", "region": region}},
               "at": {"point": [0, 0, 0]}, "length": 1000}),
    );
    let member = component(&answer);
    (doc, member, points.len())
}

/// The member's body's box in its component's coordinates.
fn body_box(doc: &Document<MockKernel>, member: ComponentUid) -> BoundingBox {
    doc.body_shape(BodyUid::new(derived(doc, member), 0))
        .unwrap_or_else(|| panic!("{member} has no body"))
        .bounds
        .unwrap()
}

#[test]
fn a_member_takes_the_curve_as_drawn_after_a_parameter_change() {
    let (mut doc, low, count) = member(5.0);
    all_ok(&doc);
    let before = body_box(&doc, low);
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "h", "expression": "8 mm"}),
    )
    .unwrap();
    all_ok(&doc);
    let (made, high, same) = member(8.0);
    assert_eq!(count, same, "the curves have different numbers of points");
    let (after, wanted) = (body_box(&doc, low), body_box(&made, high));
    assert!(
        close(after.min, wanted.min) && close(after.max, wanted.max),
        "{after:?} instead of {wanted:?}"
    );
    assert!(
        after.max[1] > before.max[1] + 1.0,
        "{after:?} from {before:?}"
    );
}
