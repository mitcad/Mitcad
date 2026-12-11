// SPDX-License-Identifier: MIT
//! Blend Curve from open edges of surface bodies (mitcad#4096, GitHub
//! mitcad/Mitcad#1389) with the mock kernel: two one-face surfaces apart,
//! each an Extrude of an open sketch line, a blend between an open edge of
//! each, tangent (G1) and curvature (G2) continuous; the blend following
//! the surface when it changes; the design file keeping the free edge ends
//! and reopening with the same curve; a free edge that is gone and a closed
//! one failing it in plain words; the `sketch_curve_ends` query of a free
//! edge. The same on the real kernel, and Blend Surface between the two
//! surfaces: `tools/cli/tests/blend_open_edges_4096.json`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::notice::user_text_leaks;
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

fn line(start: [f64; 3], end: [f64; 3]) -> Curve3 {
    Curve3::Line { start, end }
}

/// The open edges of a surface `height` high over the line from (x, 0) to
/// (x + 20, 0): the bottom and the top along +X, the sides along +Z.
fn rim(x: f64, height: f64) -> Vec<Curve3> {
    vec![
        line([x, 0.0, 0.0], [x + 20.0, 0.0, 0.0]),
        line([x, 0.0, height], [x + 20.0, 0.0, height]),
        line([x, 0.0, 0.0], [x, 0.0, height]),
        line([x + 20.0, 0.0, 0.0], [x + 20.0, 0.0, height]),
    ]
}

/// The mock kernel's open edges of both surfaces: one list for the one
/// opening of each, of which a free edge end's point takes the edge whose
/// middle is nearest it, so on its own surface.
fn set_rims(kernel: &MockKernel, first: f64, second: f64) {
    let mut edges = rim(0.0, first);
    edges.extend(rim(40.0, second));
    kernel.free_edge_curves.borrow_mut().insert(0, edges);
}

/// A surface Extrude of a sketch line on XY from (x, 0) to (x + 20, 0),
/// `height` up.
fn surface(doc: &mut Document<MockKernel>, x: f64, height: f64) -> String {
    let sketch = command(doc, json!({"cmd": "sketch.create", "plane": "xy"}))["uid"]
        .as_str()
        .expect("a sketch")
        .to_owned();
    let made = command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": sketch, "start": [x, 0], "end": [x + 20.0, 0]}),
    );
    let line = made["made"][0].as_str().expect("a line").to_owned();
    add(
        doc,
        json!({"type": "extrude", "surface": true, "operation": "new_body",
               "curves": {"sketch": sketch, "curves": [line]},
               "extent": {"type": "distance", "distance": height}}),
    )
}

/// A surface Extrude's definition with another height.
fn extrude(doc: &Document<MockKernel>, extrude: &str, height: f64) -> Value {
    let mut def = query(doc, json!({"query": "feature", "uid": extrude}))["def"].clone();
    def["extent"] = json!({"type": "distance", "distance": height});
    def
}

/// The sketch line a surface Extrude sweeps.
fn swept_line(doc: &Document<MockKernel>, extrude: &str) -> Value {
    let def = query(doc, json!({"query": "feature", "uid": extrude}))["def"].clone();
    json!({"sketch": def["curves"]["sketch"], "curve": def["curves"]["curves"][0]})
}

/// An open edge of a surface's body: its opening (the one face's) and a
/// point on it.
fn free_edge(doc: &Document<MockKernel>, extrude: &str, at: [f64; 3]) -> Value {
    let body = format!("{extrude}.b0");
    let shape = doc.body_shape(body.parse().unwrap()).expect("a body");
    assert_eq!(shape.faces.len(), 1, "a one-face surface");
    let face = shape.faces[0].to_string();
    json!({"body": body, "free_edges": {"opening": {"faces": [face]}, "at": [at]}})
}

fn end(curve: Value, end: &str, continuity: &str) -> Value {
    json!({"curve": curve, "end": end, "continuity": continuity})
}

