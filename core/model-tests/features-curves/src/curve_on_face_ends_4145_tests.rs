// SPDX-License-Identifier: MIT
//! Curve on Face edited like a spline and held at its ends (mitcad#4145,
//! GitHub mitcad/Mitcad#1380) with the mock kernel: a dragged point and an
//! inserted one reach the kernel in their order; an end held Coincident at
//! a 3D sketch's point or a line's end, Tangent to the line (also flipped)
//! and Curvature to another Curve on Face reaches the kernel with the place,
//! the direction and the curvature it meets, and follows the line when the
//! line moves; the nearer end of a curve is taken unless one is named; the
//! ends are kept through save and reopen, and a curve without held ends is
//! saved and made as before. Refusals of a definition that does not fit its
//! condition, and of a held point off the face or a direction square to it
//! (the mock's stand-ins of the real kernel's), in words. The geometry (the
//! tangents within 0.01 degrees, the curvature within 1 %) is checked with
//! OCCT by `geometry/tests/test_curve_on_face.cpp` (`geometry.curve_on_face`).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::FeatureUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::TopoName;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The refusal of a command.
fn refused(doc: &mut Document<MockKernel>, value: Value) -> String {
    match doc.command(&value.to_string()) {
        Ok(result) => panic!("{value} was not refused: {result}"),
        Err(error) => error.to_string(),
    }
}

fn uid(name: &str) -> FeatureUid {
    name.parse().unwrap()
}

fn status(doc: &Document<MockKernel>, feature: &str) -> FeatureStatus {
    doc.status(uid(feature)).cloned().expect("recomputed")
}

/// The message a person reads of a failed feature.
fn message(doc: &Document<MockKernel>, feature: &str) -> String {
    match status(doc, feature) {
        FeatureStatus::Failed(error) => error.message.clone(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
}

fn specs(doc: &Document<MockKernel>, prefix: &str) -> Vec<String> {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with(prefix))
        .cloned()
        .collect()
}

/// The block's top face.
fn top() -> String {
    "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})"
        .parse::<TopoName>()
        .unwrap()
        .to_string()
}

fn on_top() -> Value {
    json!({"body": "F2.b0", "face": top()})
}

/// Sketch1 (F1), a 60 x 40 block 20 high (Extrude1, F2, body F2.b0) and
/// 3DSketch1 (F3) with a line c3 on the top from (5, 5, 20) to
/// (15, 5, 20) through its points p1 and p2.
fn block_and_line() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60,
               "height": 40}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    assert_eq!(
        add(&mut doc, line([5.0, 5.0, 20.0], [15.0, 5.0, 20.0])),
        "F3"
    );
    doc
}

/// A 3D sketch on XY with one line, c3, from `a` (p1) to `b` (p2).
fn line(a: [f64; 3], b: [f64; 3]) -> Value {
    json!({"type": "spatial_sketch", "support": "xy",
           "points": [{"id": "p1", "at": a}, {"id": "p2", "at": b}],
           "curves": [{"id": "c3", "type": "line", "start": "p1", "end": "p2"}]})
}

/// The 3D sketch's line as a curve an end meets.
fn the_line() -> Value {
    json!({"spatial_sketch": "F3", "curves": ["c3"]})
}

fn curve_on_top(points: Value, start: Option<Value>, end: Option<Value>) -> Value {
    let mut def = json!({"type": "curve_on_face", "face": on_top(), "points": points});
    if let Some(start) = start {
        def["start"] = start;
    }
    if let Some(end) = end {
        def["end"] = end;
    }
    def
}

