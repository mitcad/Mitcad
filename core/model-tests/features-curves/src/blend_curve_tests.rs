// SPDX-License-Identifier: MIT
//! Blend Curve (mitcad#3116, GitHub mitcad/Mitcad#1078) with the mock
//! kernel: two skew lines of two 3D sketches joined in model space, the
//! curve meeting both chosen ends in their directions and, at a Curvature
//! end, with the line's curvature (none); the four continuity pairs; an arc
//! of a planar sketch on XZ whose curvature a Curvature end takes; the
//! curve following a moved line and an edited choice; the design file
//! keeping it; the plain messages for ends that meet and a deleted curve;
//! the curve as a Pipe's path; the `sketch_curve_ends` query.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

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

/// The message a person reads of a failed feature, and the agents' text.
fn failure(doc: &Document<MockKernel>, feature: &str) -> (String, String) {
    match status(doc, feature) {
        FeatureStatus::Failed(error) => (error.message.clone(), error.agent_text().to_owned()),
        other => panic!("expected a failure, got {other:?}"),
    }
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
}

/// A 3D sketch on XY with one line, c3, from `a` to `b`.
fn line_sketch(a: [f64; 3], b: [f64; 3]) -> Value {
    json!({"type": "spatial_sketch", "support": "xy",
           "points": [{"id": "p1", "at": a}, {"id": "p2", "at": b}],
           "curves": [{"id": "c3", "type": "line", "start": "p1", "end": "p2"}]})
}

fn blend(first: (&str, &str, &str), second: (&str, &str, &str)) -> Value {
    let end = |(sketch, end, continuity): (&str, &str, &str)| json!({"curve": {"sketch": sketch, "curve": "c3"}, "end": end, "continuity": continuity});
    json!({"type": "blend_curve", "first": end(first), "second": end(second)})
}

/// 3DSketch1 (F1): a line along X from the origin to (10, 0, 0);
/// 3DSketch2 (F2): a line along Y at x = 30, z = 20 from (30, 10, 20) to
/// (30, 20, 20), skew to the first. BlendCurve1 (F3) from the first's end
/// to the second's start with these continuities.
fn skew_lines(first: &str, second: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    assert_eq!(add(&mut doc, line_sketch([0.0; 3], [10.0, 0.0, 0.0])), "F1");
    assert_eq!(
        add(
            &mut doc,
            line_sketch([30.0, 10.0, 20.0], [30.0, 20.0, 20.0])
        ),
        "F2"
    );
    let curve = add(
        &mut doc,
        blend(("F1", "end", first), ("F2", "start", second)),
    );
    assert_eq!(curve, "F3");
    assert_eq!(status(&doc, "F3"), FeatureStatus::Ok);
    doc
}

