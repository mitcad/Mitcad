// SPDX-License-Identifier: MIT
//! A pattern or mirror of features makes the copies in timeline order,
//! whatever the order of its `features` (mitcad#4910): a mirror of a cut
//! and the boss it cuts into, picked cut first, cuts the boss's image, as
//! the two features did, instead of cutting before the image is there and
//! leaving it whole. With the mock kernel the bodies' histories show the
//! order of the Booleans: the image of the boss is joined inside the cut of
//! the image of the hole.

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{block, def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use serde_json::{Value, json};

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

/// A circle of `diameter` at (10, 10) on the XY plane extruded 30 mm with
/// `operation` on the block's body.
fn cylinder(doc: &mut Document<MockKernel>, diameter: f64, operation: &str) -> FeatureUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_circle(sketch, [10.0, 10.0], &num(diameter))
        .unwrap()
        .region;
    add(
        doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
               "extent": {"type": "distance", "distance": 30},
               "operation": operation, "participants": ["F2.b0"]}),
    )
}

/// The block (60 x 40 x 20, `F2.b0`) with a boss of diameter 10 joined to
/// it and a hole of diameter 4 cut into the boss after it, both mirrored
/// across the plane x = 30 with the features in the order `boss_first`
/// says: the boss's uid, the hole's and the history of the block's body.
fn mirrored(boss_first: bool) -> (FeatureUid, FeatureUid, String) {
    let mut b = block();
    let boss = cylinder(&mut b.doc, 10.0, "join");
    let hole = cylinder(&mut b.doc, 4.0, "cut");
    let features = if boss_first {
        [boss, hole]
    } else {
        [hole, boss]
    };
    let mirror = add(
        &mut b.doc,
        json!({"type": "mirror",
               "objects": {"type": "features", "features": features},
               "plane": {"type": "fixed", "origin": [30, 0, 0], "normal": [1, 0, 0]},
               "compute": "adjust", "original_bodies": true}),
    );
    assert_eq!(b.doc.status(mirror), Some(&FeatureStatus::Ok));
    let history = b.history(b.body);
    (boss, hole, history)
}

#[test]
fn a_mirror_of_a_hole_picked_before_its_boss_cuts_the_boss_image() {
    let (boss, hole, history) = mirrored(false);
    let image = |feature: FeatureUid| {
        history
            .find(&format!("moved(prism({feature}:"))
            .unwrap_or_else(|| panic!("the image of {feature} in {history}"))
    };
    // cut(join(…, image of the boss), image of the hole): the boss's image
    // is there before the hole's image cuts.
    assert!(image(boss) < image(hole), "{history}");
    assert!(history.starts_with("cut("), "{history}");
    // The same body as with the features picked in timeline order.
    assert_eq!(history, mirrored(true).2);
}