#[test]
fn dragged_and_inserted_points_reach_the_kernel_in_their_order() {
    let mut doc = block_and_line();
    let curve = add(
        &mut doc,
        curve_on_top(
            json!([[20, 10, 20], [30, 20, 20], [50, 30, 20]]),
            None,
            None,
        ),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    // The middle point dragged along the top, then one inserted between
    // the first two: one edit each, as the panel's OK sends them.
    for (points, listed) in [
        (
            json!([[20, 10, 20], [35, 15, 20], [50, 30, 20]]),
            "20,10,20;35,15,20;50,30,20",
        ),
        (
            json!([[20, 10, 20], [25, 12, 20], [35, 15, 20], [50, 30, 20]]),
            "20,10,20;25,12,20;35,15,20;50,30,20",
        ),
    ] {
        command(
            &mut doc,
            json!({"cmd": "edit_feature", "uid": curve, "def": curve_on_top(points, None, None)}),
        );
        assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
        let called = specs(&doc, "curve_on_face ");
        let count = listed.split(';').count();
        assert_eq!(
            called.last(),
            Some(&format!(
                "curve_on_face {} through {count} points: {listed}",
                top()
            )),
            "{called:?}"
        );
    }
    // A free curve goes on taking the kernel's curve without held ends.
    assert!(specs(&doc, "curve_on_face_with_ends ").is_empty());
}

#[test]
fn ends_held_at_a_line_follow_it_and_take_its_nearer_end() {
    let mut doc = block_and_line();
    // Tangent at the start: the line's end at (15, 5, 20) is nearer the
    // first point than its start, and the curve goes on along +X.
    let curve = add(
        &mut doc,
        curve_on_top(
            json!([[20, 10, 20], [40, 30, 20]]),
            Some(json!({"condition": "tangent", "curve": the_line()})),
            None,
        ),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok, "{curve}");
    let held = |doc: &Document<MockKernel>| specs(doc, "curve_on_face_with_ends ").pop();
    assert_eq!(
        held(&doc),
        Some(format!(
            "curve_on_face_with_ends {} through 2 points: 15,5,20;40,30,20; start tangent \
             1,0,0; end free",
            top()
        ))
    );
    // The line moved: the curve follows it.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F3", "def": line([5.0, 5.0, 20.0], [10.0, 15.0, 20.0])}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let followed = held(&doc).expect("held again");
    assert!(
        followed.contains("through 2 points: 10,15,20;40,30,20; start tangent "),
        "{followed}"
    );
    // The line back, its start named and the direction flipped: from
    // (5, 5, 20), where going on from the line is -X, flipped to +X.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F3", "def": line([5.0, 5.0, 20.0], [15.0, 5.0, 20.0])}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": curve, "def": curve_on_top(
            json!([[20, 10, 20], [40, 30, 20]]),
            Some(json!({"condition": "tangent", "curve": the_line(), "end": "start", "flip": true})),
            None)}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    assert_eq!(
        held(&doc),
        Some(format!(
            "curve_on_face_with_ends {} through 2 points: 5,5,20;40,30,20; start tangent \
             1,0,0; end free",
            top()
        ))
    );
    // Held at its end, Coincident at the line's nearer end: the curve
    // arrives there, its own last point replaced.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": curve, "def": curve_on_top(
            json!([[40, 30, 20], [20, 10, 20]]),
            None,
            Some(json!({"condition": "coincident", "curve": the_line()})))}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    assert_eq!(
        held(&doc),
        Some(format!(
            "curve_on_face_with_ends {} through 2 points: 40,30,20;15,5,20; start free; end \
             point",
            top()
        ))
    );
    // Tangent at its end: arriving at the line's end, the way into it is
    // the line's direction taken back (-X).
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": curve, "def": curve_on_top(
            json!([[40, 30, 20], [20, 10, 20]]),
            None,
            Some(json!({"condition": "tangent", "curve": the_line()})))}),
    );
    assert_eq!(
        held(&doc),
        Some(format!(
            "curve_on_face_with_ends {} through 2 points: 40,30,20;15,5,20; start free; end \
             tangent -1,0,0",
            top()
        ))
    );
}

