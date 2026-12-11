// SPDX-License-Identifier: MIT
//! An offset's source chain joined where two curves end at one place with a
//! point each (mitcad#4134): linked curves of two projections, where the
//! file's offset follows the chain as one. And a vertex input found by its
//! place where the faces through it name no vertex there.

use std::f64::consts::FRAC_PI_2;

use super::*;
use mitcad_model_api::DocumentApi;

/// The ellipse's radii (mm): major along x, minor along y, about (0, 0).
const A: f64 = 20.0;
const B: f64 = 10.0;

/// The exact offset of the ellipse by `d` outward (to the right of its
/// counter-clockwise run) at parameter `t`, and its derivative.
fn outward(t: f64, d: f64) -> ([f64; 2], [f64; 2]) {
    let (s, c) = t.sin_cos();
    let (p, v) = ([A * c, B * s], [-A * s, B * c]);
    let speed = v[0].hypot(v[1]);
    let n = [v[1] / speed, -v[0] / speed];
    let grow = 1.0 + d * A * B / speed.powi(3);
    (
        [p[0] + d * n[0], p[1] + d * n[1]],
        [v[0] * grow, v[1] * grow],
    )
}

/// The chain of `an_offset_of_a_chain_with_an_elliptical_arc_is_a_sharp_
/// derived_offset` (mitcad#4014): a line from (11, -12) to (20, 0) mm and
/// an elliptical arc (radii 20 and 10 about the origin) counter-clockwise
/// from (20, 0) to (0, 10), offset 3 mm outward, both fixed as linked
/// curves come in. The line ends at a point of its own, 2e-12 mm from the
/// arc's start, as two projections leave them: the chain is one for the
/// file's offset. The offset comes in as MitCad's derived offset of the
/// two curves, the two points kept and held by a Coincident, through which
/// the model follows the chain; the distance drives it.
#[test]
fn ends_at_one_place_with_a_point_each_join_the_offset_chain() {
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
    let fixed = |id: &str, p: [f64; 2]| gfixed(id, p[0] / 10.0, p[1] / 10.0);
    let points = vec![
        fixed("p0", [11.0, -12.0]),
        fixed("p1", [A, 0.0]),
        fixed("p2", [0.0, B]),
        fixed("p3", [0.0, 0.0]),
        point("p4", [13.4, -13.8]),
        point("p5", corner),
        point("p6", end),
        // The line's own end, at the arc's start.
        fixed("p7", [A + 2e-12, 0.0]),
    ];
    let curves = vec![
        json!({"id": "c0", "type": "SketchLine", "startSketchPoint": "p0",
               "endSketchPoint": "p7", "isFixed": true}),
        json!({"id": "c1", "type": "SketchEllipticalArc",
               "startSketchPoint": "p1", "endSketchPoint": "p2", "centerSketchPoint": "p3",
               "majorAxisRadius": A / 10.0, "minorAxisRadius": B / 10.0,
               "majorAxis": [A / 10.0, 0.0, 0.0], "isFixed": true,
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
    // The chain: the line, then the arc.
    let curves = o["curves"].as_array().unwrap();
    assert_eq!(curves.len(), 2, "{s}");
    let line = entity(&s, curves[0].as_str().unwrap());
    let arc = entity(&s, curves[1].as_str().unwrap());
    assert_eq!(line["type"], "line", "{s}");
    assert_eq!(arc["type"], "elliptical_arc", "{s}");
    // Each keeps its point; a Coincident holds the two, active.
    let (a, b) = (line["end"].clone(), arc["start"].clone());
    assert_ne!(a, b, "{s}");
    let joined = s["constraints"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|k| k["type"] == "coincident")
        .filter(|k| (k["point"] == a && k["entity"] == b) || (k["point"] == b && k["entity"] == a))
        .collect::<Vec<_>>();
    assert_eq!(joined.len(), 1, "{s}");
    assert_ne!(joined[0]["active"], false, "{s}");
    let results = o["results"].as_array().unwrap();
    assert_eq!(results.len(), 2, "{s}");
    assert_eq!(
        entity(&s, results[0].as_str().unwrap())["type"],
        "line",
        "{s}"
    );
    assert_eq!(
        entity(&s, results[1].as_str().unwrap())["type"],
        "spline",
        "{s}"
    );
    // The distance drives the offset: at 4 mm the line's offset meets the
    // run back from (24, 0) at (24, -4/3), and the arc's ends at (0, 14).
    doc.set_parameter_expression("d1", "4 mm", None).unwrap();
    let s = sketch_query(&doc);
    assert!(s["error"].is_null(), "{s}");
    point_at(&s, [24.0, -4.0 / 3.0]);
    point_at(&s, [0.0, 14.0]);
}

/// Without the join the chain falls apart: the line's own end 0.1 mm from
/// the arc's start is no join, and the offset is left out with its reason,
/// as before.
#[test]
fn ends_apart_do_not_join_the_offset_chain() {
    let point = |id: &str, p: [f64; 2]| gpoint(id, p[0] / 10.0, p[1] / 10.0);
    let fixed = |id: &str, p: [f64; 2]| gfixed(id, p[0] / 10.0, p[1] / 10.0);
    let (s0, _) = outward(0.0, 3.0);
    let (s1, _) = outward(FRAC_PI_2, 3.0);
    let points = vec![
        fixed("p0", [11.0, -12.0]),
        fixed("p1", [A, 0.0]),
        fixed("p2", [0.0, B]),
        fixed("p3", [0.0, 0.0]),
        point("p5", s0),
        point("p6", s1),
        fixed("p7", [A + 0.1, 0.0]),
    ];
    let curves = vec![
        json!({"id": "c0", "type": "SketchLine", "startSketchPoint": "p0",
               "endSketchPoint": "p7", "isFixed": true}),
        json!({"id": "c1", "type": "SketchEllipticalArc",
               "startSketchPoint": "p1", "endSketchPoint": "p2", "centerSketchPoint": "p3",
               "majorAxisRadius": A / 10.0, "minorAxisRadius": B / 10.0,
               "majorAxis": [A / 10.0, 0.0, 0.0], "isFixed": true,
               "geometry": {"type": "EllipticalArc3D", "center": [0.0, 0.0, 0.0],
                            "normal": [0.0, 0.0, 1.0], "majorAxis": [1.0, 0.0, 0.0],
                            "majorRadius": A / 10.0, "minorRadius": B / 10.0,
                            "startAngle": 0.0, "endAngle": FRAC_PI_2}}),
        gline("c3", "p5", "p6"),
    ];
    let dump = group_sketch_dump(
        vec![json!({"name": "d1", "expression": "3 mm", "value": 0.3, "unit": "mm"})],
        points,
        curves,
        json!([{"id": "k0", "type": "OffsetConstraint",
                "refs": {"entities": ["c1", "c0", "c3"]},
                "props": {"distance": 0.3, "dimension": "d0",
                          "parentCurves": ["c1", "c0"], "childCurves": ["c3"]}}]),
        json!([{"id": "d0", "type": "SketchOffsetCurvesDimension",
                "parameter": param("d1", "3 mm", 0.3, "mm"), "refs": {"entities": ["c1"]}}]),
    );
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    let note = report.items[0].note.as_deref().unwrap_or_default();
    assert!(
        note.contains("its source curves do not join into one chain"),
        "{}",
        report.text()
    );
    let s = sketch_query(&doc);
    assert!(s["offsets"].as_array().is_none_or(Vec::is_empty), "{s}");
    assert!(
        s["constraints"]
            .as_array()
            .into_iter()
            .flatten()
            .all(|k| k["type"] != "coincident"),
        "{s}"
    );
}

/// A vertex input where no group of the faces through its point names a
/// vertex of the replay (mitcad#4134: eight faces of two crossing round
/// bars through one corner): the body's vertex at the point by the kernel's
/// own name for it. The mock's block knows only its end faces' planes, so
/// its corner (4, 0, 1) cm, named by the top and a side face, is no vertex
/// of the top face alone; an extrusion up to it comes in up to it.
#[test]
fn a_vertex_input_the_faces_through_it_do_not_name_is_found_by_its_place() {
    let block = || {
        vec![
            rectangle_sketch(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        ]
    };
    let mut first = Document::new(MockKernel::default());
    import(&mut first, &timeline_dump(block()));
    let faces: Vec<String> = first
        .body_shape(BodyUid::new(FeatureUid(2), 0))
        .expect("the block")
        .faces
        .iter()
        .map(ToString::to_string)
        .collect();
    let top = faces
        .iter()
        .find(|f| f.contains(":end("))
        .expect("a top face");
    let side = faces
        .iter()
        .find(|f| f.contains(":side("))
        .expect("a side face");
    let vertex = format!("V{{{top}|{side}}}")
        .parse::<mitcad_model::VertexName>()
        .unwrap()
        .to_string();
    let mut items = block();
    let mut item = extrude(2, 0, "NewBodyFeatureOperation", "d2");
    let detail = item["detail"].as_object_mut().unwrap();
    detail.remove("taperAngleOne");
    detail.insert(
        "extentOne".to_owned(),
        json!({"_type": "ToEntityExtentDefinition",
               "entity": {"kind": "vertex", "objectType": "BRepVertex", "point": [4.0, 0.0, 1.0]}}),
    );
    items.push(item);
    let mut doc = Document::new(MockKernel::default());
    doc.kernel()
        .vertex_points
        .borrow_mut()
        .insert(vertex.clone(), [40.0, 0.0, 10.0]);
    let report = import(&mut doc, &timeline_dump(items));
    assert_eq!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let def: Value =
        serde_json::from_str(&doc.query(r#"{"query": "feature", "uid": "F3"}"#).unwrap()).unwrap();
    assert_eq!(
        def["def"]["extent"]["object"],
        json!({"type": "point", "point": {"body": "F2.b0", "vertex": vertex}}),
        "{def}"
    );
    assert_eq!(doc.status(FeatureUid(3)).and_then(|s| s.error()), None);
}
