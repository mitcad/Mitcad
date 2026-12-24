// SPDX-License-Identifier: MIT
//! Horizontal and vertical distances with the file's sign (mitcad#3767).
//!
//! A reported storage bin's inner rectangle is placed by a horizontal and
//! a vertical distance from the sketch's origin whose parameters are
//! negative (`Overhang - WallThk - 0.25 mm`, -3.25 mm). The model's plain
//! form refused them ("must not be negative"), the sketch came in partial
//! with both inactive, and a size change then moved the rectangle freely:
//! its region split and the rounding after the cut lost its edges.

use super::*;
use mitcad_model::EntityUid;
use mitcad_model::sketch::{DimensionKind, ValueRange};

/// The origin at (0, 0) and a corner at (-3.25, -3.25) mm, with a
/// horizontal and a vertical dimension from the corner to the origin whose
/// parameters hold `value` (cm, as the file stores it).
fn detail(value: f64) -> SketchDetail {
    let dimension = |id: &str, orientation: &str, name: &str| {
        json!({"id": id, "type": "SketchLinearDimension",
               "parameter": {"kind": "parameter", "name": name,
                             "expression": format!("{} mm", value * 10.0),
                             "value": value, "unit": "mm"},
               "isDriving": true, "textPosition": [-0.1, -0.1, 0.0],
               "refs": {"entityOne": "p1", "entityTwo": "p0"},
               "props": {"orientation": orientation}})
    };
    let map = json!({
        "points": [{"id": "p0", "xyz": [0.0, 0.0, 0.0]},
                   {"id": "p1", "xyz": [-0.325, -0.325, 0.0]}],
        "curves": [],
        "dimensions": [dimension("d0", "HorizontalDimensionOrientation", "d77"),
                       dimension("d1", "VerticalDimensionOrientation", "d78")],
    });
    SketchDetail::from_map(map.as_object().unwrap().clone())
}

/// The dimensions as the model reads them.
fn kinds(parts: &SketchParts) -> Vec<DimensionKind> {
    parts
        .dimensions
        .iter()
        .map(|d| {
            let mut d = d.clone();
            let map = d.as_object_mut().unwrap();
            for key in ["value", "text", "id", "driven", "reference"] {
                map.remove(key);
            }
            serde_json::from_value(d).unwrap()
        })
        .collect()
}

/// A negative value comes in signed, the points ordered so that the
/// file's corner meets it (`b - a` is -3.25 mm: the corner is `b`), and
/// the model accepts the value.
#[test]
fn a_negative_axis_distance_comes_in_signed_with_the_file_s_side() {
    let parts = translate(&detail(-0.325), &ParamMap::default());
    assert!(parts.dropped.is_empty(), "{:?}", parts.dropped);
    assert_eq!(parts.dimensions.len(), 2);
    let (origin, corner) = (EntityUid(1), EntityUid(2));
    assert_eq!(
        kinds(&parts),
        vec![
            DimensionKind::HorizontalDistance {
                a: mitcad_model::sketch::Ref::Point(origin),
                b: mitcad_model::sketch::Ref::Point(corner),
                signed: true,
                reversed: false,
            },
            DimensionKind::VerticalDistance {
                a: mitcad_model::sketch::Ref::Point(origin),
                b: mitcad_model::sketch::Ref::Point(corner),
                signed: true,
                reversed: false,
            },
        ]
    );
    for (d, kind) in parts.dimensions.iter().zip(kinds(&parts)) {
        let value = d["value"].as_f64().unwrap();
        assert!((value + 3.25).abs() < 1e-9, "{d}");
        assert_eq!(kind.range(), ValueRange::Signed, "{d}");
    }
    // The file's points meet the signed dimension as it came in.
    let at = |p: EntityUid| parts.positions.iter().find(|(n, _)| *n == p.0).unwrap().1;
    assert!((at(corner)[0] - at(origin)[0] + 3.25).abs() < 1e-9);
    assert!((at(corner)[1] - at(origin)[1] + 3.25).abs() < 1e-9);
}

/// A value that is not negative keeps the plain form and the file's order.
#[test]
fn a_positive_axis_distance_keeps_the_plain_form() {
    let parts = translate(&detail(0.325), &ParamMap::default());
    assert!(parts.dropped.is_empty(), "{:?}", parts.dropped);
    let (origin, corner) = (EntityUid(1), EntityUid(2));
    assert_eq!(
        kinds(&parts),
        vec![
            DimensionKind::HorizontalDistance {
                a: mitcad_model::sketch::Ref::Point(corner),
                b: mitcad_model::sketch::Ref::Point(origin),
                signed: false,
                reversed: false,
            },
            DimensionKind::VerticalDistance {
                a: mitcad_model::sketch::Ref::Point(corner),
                b: mitcad_model::sketch::Ref::Point(origin),
                signed: false,
                reversed: false,
            },
        ]
    );
}