#[test]
fn ends_held_at_a_point_and_at_another_curve_on_the_face_are_kept() {
    let mut doc = block_and_line();
    let first = add(
        &mut doc,
        curve_on_top(json!([[5, 30, 20], [15, 35, 20]]), None, None),
    );
    // Curvature at the start to the first curve on the face's end, and
    // Coincident at the end with the line's point p1.
    let def = curve_on_top(
        json!([[20, 30, 20], [30, 20, 20], [40, 10, 20]]),
        Some(json!({"condition": "curvature", "curve": {"feature": first}, "end": "end"})),
        Some(json!({"condition": "coincident", "point": {"sketch": "F3", "point": "p1"}})),
    );
    let curve = add(&mut doc, def.clone());
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let called = specs(&doc, "curve_on_face_with_ends ");
    let made = called.last().expect("held").clone();
    // From the first curve's end, on along it: (2, 1, 0) / sqrt 5, and
    // without curvature (the mock's curve is a polyline).
    let lead = format!(
        "curve_on_face_with_ends {} through 3 points: 15,35,20;30,20,20;5,5,20; start curvature ",
        top()
    );
    let rest = made
        .strip_prefix(&lead)
        .and_then(|rest| rest.strip_suffix(" 0,0,0; end point"))
        .unwrap_or_else(|| panic!("{made}"));
    let way: Vec<f64> = rest.split(',').map(|v| v.parse().unwrap()).collect();
    let along = 1.0 / 5.0_f64.sqrt();
    assert!(
        (way[0] - 2.0 * along).abs() < 1e-12 && (way[1] - along).abs() < 1e-12 && way[2] == 0.0,
        "{made}"
    );
    // The definition as given, its references the curve and the sketch.
    let references = doc.feature(uid(&curve)).unwrap().def.references();
    assert!(references.features.contains(&uid(&first)));
    assert!(references.features.contains(&uid("F3")));

    // Saved and reopened: the same definition and the same call.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    assert_eq!(status(&loaded, &curve), FeatureStatus::Ok);
    assert_eq!(
        specs(&loaded, "curve_on_face_with_ends ").last(),
        Some(&made)
    );
    let feature: Value = serde_json::from_str(
        &loaded
            .query(&json!({"query": "feature", "uid": curve}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(feature["def"]["start"], def["start"], "{feature}");
    assert_eq!(feature["def"]["end"], def["end"], "{feature}");
}

#[test]
fn a_curve_without_held_ends_is_saved_as_before() {
    let mut doc = block_and_line();
    let def = curve_on_top(json!([[20, 10, 20], [40, 30, 20]]), None, None);
    let curve = add(&mut doc, def);
    let feature: Value = serde_json::from_str(
        &doc.query(&json!({"query": "feature", "uid": curve}).to_string())
            .unwrap(),
    )
    .unwrap();
    // No start or end written: a file of before mitcad#4145 reads and
    // writes the same.
    assert!(feature["def"].get("start").is_none(), "{feature}");
    assert!(feature["def"].get("end").is_none(), "{feature}");
    let saved = doc.to_json();
    assert!(!saved.contains("\"condition\""));
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    // A free end written out in full reads as the free curve.
    let explicit = curve_on_top(
        json!([[20, 10, 20], [40, 30, 20]]),
        Some(json!({"condition": "free"})),
        None,
    );
    let other = add(&mut doc, explicit);
    assert_eq!(status(&doc, &other), FeatureStatus::Ok);
    assert!(specs(&doc, "curve_on_face_with_ends ").is_empty());
}

#[test]
fn held_ends_that_do_not_fit_are_refused_in_words() {
    let mut doc = block_and_line();
    let add_def = |def: Value| json!({"cmd": "add_feature", "def": def});
    let points = json!([[20, 10, 20], [40, 30, 20]]);
    for (end, words) in [
        (
            json!({"condition": "free", "curve": the_line()}),
            "takes no curve",
        ),
        (
            json!({"condition": "coincident"}),
            "one curve's end or one point",
        ),
        (
            json!({"condition": "tangent", "point": {"sketch": "F3", "point": "p1"}}),
            "which has no direction",
        ),
        (
            json!({"condition": "coincident", "curve": the_line(), "flip": true}),
            "no direction to flip",
        ),
        (
            json!({"condition": "coincident", "point": {"sketch": "F3", "point": "p1"}, "end": "start"}),
            "only with a curve",
        ),
    ] {
        let refusal = refused(
            &mut doc,
            add_def(curve_on_top(points.clone(), Some(end.clone()), None)),
        );
        assert!(refusal.contains(words), "{end}: {refusal}");
    }

    // A held point off the face (the mock: outside the block) fails the
    // curve in words.
    let long = add(&mut doc, line([5.0, 5.0, 20.0], [70.0, 5.0, 20.0]));
    let off = add(
        &mut doc,
        curve_on_top(
            points.clone(),
            None,
            Some(json!({"condition": "coincident",
                        "curve": {"spatial_sketch": long, "curves": ["c3"]}, "end": "end"})),
        ),
    );
    assert!(
        message(&doc, &off).contains("off the face"),
        "{}",
        message(&doc, &off)
    );
    // A direction square to the face (the mock: along Z).
    let upright = add(&mut doc, line([5.0, 5.0, 0.0], [5.0, 5.0, 20.0]));
    let square = add(
        &mut doc,
        curve_on_top(
            points,
            Some(json!({"condition": "tangent",
                        "curve": {"spatial_sketch": upright, "curves": ["c3"]}})),
            None,
        ),
    );
    assert!(
        message(&doc, &square).contains("square to the face"),
        "{}",
        message(&doc, &square)
    );
}
