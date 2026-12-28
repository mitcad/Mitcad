// SPDX-License-Identifier: MIT
//! Offsets of chains with an elliptical arc as sharp derived offsets
//! (mitcad#4014, the follow-up of mitcad#3977's chains with a spline).

use std::f64::consts::FRAC_PI_2;

use super::*;

/// The ellipse's radii (mm): major along x, minor along y, about (0, 0).
const A: f64 = 20.0;
const B: f64 = 10.0;

/// A point of the ellipse at parameter `t`, and its derivative.
fn ellipse(t: f64) -> ([f64; 2], [f64; 2]) {
    let (s, c) = t.sin_cos();
    ([A * c, B * s], [-A * s, B * c])
}

/// The exact offset of the ellipse by `d` outward (to the right of its
/// counter-clockwise run) at parameter `t`, and its derivative: the
/// offset's speed is the ellipse's times 1 + d / (radius of curvature).
fn outward(t: f64, d: f64) -> ([f64; 2], [f64; 2]) {
    let (p, v) = ellipse(t);
    let speed = v[0].hypot(v[1]);
    let n = [v[1] / speed, -v[0] / speed];
    let grow = 1.0 + d * A * B / speed.powi(3);
    (
        [p[0] + d * n[0], p[1] + d * n[1]],
        [v[0] * grow, v[1] * grow],
    )
}

/// The file's offset spline is not MitCad's offset (its middle bulges
/// 0.1 mm off the exact offset of the elliptical arc): the offset is left
/// out with its reason, as before, rather than kept with curves of its
/// own.
#[test]
fn an_offset_of_an_elliptical_arc_off_the_files_curves_is_left_out() {
    let pieces = 4;
    let h = FRAC_PI_2 / f64::from(pieces);
    let (s0, _) = outward(0.0, 3.0);
    let mut control: Vec<[f64; 2]> = vec![s0];
    for k in 0..pieces {
        let (t0, t1) = (h * f64::from(k), h * f64::from(k + 1));
        let ((p0, v0), (p1, v1)) = (outward(t0, 3.0), outward(t1, 3.0));
        control.push([p0[0] + v0[0] * h / 3.0, p0[1] + v0[1] * h / 3.0]);
        control.push([p1[0] - v1[0] * h / 3.0, p1[1] - v1[1] * h / 3.0]);
        control.push(p1);
    }
    // The middle control points pushed outward by 0.1 mm.
    control[6] = [control[6][0] + 0.1, control[6][1] + 0.1];
    let mut knots = vec![0.0; 4];
    for k in 1..pieces {
        knots.extend([f64::from(k) / f64::from(pieces); 3]);
    }
    knots.extend([1.0; 4]);
    let cm = |p: [f64; 2]| json!([p[0] / 10.0, p[1] / 10.0, 0.0]);
    let point = |id: &str, p: [f64; 2]| gpoint(id, p[0] / 10.0, p[1] / 10.0);
    let last = *control.last().unwrap();
    let points = vec![
        point("p1", [A, 0.0]),
        point("p2", [0.0, B]),
        point("p3", [0.0, 0.0]),
        point("p5", s0),
        point("p6", last),
    ];
    let curves = vec![
        json!({"id": "c1", "type": "SketchEllipticalArc",
               "startSketchPoint": "p1", "endSketchPoint": "p2", "centerSketchPoint": "p3",
               "majorAxisRadius": A / 10.0, "minorAxisRadius": B / 10.0,
               "majorAxis": [A / 10.0, 0.0, 0.0],
               "geometry": {"type": "EllipticalArc3D", "center": [0.0, 0.0, 0.0],
                            "normal": [0.0, 0.0, 1.0], "majorAxis": [1.0, 0.0, 0.0],
                            "majorRadius": A / 10.0, "minorRadius": B / 10.0,
                            "startAngle": 0.0, "endAngle": FRAC_PI_2}}),
        json!({"id": "c3", "type": "SketchControlPointSpline",
               "startSketchPoint": "p5", "endSketchPoint": "p6",
               "geometry": {"type": "NurbsCurve3D", "nurbs": {
                   "degree": 3, "isRational": false, "isPeriodic": false,
                   "controlPointCount": control.len(), "knots": knots,
                   "controlPoints": control.iter().map(|p| cm(*p)).collect::<Vec<_>>()}}}),
    ];
    let dump = group_sketch_dump(
        vec![json!({"name": "d1", "expression": "3 mm", "value": 0.3, "unit": "mm"})],
        points,
        curves,
        json!([{"id": "k0", "type": "OffsetConstraint",
                "refs": {"entities": ["c1", "c3"]},
                "props": {"distance": 0.3, "dimension": "d0",
                          "parentCurves": ["c1"], "childCurves": ["c3"]}}]),
        json!([{"id": "d0", "type": "SketchOffsetCurvesDimension",
                "parameter": param("d1", "3 mm", 0.3, "mm"), "refs": {"entities": ["c1"]}}]),
    );
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    let note = report.items[0].note.as_deref().unwrap_or_default();
    assert!(
        note.contains("is not where the file has its offset curves"),
        "{}",
        report.text()
    );
    let s = sketch_query(&doc);
    assert!(s["offsets"].as_array().is_none_or(Vec::is_empty), "{s}");
}