/// The curve's Bézier poles (one span, clamped).
fn poles(doc: &Document<MockKernel>, feature: &str) -> Vec<[f64; 3]> {
    let curve = doc.feature_curve(uid(feature)).expect("a curve");
    assert_eq!(curve.len(), 1, "one piece");
    assert_eq!(curve[0].name, format!("{feature}:curve1"));
    match &curve[0].curve {
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => {
            assert_eq!(poles.len(), *degree as usize + 1, "one Bézier span");
            assert!(weights.is_empty());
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

fn close(a: [f64; 3], b: [f64; 3], tolerance: f64) -> bool {
    let d = sub(a, b);
    dot(d, d).sqrt() <= tolerance
}

/// A Bézier span's end: its point, its unit direction of travel (from
/// the start into the span, at the end on out of it) and its curvature
/// vector.
fn bezier_end(poles: &[[f64; 3]], at_end: bool) -> ([f64; 3], [f64; 3], [f64; 3]) {
    let n = poles.len() - 1;
    let (p0, p1, p2) = if at_end {
        (poles[n], poles[n - 1], poles[n - 2])
    } else {
        (poles[0], poles[1], poles[2])
    };
    let degree = n as f64;
    // Run out of the span from that end; the curvature vector is the same
    // either way.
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
fn two_skew_lines_of_3d_sketches_are_joined_curvature_continuous() {
    let doc = skew_lines("curvature", "curvature");
    let poles = poles(&doc, "F3");
    assert_eq!(poles.len(), 6, "degree 5");
    let (at, travel, curvature) = bezier_end(&poles, false);
    assert!(close(at, [10.0, 0.0, 0.0], 1e-6), "{at:?}");
    // It leaves the first line on along it, +X.
    assert!(close(travel, [1.0, 0.0, 0.0], 1e-6), "{travel:?}");
    assert!(close(curvature, [0.0; 3], 1e-6), "a line's: {curvature:?}");
    let (at, travel, curvature) = bezier_end(&poles, true);
    assert!(close(at, [30.0, 10.0, 20.0], 1e-6), "{at:?}");
    // It arrives running on into the second line, +Y.
    assert!(close(travel, [0.0, 1.0, 0.0], 1e-6), "{travel:?}");
    assert!(close(curvature, [0.0; 3], 1e-6), "{curvature:?}");
    // In model space between the two: it rises from z = 0 to z = 20.
    assert!(poles.iter().all(|p| (-1e-6..=20.0 + 1e-6).contains(&p[2])));
}

#[test]
fn every_pair_of_continuities_meets_the_ends_in_their_directions() {
    for (first, second, count) in [
        ("tangent", "tangent", 4),
        ("tangent", "curvature", 6),
        ("curvature", "tangent", 6),
        ("curvature", "curvature", 6),
    ] {
        let doc = skew_lines(first, second);
        let poles = poles(&doc, "F3");
        assert_eq!(poles.len(), count, "{first} {second}");
        // It leaves the first line on along it, +X, and arrives running on
        // into the second line, +Y; at a Curvature end it takes the line's
        // curvature, none.
        let (at, travel, curvature) = bezier_end(&poles, false);
        assert!(close(at, [10.0, 0.0, 0.0], 1e-6), "{first} {second}");
        assert!(close(travel, [1.0, 0.0, 0.0], 1e-6), "{first} {second}");
        if first == "curvature" {
            assert!(close(curvature, [0.0; 3], 1e-6), "{second}: {curvature:?}");
        }
        let (at, travel, curvature) = bezier_end(&poles, true);
        assert!(close(at, [30.0, 10.0, 20.0], 1e-6), "{first} {second}");
        assert!(close(travel, [0.0, 1.0, 0.0], 1e-6), "{first} {second}");
        if second == "curvature" {
            assert!(close(curvature, [0.0; 3], 1e-6), "{first}: {curvature:?}");
        }
        // In model space between the two: it rises from z = 0 to z = 20.
        if (first, second) == ("curvature", "curvature") {
            assert!(
                poles.iter().all(|p| (-1e-6..=20.0 + 1e-6).contains(&p[2])),
                "{poles:?}"
            );
        }
    }
}

/// Sketch1 (F1) on XZ: an arc of radius 20 about the origin from (20, 0)
/// to (0, 20) in the sketch, a fixed centre.
fn arc_sketch(doc: &mut Document<MockKernel>) -> String {
    command(doc, json!({"cmd": "sketch.create", "plane": "xz"}));
    let centre = command(
        doc,
        json!({"cmd": "sketch.add_point", "sketch": "F1", "at": [0, 0], "fixed": true}),
    );
    let centre = centre["entities"][0].as_str().unwrap().to_owned();
    let arc = command(
        doc,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "center", "center": centre,
               "start": [20, 0], "end": [0, 20]}),
    );
    arc["made"][0].as_str().unwrap().to_owned()
}

#[test]
fn a_curvature_end_on_an_arc_of_a_planar_sketch_takes_its_curvature() {
    let mut doc = Document::new(MockKernel::default());
    let arc = arc_sketch(&mut doc);
    // The arc's end in the model, and where its centre is.
    let ends = query(
        &doc,
        json!({"query": "sketch_curve_ends", "curve": {"sketch": "F1", "curve": arc}}),
    );
    let start: [f64; 3] = serde_json::from_value(ends["start"].clone()).unwrap();
    let end: [f64; 3] = serde_json::from_value(ends["end"].clone()).unwrap();
    for at in [start, end] {
        assert!((dot(at, at).sqrt() - 20.0).abs() < 1e-6, "{at:?}");
        assert!(at[1].abs() < 1e-6, "on XZ: {at:?}");
    }
    assert_eq!(
        add(
            &mut doc,
            line_sketch([40.0, 30.0, 40.0], [40.0, 30.0, 60.0])
        ),
        "F2"
    );
    let def = json!({"type": "blend_curve",
        "first": {"curve": {"sketch": "F1", "curve": arc}, "end": "end", "continuity": "curvature"},
        "second": {"curve": {"sketch": "F2", "curve": "c3"}, "end": "start", "continuity": "tangent"}});
    assert_eq!(add(&mut doc, def), "F3");
    assert_eq!(status(&doc, "F3"), FeatureStatus::Ok);
    let poles = poles(&doc, "F3");
    let (at, travel, curvature) = bezier_end(&poles, false);
    assert!(close(at, end, 1e-6), "{at:?} {end:?}");
    // On round the arc, at right angles to the radius, in XZ.
    assert!(
        dot(travel, end).abs() < 1e-6 && travel[1].abs() < 1e-6,
        "{travel:?}"
    );
    // Its curvature: towards the centre, 1 / 20.
    assert!(
        close(curvature, scale(end, -1.0 / 400.0), 1e-6),
        "{curvature:?}"
    );
    let (at, travel, _) = bezier_end(&poles, true);
    assert!(close(at, [40.0, 30.0, 40.0], 1e-6), "{at:?}");
    assert!(close(travel, [0.0, 0.0, 1.0], 1e-6), "{travel:?}");
}

#[test]
fn the_curve_follows_a_moved_line_and_an_edited_choice_and_is_kept() {
    let mut doc = skew_lines("curvature", "curvature");
    // The second line lifted to z = 40.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2",
               "def": line_sketch([30.0, 10.0, 40.0], [30.0, 20.0, 40.0])}),
    );
    assert_eq!(status(&doc, "F3"), FeatureStatus::Ok);
    let moved = poles(&doc, "F3");
    let (at, travel, _) = bezier_end(&moved, true);
    assert!(close(at, [30.0, 10.0, 40.0], 1e-6), "{at:?}");
    assert!(close(travel, [0.0, 1.0, 0.0], 1e-6), "{travel:?}");
    // Both ends Tangent now: degree 3.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F3",
               "def": blend(("F1", "end", "tangent"), ("F2", "start", "tangent"))}),
    );
    assert_eq!(poles(&doc, "F3").len(), 4);
    // The other end of the first line: it leaves it at the origin, -X.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F3",
               "def": blend(("F1", "start", "tangent"), ("F2", "start", "curvature"))}),
    );
    let other = poles(&doc, "F3");
    let (at, travel, _) = bezier_end(&other, false);
    assert!(close(at, [0.0; 3], 1e-6) && close(travel, [-1.0, 0.0, 0.0], 1e-6));
    // The design file keeps both picks and both choices.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    assert_eq!(status(&loaded, "F3"), FeatureStatus::Ok);
    assert_eq!(poles(&loaded, "F3"), other);
    let feature = query(&loaded, json!({"query": "feature", "uid": "F3"}));
    let def = &feature["def"];
    assert_eq!(def["first"]["end"], "start", "{feature}");
    assert_eq!(def["first"]["continuity"], "tangent", "{feature}");
    assert_eq!(def["second"]["continuity"], "curvature", "{feature}");
    assert_eq!(
        def["second"]["curve"],
        json!({"sketch": "F2", "curve": "c3"})
    );
}

