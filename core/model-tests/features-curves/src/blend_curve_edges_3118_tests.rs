// SPDX-License-Identifier: MIT
//! Blend Curve from the ends of model edges (mitcad#3118, GitHub
//! mitcad/Mitcad#1087) with the mock kernel: a blend between the ends of two
//! edges of two boxes, tangent (G1) to both and with G2 their curvature (a
//! line's: none); the blend following the edges when a box changes size or
//! place; links to bodies that are no edge's refused; the design file keeping
//! the edges. The loft along it between the two solids, on the real kernel:
//! `tools/cli/tests/blend_curve_edges.json`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// Box1's edge along X at y = 0, z = 0, from (0, 0, 0) to its length.
const EDGE_A: &str = "E{F1:bottom|F1:side0}";
/// Box2's edge along X at its low y and z, from its corner on.
const EDGE_B: &str = "E{F2:bottom|F2:side0}";

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .query(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn uid(name: &str) -> FeatureUid {
    name.parse().unwrap()
}

fn status(doc: &Document<MockKernel>, feature: &str) -> FeatureStatus {
    doc.status(uid(feature)).cloned().expect("recomputed")
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
}

/// A box on XY at `corner`, `length` along X, 10 wide and 10 high.
fn box_def(corner: [f64; 2], length: f64) -> Value {
    json!({"type": "box", "plane": "xy", "corner": corner, "length": length,
           "width": 10, "height": 10, "operation": "new_body"})
}

/// One end of a blend at an edge of a body.
fn edge_end(body: &str, edge: &str, end: &str, continuity: &str) -> Value {
    json!({"curve": {"body": body, "edge": edge}, "end": end, "continuity": continuity})
}

/// The blend from Box1's edge's end to Box2's edge's start.
fn blend(first: &str, second: &str) -> Value {
    json!({"type": "blend_curve",
           "first": edge_end("F1.b0", EDGE_A, "end", first),
           "second": edge_end("F2.b0", EDGE_B, "start", second)})
}

/// A kernel whose boxes' edges lie on their bounds, as `curves_of` gives
/// them too.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.box_edge_curves.set(true);
    kernel
}

/// Box1 (F1): x 0 to 20, y and z 0 to 10. Box2 (F2): x 60 to 80, y 30 to
/// 40, z 0 to 10. BlendCurve1 (F3) from the end of Box1's edge along X
/// at y = 0, z = 0, (20, 0, 0), to the start of Box2's, (60, 30, 0).
fn two_boxes(first: &str, second: &str) -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    assert_eq!(add(&mut doc, box_def([0.0, 0.0], 20.0)), "F1");
    assert_eq!(add(&mut doc, box_def([60.0, 30.0], 20.0)), "F2");
    assert_eq!(add(&mut doc, blend(first, second)), "F3");
    assert_eq!(status(&doc, "F3"), FeatureStatus::Ok);
    doc
}