/// Surface1 (F2): x 0 to 20 at y = 0, z 0 to 10. Surface2 (F4): x 40 to
/// 60, the same height. BlendCurve1 (F5) from the end of Surface1's top
/// edge, (20, 0, 10), to the end of Surface2's side edge at x = 40, (40,
/// 0, 10).
fn two_surfaces(first: &str, second: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    set_rims(doc.kernel(), 10.0, 10.0);
    assert_eq!(surface(&mut doc, 0.0, 10.0), "F2");
    assert_eq!(surface(&mut doc, 40.0, 10.0), "F4");
    let def = json!({"type": "blend_curve",
        "first": end(free_edge(&doc, "F2", [10.0, 0.0, 10.0]), "end", first),
        "second": end(free_edge(&doc, "F4", [40.0, 0.0, 5.0]), "end", second)});
    assert_eq!(add(&mut doc, def), "F5");
    assert_eq!(status(&doc, "F5"), FeatureStatus::Ok);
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
    dot(d, d).sqrt() <= 1e-9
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
fn open_edges_of_two_surfaces_are_joined_tangent_and_curvature_continuous() {
    for (continuity, count) in [("tangent", 4), ("curvature", 6)] {
        let doc = two_surfaces(continuity, continuity);
        let poles = poles(&doc, "F5");
        assert_eq!(poles.len(), count, "{continuity}");
        // It leaves Surface1's top edge at its end on along it, +X.
        let (at, travel, curvature) = bezier_end(&poles, false);
        assert!(close(at, [20.0, 0.0, 10.0]), "{continuity}: {at:?}");
        assert!(close(travel, [1.0, 0.0, 0.0]), "{continuity}: {travel:?}");
        // And arrives at the end of Surface2's side edge, which runs up
        // (+Z), running on down into it.
        let (end, arrival, end_curvature) = bezier_end(&poles, true);
        assert!(close(end, [40.0, 0.0, 10.0]), "{continuity}: {end:?}");
        assert!(
            close(arrival, [0.0, 0.0, -1.0]),
            "{continuity}: {arrival:?}"
        );
        if continuity == "curvature" {
            // A straight edge's curvature: none.
            assert!(close(curvature, [0.0; 3]), "{curvature:?}");
            assert!(close(end_curvature, [0.0; 3]), "{end_curvature:?}");
        }
    }
}

#[test]
fn the_blend_follows_the_surface_and_reopens_with_the_same_curve() {
    let mut doc = two_surfaces("curvature", "tangent");
    // Surface2 15 high: its side edge at x = 40 now ends at (40, 0, 15),
    // the end's point still nearest it.
    set_rims(doc.kernel(), 10.0, 15.0);
    let higher = extrude(&doc, "F4", 15.0);
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F4", "def": higher}),
    );
    assert_eq!(status(&doc, "F5"), FeatureStatus::Ok);
    let moved = poles(&doc, "F5");
    let (at, travel, _) = bezier_end(&moved, true);
    assert!(close(at, [40.0, 0.0, 15.0]), "{at:?}");
    assert!(close(travel, [0.0, 0.0, -1.0]), "{travel:?}");
    let (at, travel, _) = bezier_end(&moved, false);
    assert!(close(at, [20.0, 0.0, 10.0]), "{at:?}");
    assert!(close(travel, [1.0, 0.0, 0.0]), "{travel:?}");
    // The design file keeps both free edge ends, their ends and choices,
    // and the reopened design makes the same curve.
    let saved = doc.to_json();
    let kernel = MockKernel::default();
    set_rims(&kernel, 10.0, 15.0);
    let mut loaded = Document::from_json(&saved, kernel).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    assert_eq!(status(&loaded, "F5"), FeatureStatus::Ok);
    assert_eq!(poles(&loaded, "F5"), moved);
    let feature = query(&loaded, json!({"query": "feature", "uid": "F5"}));
    let def = &feature["def"];
    assert_eq!(
        def["first"],
        end(
            free_edge(&loaded, "F2", [10.0, 0.0, 10.0]),
            "end",
            "curvature"
        ),
        "{feature}"
    );
    assert_eq!(
        def["second"],
        end(free_edge(&loaded, "F4", [40.0, 0.0, 5.0]), "end", "tangent"),
        "{feature}"
    );
    assert!(def.get("links").is_none(), "no links: {feature}");
}

#[test]
fn a_free_edge_that_is_gone_or_closed_fails_the_blend_in_plain_words() {
    let mut doc = two_surfaces("tangent", "tangent");
    // The surfaces' open edges gone (the mock kernel gives none).
    doc.kernel().free_edge_curves.borrow_mut().clear();
    let higher = extrude(&doc, "F2", 12.0);
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": higher}),
    );
    let (said, agents) = failure(&doc, "F5");
    assert_eq!(
        said,
        "the open edge of the blend's first end is no longer on its surface: pick the end again"
    );
    assert!(user_text_leaks(&said).is_none(), "{said}");
    for id in ["F2", "b0", "Extrude", "10"] {
        assert!(!said.contains(id), "{said}");
    }
    assert!(agents.contains("F2.b0"), "the agents read which: {agents}");
    // An opening without a point whose only edge is closed (a whole
    // circle): no end to blend from.
    doc.kernel().free_edge_curves.borrow_mut().insert(
        0,
        vec![Curve3::Conic {
            center: [10.0, 0.0, 5.0],
            normal: [0.0, 1.0, 0.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 5.0,
            minor: 5.0,
            start: 0.0,
            end: std::f64::consts::TAU,
            closed: true,
        }],
    );
    let mut whole = free_edge(&doc, "F2", [10.0, 0.0, 10.0]);
    whole["free_edges"]
        .as_object_mut()
        .unwrap()
        .remove("at")
        .expect("a point");
    let line = swept_line(&doc, "F4");
    let closed = add(
        &mut doc,
        json!({"type": "blend_curve", "first": end(whole, "end", "tangent"),
               "second": {"curve": line, "end": "start"}}),
    );
    let (said, _) = failure(&doc, &closed);
    assert_eq!(
        said,
        "a closed curve has no end to blend from: pick an open curve"
    );
}

#[test]
fn the_ends_query_takes_a_free_edge() {
    let doc = two_surfaces("tangent", "tangent");
    let ends = query(
        &doc,
        json!({"query": "sketch_curve_ends",
               "curve": free_edge(&doc, "F2", [10.0, 0.0, 10.0])}),
    );
    assert_eq!(
        ends,
        json!({"start": [0.0, 0.0, 10.0], "end": [20.0, 0.0, 10.0]})
    );
    let ends = query(
        &doc,
        json!({"query": "sketch_curve_ends",
               "curve": free_edge(&doc, "F4", [40.0, 0.0, 5.0])}),
    );
    assert_eq!(
        ends,
        json!({"start": [40.0, 0.0, 0.0], "end": [40.0, 0.0, 10.0]})
    );
}