#[test]
fn ends_that_meet_and_a_deleted_curve_fail_the_curve_in_plain_words() {
    // The second line starts where the first ends.
    let mut doc = Document::new(MockKernel::default());
    add(&mut doc, line_sketch([0.0; 3], [10.0, 0.0, 0.0]));
    add(&mut doc, line_sketch([10.0, 0.0, 0.0], [10.0, 10.0, 5.0]));
    add(
        &mut doc,
        blend(("F1", "end", "tangent"), ("F2", "start", "curvature")),
    );
    let (said, agents) = failure(&doc, "F3");
    assert_eq!(
        said,
        "the ends already meet: Blend Curve joins ends with a gap between them"
    );
    assert!(agents.contains("mm apart"), "{agents}");
    // Apart again, then the second sketch's line deleted.
    let mut doc = skew_lines("tangent", "tangent");
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2",
               "def": {"type": "spatial_sketch", "support": "xy",
                       "points": [{"id": "p1", "at": [30, 10, 20]}]}}),
    );
    let (said, agents) = failure(&doc, "F3");
    assert_eq!(
        said,
        "the curve of the blend's second end is no longer in its sketch: pick the end again"
    );
    for id in ["F2", "c3", "3DSketch"] {
        assert!(!said.contains(id), "{said}");
    }
    assert!(agents.contains("c3"), "the agents read which: {agents}");
}

#[test]
fn one_end_twice_and_other_references_are_refused() {
    let mut doc = skew_lines("tangent", "tangent");
    let refused = doc
        .command(
            &json!({"cmd": "add_feature",
                    "def": blend(("F1", "end", "tangent"), ("F1", "end", "curvature"))})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("both picks are at the same end of the curve"),
        "{refused}"
    );
    let refused = doc
        .command(
            &json!({"cmd": "add_feature", "def": {"type": "blend_curve",
                "first": {"curve": {"sketch": "F1", "curves": ["c3", "c3"]}},
                "second": {"curve": {"sketch": "F2", "curve": "c3"}}}})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("a blend curve joins ends of sketch curves"),
        "{refused}"
    );
    // One curve's two ends are two ends: a gap closed across a line.
    let across = add(
        &mut doc,
        blend(("F1", "start", "tangent"), ("F1", "end", "tangent")),
    );
    assert_eq!(status(&doc, &across), FeatureStatus::Ok);
}

#[test]
fn the_curve_is_a_path() {
    let mut doc = skew_lines("curvature", "tangent");
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": "F3"}, "size": 2, "operation": "new_body"}),
    );
    assert_eq!(status(&doc, &pipe), FeatureStatus::Ok);
    let curves = query(&doc, json!({"query": "feature_curves"}));
    assert!(
        curves
            .as_array()
            .is_some_and(|c| c.iter().any(|c| c["name"] == "BlendCurve1")),
        "{curves}"
    );
}