/// The curve's Bézier poles (one span, clamped).
fn poles(doc: &Document<MockKernel>, feature: &str) -> Vec<[f64; 3]> {
    let curve = doc.feature_curve(uid(feature)).expect("a curve");
    assert_eq!(curve.len(), 1, "one piece");
    match &curve[0].curve {
        Curve3::BSpline {
            degree,
            poles,
            knots,
            ..
        } => {
            assert_eq!(poles.len(), *degree as usize + 1, "one Bézier span");
            assert_eq!(knots.len(), 2 * poles.len());
            poles.clone()
        }
        other => panic!("a B-spline, not {other:?}"),
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn scale(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    let d = sub(a, b);
    dot(d, d).sqrt() <= 1e-6
}

/// A Bézier span's end: its point, its unit direction of travel (from the
/// start into the span, at the end on out of it) and its curvature vector.
fn bezier_end(poles: &[[f64; 3]], at_end: bool) -> ([f64; 3], [f64; 3], [f64; 3]) {
    let n = poles.len() - 1;
    let (p0, p1, p2) = if at_end {
        (poles[n], poles[n - 1], poles[n - 2])
    } else {
        (poles[0], poles[1], poles[2])
    };
    let degree = n as f64;
    let d1 = scale(sub(p1, p0), degree);
    let d2 = scale(
        [
            p2[0] - 2.0 * p1[0] + p0[0],
            p2[1] - 2.0 * p1[1] + p0[1],
            p2[2] - 2.0 * p1[2] + p0[2],
        ],
        degree * (degree - 1.0),
    );
    let speed = dot(d1, d1).sqrt();
    let t = scale(d1, 1.0 / speed);
    let across = sub(d2, scale(t, dot(d2, t)));
    let travel = if at_end { scale(t, -1.0) } else { t };
    (p0, travel, scale(across, 1.0 / (speed * speed)))
}

#[test]
fn the_ends_of_two_edges_of_two_solids_are_joined_tangent_and_curvature_continuous() {
    for (continuity, count) in [("tangent", 4), ("curvature", 6)] {
        let doc = two_boxes(continuity, continuity);
        let poles = poles(&doc, "F3");
        assert_eq!(poles.len(), count, "{continuity}");
        // It leaves Box1's edge at its end on along it, +X.
        let (at, travel, curvature) = bezier_end(&poles, false);
        assert!(close(at, [20.0, 0.0, 0.0]), "{continuity}: {at:?}");
        assert!(close(travel, [1.0, 0.0, 0.0]), "{continuity}: {travel:?}");
        // And arrives at Box2's edge's start running on into it, +X.
        let (end, arrival, end_curvature) = bezier_end(&poles, true);
        assert!(close(end, [60.0, 30.0, 0.0]), "{continuity}: {end:?}");
        assert!(close(arrival, [1.0, 0.0, 0.0]), "{continuity}: {arrival:?}");
        if continuity == "curvature" {
            // A straight edge's curvature: none.
            assert!(close(curvature, [0.0; 3]), "{curvature:?}");
            assert!(close(end_curvature, [0.0; 3]), "{end_curvature:?}");
        }
    }
}

#[test]
fn the_blend_follows_the_edge_ends_when_a_solid_changes() {
    let mut doc = two_boxes("curvature", "tangent");
    // Box1 30 long: its edge ends at (30, 0, 0).
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": box_def([0.0, 0.0], 30.0)}),
    );
    assert_eq!(status(&doc, "F3"), FeatureStatus::Ok);
    let (at, travel, _) = bezier_end(&poles(&doc, "F3"), false);
    assert!(close(at, [30.0, 0.0, 0.0]), "{at:?}");
    assert!(close(travel, [1.0, 0.0, 0.0]), "{travel:?}");
    // Box2 moved to (70, 50): its edge starts at (70, 50, 0).
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": box_def([70.0, 50.0], 20.0)}),
    );
    assert_eq!(status(&doc, "F3"), FeatureStatus::Ok);
    let moved = poles(&doc, "F3");
    let (at, travel, _) = bezier_end(&moved, true);
    assert!(close(at, [70.0, 50.0, 0.0]), "{at:?}");
    assert!(close(travel, [1.0, 0.0, 0.0]), "{travel:?}");
    // The design file keeps both edges, their ends and choices.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, kernel()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    assert_eq!(status(&loaded, "F3"), FeatureStatus::Ok);
    assert_eq!(poles(&loaded, "F3"), moved);
    let feature = query(&loaded, json!({"query": "feature", "uid": "F3"}));
    let def = &feature["def"];
    assert_eq!(
        def["first"],
        edge_end("F1.b0", EDGE_A, "end", "curvature"),
        "{feature}"
    );
    assert_eq!(
        def["second"],
        edge_end("F2.b0", EDGE_B, "start", "tangent"),
        "{feature}"
    );
    assert!(def.get("links").is_none(), "no links: {feature}");
}

#[test]
fn an_edge_end_and_a_sketch_curve_end_are_joined_and_stray_links_refused() {
    let mut doc = Document::new(kernel());
    add(&mut doc, box_def([0.0, 0.0], 20.0));
    // 3DSketch2 (F2): a line along Y from (40, 20, 5) to (40, 30, 5).
    add(
        &mut doc,
        json!({"type": "spatial_sketch", "support": "xy",
               "points": [{"id": "p1", "at": [40, 20, 5]}, {"id": "p2", "at": [40, 30, 5]}],
               "curves": [{"id": "c3", "type": "line", "start": "p1", "end": "p2"}]}),
    );
    let def = json!({"type": "blend_curve",
        "first": edge_end("F1.b0", EDGE_A, "end", "tangent"),
        "second": {"curve": {"sketch": "F2", "curve": "c3"}, "end": "start"}});
    let blend = add(&mut doc, def.clone());
    assert_eq!(status(&doc, &blend), FeatureStatus::Ok);
    let poles = poles(&doc, &blend);
    let (at, travel, _) = bezier_end(&poles, true);
    assert!(close(at, [40.0, 20.0, 5.0]) && close(travel, [0.0, 1.0, 0.0]));
    // A link to a body that is not an edge end's is refused.
    let mut stray = def;
    stray["links"] = json!({"F9.b0": {"source": "O1"}});
    let refused = doc
        .command(&json!({"cmd": "add_feature", "def": stray}).to_string())
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("not the body of one of its edges"),
        "{refused}"
    );
    // A face is no end.
    let refused = doc
        .command(
            &json!({"cmd": "add_feature", "def": {"type": "blend_curve",
                "first": {"curve": {"body": "F1.b0", "face": "F1:top"}},
                "second": edge_end("F1.b0", EDGE_A, "start", "tangent")}})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(
        refused
            .contains("a blend curve joins ends of sketch curves, model edges or curve features"),
        "{refused}"
    );
}
