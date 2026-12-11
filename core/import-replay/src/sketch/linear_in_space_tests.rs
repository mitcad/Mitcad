// SPDX-License-Identifier: MIT
//! Aligned distances and lengths between points off the sketch's plane
//! (mitcad#4176).
//!
//! A backup corpus design's sketch on a slanted construction plane has a
//! line of its own from a point 20.78 mm below the plane to one 9.96 mm
//! below it, its ends 40 mm apart as the file's driving distance between
//! them measures (38.51 mm apart in the plane). The import keeps a point's
//! x and y and held the 40 mm in the plane: the solve moved a point
//! 1.49 mm, the dimension came in inactive and the sketch partial.

use super::*;

/// The file's ends of the line in the plane, mm.
const A_Y: f64 = 62.823_212_630_955_93;
const B_Y: f64 = 101.331_683_384_217_8;

/// The file's own numbers (in cm, as it stores them): the line's ends at
/// `low` and `high` mm below the plane; a 40 mm aligned distance between
/// the ends (`orientation`), or the line's length when `length`.
fn detail(low: f64, high: f64, orientation: &str, length: bool) -> SketchDetail {
    let a = [0.0, A_Y / 10.0, low / 10.0];
    let b = [0.0, B_Y / 10.0, high / 10.0];
    let refs = if length {
        json!({"entityOne": "c0"})
    } else {
        json!({"entityOne": "p0", "entityTwo": "p1"})
    };
    let map = json!({
        "points": [{"id": "p0", "xyz": a}, {"id": "p1", "xyz": b}],
        "curves": [{"id": "c0", "type": "SketchLine",
                    "startSketchPoint": "p0", "endSketchPoint": "p1",
                    "geometry": {"type": "Line3D", "startPoint": a, "endPoint": b}}],
        "dimensions": [{"id": "d0", "type": "SketchLinearDimension",
                        "parameter": {"kind": "parameter", "name": "d40",
                                      "expression": "40 mm", "value": 4.0, "unit": "mm"},
                        "isDriving": true, "value": 4.0,
                        "textPosition": [0.0, 8.4, 0.0],
                        "refs": refs,
                        "props": {"orientation": orientation}}],
    });
    SketchDetail::from_map(map.as_object().unwrap().clone())
}

/// The file's heights of the line's ends, mm.
const LOW: f64 = -20.779_985_716_393_12;
const HIGH: f64 = -9.958_817_561_097_863;

/// The distance in the plane between the file's two points, mm.
fn in_plane() -> f64 {
    B_Y - A_Y
}

#[test]
fn a_distance_between_points_off_the_plane_holds_the_file_s_distance_in_space() {
    for length in [false, true] {
        let parts = translate(
            &detail(LOW, HIGH, "AlignedDimensionOrientation", length),
            &ParamMap::default(),
        );
        assert!(parts.dropped.is_empty(), "{:?}", parts.dropped);
        assert_eq!(parts.linear_in_space, 1, "length {length}");
        assert_eq!(parts.in_space, 0);
        let [d] = &parts.dimensions[..] else {
            panic!("{:?}", parts.dimensions);
        };
        assert_eq!(d["type"], if length { "length" } else { "distance" });
        let value = d["value"].as_f64().unwrap();
        // The file's points lie that far apart in the plane (within 1 nm).
        assert!(
            (value - in_plane()).abs() < 1e-6,
            "{value} against {}",
            in_plane()
        );
        // And 40 mm apart in space.
        let h = HIGH - LOW;
        assert!(((value * value + h * h).sqrt() - 40.0).abs() < 1e-6);
    }
}

#[test]
fn a_distance_between_points_at_one_height_stays_as_it_is() {
    // Both in the plane, and both at one height below it.
    for (low, high) in [(0.0, 0.0), (HIGH, HIGH)] {
        let parts = translate(
            &detail(low, high, "AlignedDimensionOrientation", false),
            &ParamMap::default(),
        );
        assert_eq!(parts.linear_in_space, 0);
        let [d] = &parts.dimensions[..] else {
            panic!("{:?}", parts.dimensions);
        };
        assert!((d["value"].as_f64().unwrap() - 40.0).abs() < 1e-12, "{d}");
    }
}

/// A vertical distance measures along the sketch's y axis, which the
/// height does not change.
#[test]
fn a_vertical_distance_between_points_off_the_plane_stays_as_it_is() {
    let parts = translate(
        &detail(LOW, HIGH, "VerticalDimensionOrientation", false),
        &ParamMap::default(),
    );
    assert!(parts.dropped.is_empty(), "{:?}", parts.dropped);
    assert_eq!(parts.linear_in_space, 0);
    let [d] = &parts.dimensions[..] else {
        panic!("{:?}", parts.dimensions);
    };
    assert_eq!(d["type"], "vertical_distance");
    assert!(
        (d["value"].as_f64().unwrap().abs() - 40.0).abs() < 1e-12,
        "{d}"
    );
}

/// A parameter's value becomes the expression of the parameter whose
/// value in the plane gives it in space; a driven distance and one shorter
/// than the height stay as they are.
#[test]
fn a_parameter_value_becomes_its_distance_in_the_plane() {
    let heights: HashMap<String, f64> = [("p1".to_owned(), 0.0), ("p2".to_owned(), 3.0)]
        .into_iter()
        .collect();
    let line = json!({"id": "c3", "type": "line", "start": "p1", "end": "p2"});
    let entities: HashMap<String, &Value> = [("c3".to_owned(), &line)].into_iter().collect();
    let mut value = json!({"type": "distance", "a": "p1", "b": "p2", "value": "5 mm"});
    assert_eq!(
        linear_in_space(&mut value, &heights, &entities, Some(5.0)),
        Some(3.0)
    );
    let text = value["value"].as_str().unwrap().to_owned();
    assert_eq!(text, "sqrt((5 mm)^2 - (3 mm)^2)");
    let q = mitcad_model::expr::evaluate(
        &text,
        &(),
        &mitcad_model::expr::EvalContext::default(),
        mitcad_model::expr::Unit::MM,
    )
    .unwrap();
    assert!((q.value - 4.0).abs() < 1e-12, "{q:?}");
    // A line's length the same.
    let mut value = json!({"type": "length", "line": "c3", "value": 5.0});
    assert_eq!(
        linear_in_space(&mut value, &heights, &entities, Some(5.0)),
        Some(3.0)
    );
    assert!((value["value"].as_f64().unwrap() - 4.0).abs() < 1e-12);
    // Shorter than the height, and driven.
    let mut value = json!({"type": "distance", "a": "p1", "b": "p2", "value": "2 mm"});
    assert_eq!(
        linear_in_space(&mut value, &heights, &entities, Some(2.0)),
        None
    );
    assert_eq!(value["value"], "2 mm");
    let mut value = json!({"type": "distance", "a": "p1", "b": "p2", "driven": true});
    assert_eq!(linear_in_space(&mut value, &heights, &entities, None), None);
    assert!(value.get("value").is_none());
}
