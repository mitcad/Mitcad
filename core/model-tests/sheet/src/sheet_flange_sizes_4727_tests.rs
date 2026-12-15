// SPDX-License-Identifier: MIT
//! A flange on several edges draws its Angle and Length in the view while
//! its panel is open (mitcad#4727, after mitcad#3717; MitCad Cloud report
//! #1877) on the mock kernel: the preview of its edit lists `angle` and
//! `length` in `flange_sizes`, on the first edge of its Edge list, and no
//! offsets or relief (their fields are hidden for several edges). They
//! follow the panel's changed Length and Angle.
//!
//! The sheet: a 40 x 20 face (thickness 1, bend radius 1). The flange as
//! the reported one: Inside, -90 degrees, Inner Length 22, on the edges
//! y = 0 (first) and x = 40, which meet at a corner. Its bend starts
//! (R + T) tan 45 = 2 mm in from each edge, the wall's inner surface 1 mm
//! in from it.

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::features::sheet_folded::FlangeSizes;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use serde_json::{Value, json};
use std::f64::consts::FRAC_PI_2;

const AT: f64 = 1e-6;

/// A 40 x 20 sheet face and its sketch.
fn sheet() -> (Document<MockKernel>, BodyUid, FeatureUid) {
    let mut doc = Document::new(MockKernel::default());
    let rules = doc
        .add_feature(
            &def(json!({"type":"sheet_rules","thickness":1,"bend_radius":1,
                "allowance":{"type":"k_factor","k":0.44},"reference_side":"front",
                "bend_relief":{"type":"round","width":1,"depth":2},
                "corner_relief":{"type":"round","width":1,"depth":2}})),
            None,
        )
        .unwrap()
        .uid;
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(40.0), &num(20.0))
        .unwrap()
        .region;
    let face = doc
        .add_feature(
            &def(json!({"type":"sheet_face","rules":rules,
                "profiles":[{"sketch":sketch,"region":region}]})),
            None,
        )
        .unwrap()
        .uid;
    (doc, BodyUid::new(face, 0), sketch)
}

fn edge(body: BodyUid, sketch: FeatureUid, segment: &str) -> Value {
    json!({"panel":{"feature":body.feature,"slot":0},
        "curve":{"type":"sketch","sketch":sketch,"segment":segment}})
}

/// The flange on the edges y = 0 and x = 40 with `angle` and Inner Length
/// `length`.
fn flange(body: BodyUid, sketch: FeatureUid, angle: f64, length: f64) -> Value {
    json!({"type":"sheet_flange","body":body,
        "boundary":edge(body, sketch, "c1[c4,c2]"),
        "boundaries":[edge(body, sketch, "c2[c1,c3]")],
        "angle":angle,"length":{"mode":"inner","value":length},"position":"inside"})
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// `v` turned by `angle` about the unit `axis` it is at right angles to.
fn turned(v: [f64; 3], axis: [f64; 3], angle: f64) -> [f64; 3] {
    let c = [
        axis[1] * v[2] - axis[2] * v[1],
        axis[2] * v[0] - axis[0] * v[2],
        axis[0] * v[1] - axis[1] * v[0],
    ];
    std::array::from_fn(|i| v[i] * angle.cos() + c[i] * angle.sin())
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < AT)
}

/// The sizes the preview of the flange's edit with `definition` lists.
fn sizes(doc: &mut Document<MockKernel>, uid: FeatureUid, definition: Value) -> FlangeSizes {
    let report = doc.preview_edit(uid, &def(definition)).unwrap();
    let Some(sizes) = report.flange_sizes else {
        panic!(
            "the preview lists no flange sizes; the flange is {:?}",
            report.status
        );
    };
    sizes
}

#[test]
fn a_flange_on_two_edges_lists_its_angle_and_length_on_the_first() {
    let (mut doc, body, sketch) = sheet();
    let uid = doc
        .add_feature(&def(flange(body, sketch, -FRAC_PI_2, 22.0)), None)
        .unwrap()
        .uid;
    let found = sizes(&mut doc, uid, flange(body, sketch, -FRAC_PI_2, 22.0));
    // Angle and Length only: no offsets or relief on several edges.
    assert!(found.start.is_none(), "{found:?}");
    assert!(found.end.is_none(), "{found:?}");
    assert!(found.relief_width.is_none(), "{found:?}");
    assert!(found.relief_depth.is_none(), "{found:?}");
    let ring = found.angle.clone().expect("the Angle's ring");
    let length = found.length.clone().expect("the Length's dimension");
    // On the first edge (y = 0, along x): the ring's axis along it, on the
    // bend's start line 2 mm in from it, within the edge (the second
    // edge's would be at x = 38, its axis along y).
    assert!(
        (dot(ring.axis, [1.0, 0.0, 0.0]).abs() - 1.0).abs() < AT,
        "{ring:?}"
    );
    assert!((ring.origin[1] - 2.0).abs() < AT, "{ring:?}");
    assert!(
        ring.origin[0] > 0.0 && ring.origin[0] < 38.0 - AT,
        "{ring:?}"
    );
    // The Length along the wall's inner surface, 1 mm in from the edge,
    // square to it; the Angle turns the panel's flat continuation onto the
    // wall's direction.
    assert!((length.origin[1] - 1.0).abs() < AT, "{length:?}");
    assert!(
        dot(length.direction, [1.0, 0.0, 0.0]).abs() < AT,
        "{length:?}"
    );
    assert!(
        dot(length.direction, [0.0, 1.0, 0.0]).abs() < AT,
        "{length:?}"
    );
    let wall = turned(ring.reference, ring.axis, -FRAC_PI_2);
    assert!(close(wall, length.direction), "{wall:?} {length:?}");

    // The panel's Length 30: measured from the same line, the same way
    // (along the edge the corner may place the bend's end anew).
    let longer = sizes(&mut doc, uid, flange(body, sketch, -FRAC_PI_2, 30.0));
    let again = longer.length.expect("the Length's dimension");
    assert!(
        (again.origin[1] - length.origin[1]).abs() < AT
            && (again.origin[2] - length.origin[2]).abs() < AT,
        "{again:?} {length:?}"
    );
    assert!(close(again.direction, length.direction), "{again:?}");
    let same = longer.angle.expect("the Angle's ring");
    assert!(close(same.axis, ring.axis) && close(same.reference, ring.reference));
    assert!((same.origin[1] - ring.origin[1]).abs() < AT, "{same:?}");

    // The panel's Angle -60: the ring turns its reference onto the wall's
    // new direction.
    let angle = -FRAC_PI_2 * 2.0 / 3.0;
    let turned_by = sizes(&mut doc, uid, flange(body, sketch, angle, 22.0));
    let ring = turned_by.angle.expect("the Angle's ring");
    let length = turned_by.length.expect("the Length's dimension");
    let wall = turned(ring.reference, ring.axis, angle);
    assert!(close(wall, length.direction), "{wall:?} {length:?}");
}
