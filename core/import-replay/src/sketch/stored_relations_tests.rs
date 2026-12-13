// SPDX-License-Identifier: MIT
//! What the file stores of its sketch relations reaches the sketch
//! (mitcad#4377): a tangency's contact ends as the tangent's `at`, an
//! angular dimension's stored sector as its side, and a point the user
//! fixed as a fixed point.

use super::*;

/// An arc about (3, 1) cm from p4 (4, 1) to p6 (3, 2), and a line on from
/// p6 to p7 (1, 2), tangent to it there; `p8` lies where p6 is.
fn detail(constraint: Value) -> SketchDetail {
    let map = json!({
        "points": [{"id": "p3", "xyz": [3.0, 1.0, 0.0]},
                   {"id": "p4", "xyz": [4.0, 1.0, 0.0]},
                   {"id": "p6", "xyz": [3.0, 2.0, 0.0]},
                   {"id": "p7", "xyz": [1.0, 2.0, 0.0]},
                   {"id": "p8", "xyz": [3.0, 2.0, 0.0], "isFixed": true}],
        "curves": [{"id": "c0", "type": "SketchArc", "startSketchPoint": "p4",
                    "endSketchPoint": "p6", "centerSketchPoint": "p3",
                    "geometry": {"type": "Arc3D", "startPoint": [4.0, 1.0, 0.0],
                                 "endPoint": [3.0, 2.0, 0.0], "center": [3.0, 1.0, 0.0],
                                 "normal": [0.0, 0.0, 1.0], "referenceVector": [1.0, 0.0, 0.0],
                                 "radius": 1.0, "startAngle": 0.0,
                                 "endAngle": std::f64::consts::FRAC_PI_2}},
                   {"id": "c1", "type": "SketchLine", "startSketchPoint": "p6",
                    "endSketchPoint": "p7",
                    "geometry": {"type": "Line3D", "startPoint": [3.0, 2.0, 0.0],
                                 "endPoint": [1.0, 2.0, 0.0]}},
                   {"id": "c2", "type": "SketchLine", "startSketchPoint": "p8",
                    "endSketchPoint": "p7",
                    "geometry": {"type": "Line3D", "startPoint": [3.0, 2.0, 0.0],
                                 "endPoint": [1.0, 2.0, 0.0]}}],
        "constraints": [constraint],
    });
    SketchDetail::from_map(map.as_object().unwrap().clone())
}

fn tangent(line: &str, f3d: Value) -> Value {
    json!({"id": "k0", "type": "TangentConstraint",
           "refs": {"entities": [line, "c0"]}, "_f3d": f3d})
}

/// The translated tangent (the only constraint).
fn translated(constraint: Value) -> (SketchParts, Value) {
    let parts = translate(&detail(constraint), &ParamMap::default());
    assert!(parts.dropped.is_empty(), "{:?}", parts.dropped);
    assert_eq!(parts.constraints.len(), 1, "{:?}", parts.constraints);
    let c = parts.constraints[0].clone();
    assert_eq!(c["type"], "tangent");
    (parts, c)
}

/// The line's start (byte 1) on the arc's end (byte 0): the tangent holds
/// at that point; also where the two ends are two points at one place (the
/// first curve's end). Ends that are apart, a tangency of the shared class
/// (no bytes) and bytes for a whole circle leave `at` out as before.
#[test]
fn a_tangency_holds_at_the_ends_its_bytes_name() {
    let (parts, c) = translated(tangent("c1", json!({"mask": 256, "tangency": [1, 0, 1]})));
    assert_eq!(c["at"], json!(parts.ids["p6"]));
    let (parts, c) = translated(tangent("c2", json!({"mask": 256, "tangency": [1, 0, 1]})));
    assert_eq!(c["at"], json!(parts.ids["p8"]));
    // The line's end (p7) is not on the arc's end.
    let (_, c) = translated(tangent("c1", json!({"mask": 256, "tangency": [0, 0, 1]})));
    assert!(c.get("at").is_none(), "{c}");
    let (_, c) = translated(tangent("c1", json!({"mask": 256})));
    assert!(c.get("at").is_none(), "{c}");
}

/// A point the decoder reads as fixed (lane 3, `isFixed`) is a fixed point
/// of the sketch.
#[test]
fn a_fixed_point_comes_in_fixed() {
    let (parts, _) = translated(tangent("c1", json!({"mask": 256})));
    let fixed = |file: &str| {
        let ours = &parts.ids[file];
        parts
            .entities
            .iter()
            .find(|e| e["id"] == json!(ours))
            .and_then(|e| e.get("fixed"))
            .cloned()
    };
    assert_eq!(fixed("p8"), Some(json!(true)));
    assert_eq!(fixed("p6"), None);
}

