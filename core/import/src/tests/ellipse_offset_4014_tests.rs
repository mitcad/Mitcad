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

/// An offset of a chain with an elliptical arc (mitcad#4014): a line from
/// (11, -12) to (20, 0) mm and, from its end, an elliptical arc (radii 20
/// and 10 about the origin) counter-clockwise to (0, 10), offset 3 mm to
/// the right (outward). The chain turns left at (20, 0), so the corner is
/// an outer one. The file's offset curves: the line's offset from
/// (13.4, -13.8) to (23, -1), where it meets the straight run back from
/// the start of the arc's offset (23, 0) along its tangent, and a spline
/// that runs that straight piece and then the arc's exact offset to
/// (0, 13), stored as cubic pieces of their own (Hermite pieces of the
/// exact offset, within a micrometre of it). The offset is MitCad's derived
/// offset with sharp corners: the curves are the file's, the spline made
/// anew by the offset, the corner shared, and the distance drives it.
#[test]
fn an_offset_of_a_chain_with_an_elliptical_arc_is_a_sharp_derived_offset() {
    let corner = [23.0, -1.0];
    let start = [23.0, 0.0];
    let end = [0.0, 13.0];
    // The offset spline: a straight piece from the corner to the start of
    // the arc's offset, then Hermite pieces of the exact offset.
    let pieces = 12;
    let mut control: Vec<[f64; 2]> = vec![corner, [23.0, -2.0 / 3.0], [23.0, -1.0 / 3.0], start];
    let h = FRAC_PI_2 / f64::from(pieces);
    for k in 0..pieces {
        let (t0, t1) = (h * f64::from(k), h * f64::from(k + 1));
        let ((p0, v0), (p1, v1)) = (outward(t0, 3.0), outward(t1, 3.0));
        control.push([p0[0] + v0[0] * h / 3.0, p0[1] + v0[1] * h / 3.0]);
        control.push([p1[0] - v1[0] * h / 3.0, p1[1] - v1[1] * h / 3.0]);
        control.push(p1);
    }
    let last = control.len() - 1;
    control[last] = end;
    let spans = f64::from(pieces + 1);
    let mut knots = vec![0.0; 4];
    for k in 1..=pieces {
        knots.extend([f64::from(k) / spans; 3]);
    }
    knots.extend([1.0; 4]);
    // The file's centimetres.
    let cm = |p: [f64; 2]| json!([p[0] / 10.0, p[1] / 10.0, 0.0]);
    let point = |id: &str, p: [f64; 2]| gpoint(id, p[0] / 10.0, p[1] / 10.0);
    let points = vec![
        point("p0", [11.0, -12.0]),
        point("p1", [A, 0.0]),
        point("p2", [0.0, B]),
        point("p3", [0.0, 0.0]),
        point("p4", [13.4, -13.8]),
        point("p5", corner),
        point("p6", end),
    ];
    let curves = vec![
        gline("c0", "p0", "p1"),
        json!({"id": "c1", "type": "SketchEllipticalArc",
               "startSketchPoint": "p1", "endSketchPoint": "p2", "centerSketchPoint": "p3",
               "majorAxisRadius": A / 10.0, "minorAxisRadius": B / 10.0,
               "majorAxis": [A / 10.0, 0.0, 0.0],
               "geometry": {"type": "EllipticalArc3D", "center": [0.0, 0.0, 0.0],
                            "normal": [0.0, 0.0, 1.0], "majorAxis": [1.0, 0.0, 0.0],
                            "majorRadius": A / 10.0, "minorRadius": B / 10.0,
                            "startAngle": 0.0, "endAngle": FRAC_PI_2}}),
        gline("c2", "p4", "p5"),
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
                "refs": {"entities": ["c1", "c3", "c0", "c2"]},
                "props": {"distance": 0.3, "dimension": "d0",
                          "parentCurves": ["c0", "c1"],
                          "childCurves": ["c2", "c3"]}}]),
        json!([{"id": "d0", "type": "SketchOffsetCurvesDimension",
                "parameter": param("d1", "3 mm", 0.3, "mm"), "refs": {"entities": ["c1"]}}]),
    );
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_parametric(&report);
    assert_eq!(report.items[0].note, None, "{}", report.text());
    let s = sketch_query(&doc);
    assert!(s["error"].is_null(), "{s}");
    let offsets = s["offsets"].as_array().unwrap();
    assert_eq!(offsets.len(), 1, "{s}");
    let o = &offsets[0];
    assert_eq!(o["derived"], true, "{s}");
    assert_eq!(o["sharp"], true, "{s}");
    assert_ne!(o["left"], true, "{s}");
    assert!(o["corners"].as_array().is_none_or(Vec::is_empty), "{s}");
    let source = entity(&s, o["curves"][1].as_str().unwrap());
    assert_eq!(source["type"], "elliptical_arc", "{s}");
    let results = o["results"].as_array().unwrap();
    assert_eq!(results.len(), 2, "{s}");
    let line = entity(&s, results[0].as_str().unwrap());
    let spline = entity(&s, results[1].as_str().unwrap());
    assert_eq!(line["type"], "line", "{s}");
    assert_eq!(spline["type"], "spline", "{s}");
    // The corner, the file's point, ends the line and starts the spline;
    // the spline ends at the file's point at the end of the arc's offset.
    let shared = point_at(&s, corner);
    assert_eq!(line["end"], shared, "{s}");
    assert_eq!(spline["control"][0], shared, "{s}");
    let last = spline["control"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert_eq!(last, point_at(&s, end), "{s}");
    // The elliptical arc starts at the line's end, which the file's curves
    // share.
    assert_eq!(source["start"], point_at(&s, [A, 0.0]), "{s}");
    // The distance drives the offset: at 4 mm the line's offset runs
    // through (23.2, -2.4) along (0.6, 0.8) and meets the run back from
    // (24, 0) at (24, -4/3).
    doc.set_parameter_expression("d1", "4 mm", None).unwrap();
    let s = sketch_query(&doc);
    point_at(&s, [24.0, -4.0 / 3.0]);
    point_at(&s, [0.0, 14.0]);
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
