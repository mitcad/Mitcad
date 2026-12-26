// SPDX-License-Identifier: MIT
//! The file form of a developed face plane (mitcad#1768).

use serde_json::json;

use crate::def::SketchPlane;

#[test]
fn the_developed_plane_reads_back_and_rejects_a_bad_angle() {
    let plane: SketchPlane = serde_json::from_value(
        json!({"face": "F2:side(c1)", "body": "F2.b0", "developed": {"angle": 0.25}}),
    )
    .unwrap();
    assert!(plane.is_developed());
    assert_eq!(
        serde_json::to_value(&plane).unwrap(),
        json!({"face": "F2:side(c1)", "body": "F2.b0", "developed": {"angle": 0.25}})
    );
    let flat: SketchPlane = serde_json::from_value(json!({"face": "F2:end(r{c1})"})).unwrap();
    assert!(!flat.is_developed());
    assert!(
        serde_json::from_value::<SketchPlane>(
            json!({"face": "F2:side(c1)", "developed": {"angle": "x"}})
        )
        .is_err()
    );
}