/// Two lines from the corner at the origin: c0 along x to (4, 0) cm, c1
/// from (4, 2.31) to the corner (30° from c0, its direction pointing back
/// at the corner), and a 30° angle between them; with `_f3d.angular` the
/// measurement the file stores, its points `P0 - P1` along c0 and `P2 -
/// P3` along c1 (40 mm each), its arc point between c0 and c1.
fn angle_detail(angular: Option<Value>) -> SketchDetail {
    let rise = 4.0 * 30f64.to_radians().tan();
    let mut f3d = json!({"class": "6EEAFDE5-59C4-424D-8EBE-77CDBC562017"});
    if let Some(a) = angular {
        f3d["angular"] = a;
    }
    let map = json!({
        "points": [{"id": "p0", "xyz": [0.0, 0.0, 0.0]},
                   {"id": "p1", "xyz": [4.0, 0.0, 0.0]},
                   {"id": "p2", "xyz": [4.0, rise, 0.0]}],
        "curves": [{"id": "c0", "type": "SketchLine", "startSketchPoint": "p0",
                    "endSketchPoint": "p1"},
                   {"id": "c1", "type": "SketchLine", "startSketchPoint": "p2",
                    "endSketchPoint": "p0"}],
        "dimensions": [{"id": "d0", "type": "SketchAngularDimension",
                        "parameter": {"kind": "parameter", "name": "d1",
                                      "expression": "30 deg",
                                      "value": std::f64::consts::FRAC_PI_6, "unit": "deg"},
                        "isDriving": true, "refs": {"entities": ["c0", "c1"]},
                        "_f3d": f3d}],
    });
    SketchDetail::from_map(map.as_object().unwrap().clone())
}

fn measurement(quadrant: u32) -> Value {
    let rise = 4.0 * 30f64.to_radians().tan();
    json!({"angle": std::f64::consts::FRAC_PI_6, "quadrant": quadrant, "quadrantWord": quadrant,
           "points": [[4.0, 0.0, 0.0], [0.0, 0.0, 0.0], [4.0, rise, 0.0], [0.0, 0.0, 0.0]],
           "arcPoint": [1.2045, 0.2815, 0.0], "arcRadius": 1.2369})
}

/// The angle's rays reversed on each line, as translated.
fn side(detail: &SketchDetail) -> (bool, bool) {
    let parts = translate(detail, &ParamMap::default());
    assert!(parts.dropped.is_empty(), "{:?}", parts.dropped);
    let d = &parts.dimensions[0];
    assert_eq!(d["type"], "angle");
    (
        d["reverse_a"].as_bool().unwrap(),
        d["reverse_b"].as_bool().unwrap(),
    )
}

/// The stored sector decides: quadrant 0 measures between `P0 - P1` (c0's
/// direction) and `P2 - P3` (against c1's), so c1's ray is reversed; with
/// quadrant 2 (both reversed, the same angle on the opposite side) the
/// arc point still says which of the two the file shows. Without the
/// measurement the text's place decides, and with no text the sector
/// opposite.
#[test]
fn an_angle_keeps_the_sector_the_file_stores() {
    assert_eq!(side(&angle_detail(Some(measurement(0)))), (false, true));
    assert_eq!(side(&angle_detail(Some(measurement(2)))), (false, true));
    assert_eq!(side(&angle_detail(None)), (true, false));
}

/// The sector a stored arc point lies in, numbered as the file's quadrant
/// (mitcad#4546, the trace that set the corpus's quadrants against their
/// arcs): with `P0 - P1` along +x and `P2 - P3` at 30° from the corner at
/// the origin, an arc point between the two rays is in sector 0, one with
/// the first ray reversed in 1, both in 2, the second in 3; parallel lines
/// and an arc point on a line have none.
#[test]
fn a_stored_arc_point_names_its_sector() {
    let rise = 4.0 * 30f64.to_radians().tan();
    let at = |arc: [f64; 3]| AngularMeasurement {
        points: Some(vec![
            [4.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [4.0, rise, 0.0],
            [0.0, 0.0, 0.0],
        ]),
        arc_point: Some(arc),
        ..AngularMeasurement::default()
    };
    assert_eq!(stored_arc_sector(&at([1.2045, 0.2815, 0.0])), Some(0));
    assert_eq!(stored_arc_sector(&at([0.0, 0.5, 0.0])), Some(1));
    assert_eq!(stored_arc_sector(&at([-1.2045, -0.2815, 0.0])), Some(2));
    assert_eq!(stored_arc_sector(&at([0.0, -0.5, 0.0])), Some(3));
    assert_eq!(stored_arc_sector(&at([2.0, 0.0, 0.0])), None);
    let mut parallel = at([1.0, 1.0, 0.0]);
    parallel.points = Some(vec![
        [4.0, 0.0, 0.0],
        [0.0, 0.0, 0.0],
        [4.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
    ]);
    assert_eq!(stored_arc_sector(&parallel), None);
}
