// SPDX-License-Identifier: MIT
//! Blend Curve from the ends of curve features (mitcad#4332, MitCad Cloud
//! report #1644) with the mock kernel: a spring's pigtail, an arc of a sketch
//! on XY, joined from its end to a Helix Curve's start, Tangent and
//! Curvature, the blend meeting the helix's start in its direction and its
//! curvature and following the helix when its pitch and its radius change; a
//! Helix Curve with Growth (several pieces) from its first piece's start and
//! to its last piece's end, also as the `sketch_curve_ends` query gives them;
//! the design file keeping the end.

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

fn ok(doc: &Document<MockKernel>, feature: &str) {
    let now = status(doc, feature);
    assert_eq!(now, FeatureStatus::Ok, "{feature}: {now:?}");
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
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

fn unit(a: [f64; 3]) -> [f64; 3] {
    scale(a, 1.0 / dot(a, a).sqrt())
}

fn close(a: [f64; 3], b: [f64; 3], tolerance: f64) -> bool {
    let d = sub(a, b);
    dot(d, d).sqrt() <= tolerance
}

/// The blend's Bézier poles (one span, clamped).
fn poles(doc: &Document<MockKernel>, feature: &str) -> Vec<[f64; 3]> {
    let curve = doc.feature_curve(uid(feature)).expect("a curve");
    assert_eq!(curve.len(), 1, "one piece");
    match &curve[0].curve {
        Curve3::BSpline { degree, poles, .. } => {
            assert_eq!(poles.len(), *degree as usize + 1, "one Bézier span");
            poles.clone()
        }
        other => panic!("a B-spline, not {other:?}"),
    }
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

/// Sketch1 (F1) on XY: the pigtail, an arc of radius 30 about the origin
/// from (30, 0) to (0, 30), a fixed centre; the arc's id and its ends in
/// the model.
fn pigtail(doc: &mut Document<MockKernel>) -> (String, [f64; 3], [f64; 3]) {
    command(doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let centre = command(
        doc,
        json!({"cmd": "sketch.add_point", "sketch": "F1", "at": [0, 0], "fixed": true}),
    );
    let centre = centre["entities"][0].as_str().unwrap().to_owned();
    let arc = command(
        doc,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "center", "center": centre,
               "start": [30, 0], "end": [0, 30]}),
    );
    let arc = arc["made"][0].as_str().unwrap().to_owned();
    let ends = query(
        doc,
        json!({"query": "sketch_curve_ends", "curve": {"sketch": "F1", "curve": arc}}),
    );
    let start: [f64; 3] = serde_json::from_value(ends["start"].clone()).unwrap();
    let end: [f64; 3] = serde_json::from_value(ends["end"].clone()).unwrap();
    (arc, start, end)
}

/// The main coils: a Helix Curve about Z of this radius and pitch, four
/// turns from 120 degrees round, as the reporter's.
fn coils(radius: f64, pitch: f64) -> Value {
    json!({"type": "helix_curve", "axis": "z", "radius": radius, "pitch": pitch,
           "revolutions": 4, "start_angle": "120 deg"})
}

/// Where a helix of [`coils`] starts, its direction of travel there and its
/// curvature vector (towards the axis, r / (r² + c²) with c the rise per
/// radian).
fn helix_start(radius: f64, pitch: f64) -> ([f64; 3], [f64; 3], [f64; 3]) {
    let angle = 120f64.to_radians();
    let out = [angle.cos(), angle.sin(), 0.0];
    let round = [-angle.sin(), angle.cos(), 0.0];
    let rise = pitch / std::f64::consts::TAU;
    let travel = unit([radius * round[0], radius * round[1], rise]);
    let curvature = scale(out, -radius / (radius * radius + rise * rise));
    (scale(out, radius), travel, curvature)
}

fn blend_def(arc: &str, helix: Value, end: &str, continuity: &str) -> Value {
    json!({"type": "blend_curve",
        "first": {"curve": {"sketch": "F1", "curve": arc}, "end": "end", "continuity": continuity},
        "second": {"curve": helix, "end": end, "continuity": continuity}})
}

/// The blend's start on the arc's end, on round the arc (across the
/// radius, in XY), and its end on `at`, travelling into the helix along
/// `travel`.
fn assert_joins(
    doc: &Document<MockKernel>,
    blend: &str,
    arc_end: [f64; 3],
    at: [f64; 3],
    travel: [f64; 3],
) {
    let span = poles(doc, blend);
    let (start, leaving, _) = bezier_end(&span, false);
    assert!(close(start, arc_end, 1e-6), "{start:?} {arc_end:?}");
    assert!(
        dot(leaving, arc_end).abs() < 1e-6 && leaving[2].abs() < 1e-6,
        "{leaving:?}"
    );
    let (end, arriving, _) = bezier_end(&span, true);
    assert!(close(end, at, 1e-6), "{end:?} {at:?}");
    assert!(close(arriving, travel, 1e-6), "{arriving:?} {travel:?}");
}

#[test]
fn a_blend_joins_a_sketch_arcs_end_to_a_helix_curves_start_and_follows_the_helix() {
    for continuity in ["tangent", "curvature"] {
        let mut doc = Document::new(MockKernel::default());
        let (arc, _, arc_end) = pigtail(&mut doc);
        let helix = add(&mut doc, coils(50.0, 25.0));
        ok(&doc, &helix);
        let blend = add(
            &mut doc,
            blend_def(&arc, json!({"feature": helix}), "start", continuity),
        );
        ok(&doc, &blend);
        let (at, travel, curvature) = helix_start(50.0, 25.0);
        assert_joins(&doc, &blend, arc_end, at, travel);
        let span = poles(&doc, &blend);
        assert_eq!(
            span.len(),
            if continuity == "tangent" { 4 } else { 6 },
            "{continuity}"
        );
        if continuity == "curvature" {
            // The helix's own curvature where they meet, and the arc's,
            // towards its centre, 1 / 30.
            let (_, _, bent) = bezier_end(&span, true);
            assert!(close(bent, curvature, 1e-6), "{bent:?} {curvature:?}");
            let (_, _, bent) = bezier_end(&span, false);
            assert!(close(bent, scale(arc_end, -1.0 / 900.0), 1e-6), "{bent:?}");
        }
        // The blend refers to the helix: a steeper pitch turns its end, a
        // wider radius moves it.
        command(
            &mut doc,
            json!({"cmd": "edit_feature", "uid": helix, "def": coils(50.0, 40.0)}),
        );
        ok(&doc, &blend);
        let (at, travel, _) = helix_start(50.0, 40.0);
        assert_joins(&doc, &blend, arc_end, at, travel);
        command(
            &mut doc,
            json!({"cmd": "edit_feature", "uid": helix, "def": coils(60.0, 40.0)}),
        );
        ok(&doc, &blend);
        let (at, travel, _) = helix_start(60.0, 40.0);
        assert_joins(&doc, &blend, arc_end, at, travel);
        // The design file keeps the end as it was given.
        let saved = doc.to_json();
        let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
        assert_eq!(loaded.to_json(), saved);
        loaded.recompute();
        ok(&loaded, &blend);
        assert_eq!(poles(&loaded, &blend), poles(&doc, &blend));
        let feature = query(&loaded, json!({"query": "feature", "uid": blend}));
        assert_eq!(
            feature["def"]["second"]["curve"],
            json!({"feature": helix}),
            "{feature}"
        );
    }
}

#[test]
fn a_growing_helix_is_joined_at_its_first_pieces_start_and_its_last_pieces_end() {
    let mut doc = Document::new(MockKernel::default());
    let (arc, _, arc_end) = pigtail(&mut doc);
    // Four turns from radius 50 growing 5 per turn: the mock kernel's
    // straight pieces, many of them.
    let helix = add(
        &mut doc,
        json!({"type": "helix_curve", "axis": "z", "radius": 50, "pitch": 25,
               "revolutions": 4, "start_angle": "120 deg", "growth": 5}),
    );
    ok(&doc, &helix);
    let pieces = doc.feature_curve(uid(&helix)).expect("a curve");
    assert!(pieces.len() > 1, "{}", pieces.len());
    let line = |piece: &Curve3| match piece {
        Curve3::Line { start, end } => (*start, *end),
        other => panic!("the mock makes lines, not {other:?}"),
    };
    let first = line(&pieces[0].curve);
    let last = line(&pieces[pieces.len() - 1].curve);
    let angle = 120f64.to_radians();
    assert!(close(
        first.0,
        [50.0 * angle.cos(), 50.0 * angle.sin(), 0.0],
        1e-6
    ));
    assert!(close(
        last.1,
        [70.0 * angle.cos(), 70.0 * angle.sin(), 100.0],
        1e-6
    ));
    // Its ends as the panel asks for them: the whole curve's.
    let ends = query(
        &doc,
        json!({"query": "sketch_curve_ends", "curve": {"feature": helix}}),
    );
    let start: [f64; 3] = serde_json::from_value(ends["start"].clone()).unwrap();
    let end: [f64; 3] = serde_json::from_value(ends["end"].clone()).unwrap();
    assert!(close(start, first.0, 1e-6), "{start:?}");
    assert!(close(end, last.1, 1e-6), "{end:?}");
    // To its start, arriving along the first piece.
    let blend = add(
        &mut doc,
        blend_def(&arc, json!({"feature": helix}), "start", "tangent"),
    );
    ok(&doc, &blend);
    assert_joins(&doc, &blend, arc_end, first.0, unit(sub(first.1, first.0)));
    // To its end, arriving back along the last piece.
    let to_end = add(
        &mut doc,
        blend_def(&arc, json!({"feature": helix}), "end", "tangent"),
    );
    ok(&doc, &to_end);
    assert_joins(&doc, &to_end, arc_end, last.1, unit(sub(last.0, last.1)));
}
