// SPDX-License-Identifier: MIT
//! An angle dimension of a `.sldprt` part saved before 2006, as the part's
//! reader gives it (mitcad#5458, `core/sldprt/src/history/dims.rs`): the
//! trapezoid of the corpus's part of `_MO_VERSION_1950`, its left side at
//! 45 degrees to its bottom (`SketchAngularDimension` between the two
//! lines, its value in radians and no text position), its top and bottom
//! 100 mm apart, its top 60 mm, both horizontal; extruded 10 mm. The angle
//! comes in as a driving angle dimension; set to 60 degrees, the sketch
//! solves with the left side at 60 degrees, the rest kept, and the
//! extrusion rebuilds.

use super::*;
use mitcad_model_api::DocumentApi;

/// The trapezoid's sketch in the reader's form (cm, the reader's ids and
/// parameter names).
fn trapezoid_sketch() -> Value {
    let run = 10.0 / 70f64.to_radians().tan();
    let corners = [
        (15.0, 0.0),
        (15.0 + run, 10.0),
        (15.0 + run - 6.0, 10.0),
        (15.0 + run - 16.0, 0.0),
    ];
    let points: Vec<Value> = corners
        .iter()
        .enumerate()
        .map(|(i, &(x, y))| json!({"id": format!("p{i}"), "xyz": [x, y, 0.0]}))
        .collect();
    let curves: Vec<Value> = (0..4)
        .map(|i| {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            json!({"id": format!("c{i}"), "type": "SketchLine",
                   "startSketchPoint": format!("p{i}"), "endSketchPoint": format!("p{}", (i + 1) % 4),
                   "geometry": {"type": "Line3D", "startPoint": [a.0, a.1, 0.0],
                                "endPoint": [b.0, b.1, 0.0]}})
        })
        .collect();
    let parameter = |name: &str, value: f64, unit: &str| json!({"kind": "parameter", "name": format!("{name}@Sketch1"), "value": value, "unit": unit});
    let quarter = std::f64::consts::FRAC_PI_4;
    json!({
        "index": 0, "name": "Sketch1", "objectType": "Sketch",
        "detail": {
            "name": "Sketch1",
            "referencePlane": {"kind": "construction_plane", "name": "XY Plane", "origin": "XY",
                               "timeline_index": null},
            "model_frame": {"origin": [0.0, 0.0, 0.0], "x_axis": [1.0, 0.0, 0.0],
                            "y_axis": [0.0, 1.0, 0.0], "z_axis": [0.0, 0.0, 1.0],
                            "sketch_to_model": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                                                [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "points": points,
            "curves": curves,
            "constraints": [
                {"type": "HorizontalConstraint", "refs": {"line": "c1"}, "id": "k0"},
                {"type": "HorizontalConstraint", "refs": {"line": "c3"}, "id": "k1"}
            ],
            "dimensions": [
                {"refs": {"line": "c1", "entityTwo": "c3"}, "id": "d0",
                 "type": "SketchOffsetDimension", "isDriving": true, "value": 10.0,
                 "parameter": parameter("D1", 10.0, "cm")},
                {"refs": {"lineOne": "c2", "lineTwo": "c3"}, "id": "d1",
                 "type": "SketchAngularDimension", "isDriving": true, "value": quarter,
                 "parameter": parameter("D2", quarter, "rad")},
                {"refs": {"entityOne": "p1", "entityTwo": "p2"},
                 "props": {"orientation": "AlignedDimensionOrientation"}, "id": "d2",
                 "type": "SketchLinearDimension", "isDriving": true, "value": 6.0,
                 "parameter": parameter("D4", 6.0, "cm")}
            ]
        }
    })
}

/// The angle (radians) between `a - corner` and `b - corner`.
fn angle_at(corner: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (u, w) = (
        [a[0] - corner[0], a[1] - corner[1]],
        [b[0] - corner[0], b[1] - corner[1]],
    );
    (u[0] * w[1] - u[1] * w[0])
        .abs()
        .atan2(u[0] * w[0] + u[1] * w[1])
}

#[test]
fn an_older_part_s_angle_drives_its_sketch_and_the_extrusion_follows() {
    let dump = timeline_dump(vec![
        trapezoid_sketch(),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ]);
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_parametric(&report);
    assert_eq!(
        report.items[1].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let s = sketch_query(&doc);
    assert!(s["error"].is_null(), "{s}");
    let dimensions = s["dimensions"].as_array().expect("dimensions");
    assert_eq!(dimensions.len(), 3, "{s}");
    let angles: Vec<&Value> = dimensions.iter().filter(|d| d["type"] == "angle").collect();
    assert_eq!(angles.len(), 1, "{s}");
    assert!(angles[0]["driven"] != true, "a driving angle: {s}");
    let id = angles[0]["id"].as_str().expect("the angle's id").to_owned();
    // The corners (mm).
    let run = 100.0 / 70f64.to_radians().tan();
    let ids: Vec<String> = [
        [150.0, 0.0],
        [150.0 + run, 100.0],
        [150.0 + run - 60.0, 100.0],
        [150.0 + run - 160.0, 0.0],
    ]
    .iter()
    .map(|&p| point_at(&s, p))
    .collect();
    let corner = |s: &Value, i: usize| at(s, &ids[i]);
    let left = angle_at(corner(&s, 3), corner(&s, 2), corner(&s, 0));
    assert!((left - std::f64::consts::FRAC_PI_4).abs() < 1e-9, "{left}");

    doc.command(
        &json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": id,
                "value": "60 deg"})
        .to_string(),
    )
    .unwrap();
    let s = sketch_query(&doc);
    assert!(s["error"].is_null(), "{s}");
    let [p0, p1, p2, p3] = [0, 1, 2, 3].map(|i| corner(&s, i));
    let left = angle_at(p3, p2, p0);
    assert!(
        (left - 60f64.to_radians()).abs() < 1e-6,
        "{} degrees: {s}",
        left.to_degrees()
    );
    // The top and the bottom still horizontal, 100 mm apart, the top 60 mm.
    assert!(
        (p1[1] - p2[1]).abs() < 1e-6 && (p3[1] - p0[1]).abs() < 1e-6,
        "{s}"
    );
    assert!(((p1[1] - p0[1]).abs() - 100.0).abs() < 1e-6, "{s}");
    assert!(((p1[0] - p2[0]).abs() - 60.0).abs() < 1e-6, "{s}");
    assert_eq!(doc.status(FeatureUid(2)).map(|r| r.is_ok()), Some(true));
    assert_eq!(doc.bodies().len(), 1);
}
