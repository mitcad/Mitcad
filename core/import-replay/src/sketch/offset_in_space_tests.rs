// SPDX-License-Identifier: MIT
//! Offset dimensions to lines off the sketch's plane (mitcad#4123).
//!
//! A reported design's sketch dimensions two of its lines 0.5 mm from
//! linked lines of edges of another component that lie 0.0457 mm off the
//! sketch's plane. The file keeps the distance in space between the
//! parallel lines (its line at 0.4979 mm from the edge's in the plane);
//! the import held 0.5 mm in the plane, which moved the lines 2.1 µm. The
//! body extruded from them was 2.1 µm off the file's, a later sketch's
//! curves projected from that body no longer met its own lines, and its
//! largest region was open: the extrusion of it touched no body.

use super::*;

/// The file's own numbers (cm, as it stores them): the sketch's line at
/// x = -0.80179046 and the linked line at x = -0.752, `height` above the
/// plane, both along y; a 0.5 mm offset dimension between them.
fn detail(height: f64) -> SketchDetail {
    let x = -0.801_790_459_793_771_3;
    let map = json!({
        "points": [{"id": "p0", "xyz": [x, 1.45, 0.0]},
                   {"id": "p1", "xyz": [x, 3.276, 0.0]},
                   {"id": "p2", "xyz": [-0.752, 2.29, height]},
                   {"id": "p3", "xyz": [-0.752, 3.63, height]}],
        "curves": [{"id": "c0", "type": "SketchLine",
                    "startSketchPoint": "p0", "endSketchPoint": "p1",
                    "geometry": {"type": "Line3D", "startPoint": [x, 1.45, 0.0],
                                 "endPoint": [x, 3.276, 0.0]}},
                   {"id": "c1", "type": "SketchLine", "isReference": true, "isLinked": true,
                    "startSketchPoint": "p2", "endSketchPoint": "p3",
                    "geometry": {"type": "Line3D", "startPoint": [-0.752, 2.29, height],
                                 "endPoint": [-0.752, 3.63, height]}}],
        "dimensions": [{"id": "d0", "type": "SketchOffsetDimension",
                        "parameter": {"kind": "parameter", "name": "d16",
                                      "expression": "0.5 mm", "value": 0.05, "unit": "mm"},
                        "isDriving": true, "value": 0.05,
                        "refs": {"entityTwo": "c0", "line": "c1"}}],
    });
    SketchDetail::from_map(map.as_object().unwrap().clone())
}

/// The file's height of the linked line, cm.
const HEIGHT: f64 = 0.004_572_757_759_27;

/// The distance in the plane between the file's two lines, mm.
const IN_PLANE: f64 = 8.017_904_597_937_713 - 7.52;

#[test]
fn an_offset_to_a_line_off_the_plane_holds_the_file_s_distance_in_space() {
    let parts = translate(&detail(HEIGHT), &ParamMap::default());
    assert!(parts.dropped.is_empty(), "{:?}", parts.dropped);
    assert_eq!(parts.in_space, 1);
    let [d] = &parts.dimensions[..] else {
        panic!("{:?}", parts.dimensions);
    };
    assert_eq!(d["type"], "line_distance");
    let value = d["value"].as_f64().unwrap();
    // The file's lines lie that far apart in the plane (within 1 nm).
    assert!(
        (value - IN_PLANE).abs() < 1e-6,
        "{value} against {IN_PLANE}"
    );
    // And 0.5 mm apart in space.
    let h = HEIGHT * 10.0;
    assert!(((value * value + h * h).sqrt() - 0.5).abs() < 1e-9);
}

#[test]
fn an_offset_between_lines_in_the_plane_stays_as_it_is() {
    let parts = translate(&detail(0.0), &ParamMap::default());
    assert_eq!(parts.in_space, 0);
    let [d] = &parts.dimensions[..] else {
        panic!("{:?}", parts.dimensions);
    };
    assert!((d["value"].as_f64().unwrap() - 0.5).abs() < 1e-12, "{d}");
}

/// A parameter's value becomes the expression of the parameter whose
/// value in the plane gives it in space (the expression's value and a
/// driven dimension: `linear_in_space_tests`); a value that does not reach
/// across the height stays as it is.
#[test]
fn a_parameter_value_becomes_its_distance_in_the_plane() {
    let heights: HashMap<String, f64> = [("c1".to_owned(), 0.0), ("c2".to_owned(), 3.0)]
        .into_iter()
        .collect();
    let mut value = json!({"type": "line_distance", "a": "c1", "b": "c2", "value": "5 mm"});
    assert_eq!(offset_in_space(&mut value, &heights, Some(5.0)), Some(3.0));
    assert_eq!(value["value"], "sqrt((5 mm)^2 - (3 mm)^2)");
    // A point and a line the same.
    let mut value = json!({"type": "point_line_distance", "point": "c2", "line": "c1",
                           "value": 5.0});
    assert_eq!(offset_in_space(&mut value, &heights, Some(5.0)), Some(3.0));
    assert!((value["value"].as_f64().unwrap() - 4.0).abs() < 1e-12);
    // Shorter than the height.
    let mut value = json!({"type": "line_distance", "a": "c1", "b": "c2", "value": "2 mm"});
    assert_eq!(offset_in_space(&mut value, &heights, Some(2.0)), None);
    assert_eq!(value["value"], "2 mm");
}

/// A value that does not reach across the height, and a driven
/// dimension, stay as they are.
#[test]
fn a_value_shorter_than_the_height_or_a_driven_one_stays_as_it_is() {
    let heights: HashMap<String, f64> = [("c1".to_owned(), 0.0), ("c2".to_owned(), 3.0)]
        .into_iter()
        .collect();
    let mut value = json!({"type": "line_distance", "a": "c1", "b": "c2", "value": "2 mm"});
    assert_eq!(offset_in_space(&mut value, &heights, Some(2.0)), None);
    assert_eq!(value["value"], "2 mm");
    let mut value = json!({"type": "line_distance", "a": "c1", "b": "c2", "driven": true});
    assert_eq!(offset_in_space(&mut value, &heights, None), None);
    assert!(value.get("value").is_none());
}
