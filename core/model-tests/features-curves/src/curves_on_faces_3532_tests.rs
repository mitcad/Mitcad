// SPDX-License-Identifier: MIT
//! Curve on Face, Offset Curve and an Intersection Curve of a plane and a
//! body (mitcad#3532, GitHub mitcad/Mitcad#1166) with the mock kernel: a
//! curve through points on a face is the kernel's curve on that face, a
//! path for a Pipe and a Surface Sweep, edited to other points and kept
//! through save and reopen; its definition's refusals and a curve that
//! leaves the face reported in words; an offset along a face either way,
//! following its distance and its side, kept through save and reopen, one
//! that runs off the face reported; a construction plane's section of the
//! block as one curve that follows the plane, two planes refused. The
//! geometry is checked with OCCT by `geometry/tests/test_curve_on_face.cpp`
//! (`geometry.curve_on_face`) and `tools/cli/tests/surface_curves_3532.json`
//! (`cli.surface_curves_3532`).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::TopoName;
use mitcad_model::transform::Transform;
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

fn error(doc: &Document<MockKernel>, feature: &str) -> String {
    match status(doc, feature) {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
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

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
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

/// Sketch1 (F1) and a 60 x 40 block 20 high (Extrude1, F2, body F2.b0,
/// its height the parameter d3).
fn block() -> Document<MockKernel> {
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
    doc
}

/// The poles of a B-spline of degree 1 (the mock's curve on a face).
fn polyline(curve: &Curve3) -> Vec<[f64; 3]> {
    let Curve3::BSpline { degree, poles, .. } = curve else {
        panic!("not a B-spline: {curve:?}");
    };
    assert_eq!(*degree, 1);
    poles.clone()
}

fn line_ends(curve: &Curve3) -> ([f64; 3], [f64; 3]) {
    let Curve3::Line { start, end } = curve else {
        panic!("not a line: {curve:?}");
    };
    (*start, *end)
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= 1e-6)
}

/// The mock's curve on a face goes through `points`, in their order.
#[track_caller]
fn assert_polyline(curve: &Curve3, points: &[[f64; 3]]) {
    let made = polyline(curve);
    assert_eq!(made.len(), points.len(), "{made:?}, expected {points:?}");
    assert!(
        made.iter().zip(points).all(|(a, b)| near(*a, *b)),
        "{made:?}, expected {points:?}"
    );
}

/// A new sketch on XY with a circle of diameter 2 at the origin, for a
/// Surface Sweep's profile curves.
fn circle_sketch(doc: &mut Document<MockKernel>) -> String {
    let sketch = command(doc, json!({"cmd": "sketch.create"}))["uid"]
        .as_str()
        .expect("a sketch")
        .to_owned();
    command(
        doc,
        json!({"cmd": "sketch.add_circle", "sketch": sketch, "center": [0, 0], "diameter": 2}),
    );
    sketch
}

#[test]
fn a_curve_on_a_face_runs_through_its_points_and_is_a_path() {
    let mut doc = block();
    let points = json!([[5, 5, 20], [30, 20, 20], [55, 35, 20]]);
    let curve = add(
        &mut doc,
        json!({"type": "curve_on_face", "face": on_top(), "points": points}),
    );
    assert_eq!(curve, "F3");
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let called = specs(&doc, "curve_on_face ");
    assert_eq!(
        called.last(),
        Some(&format!(
            "curve_on_face {} through 3 points: 5,5,20;30,20,20;55,35,20",
            top()
        )),
        "{called:?}"
    );
    let made = doc.feature_curve(uid(&curve)).expect("a curve");
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].name, "F3:curve1");
    assert_eq!(
        polyline(&made[0].curve),
        vec![[5.0, 5.0, 20.0], [30.0, 20.0, 20.0], [55.0, 35.0, 20.0]]
    );
    // Construction geometry: listed by the feature_curves query, filed in
    // the Browser's Construction folder.
    let curves = query(&doc, json!({"query": "feature_curves"}));
    assert_eq!(curves[0]["name"], "CurveOnFace1", "{curves}");
    assert_eq!(curves[0]["uid"], "F3", "{curves}");

    // A Pipe along it, and a Surface Sweep with it as its path.
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": curve}, "size": 2, "operation": "new_body"}),
    );
    assert_eq!(status(&doc, &pipe), FeatureStatus::Ok);
    let piped = specs(&doc, &format!("pipe {pipe} "));
    assert!(
        piped.last().is_some_and(|s| s.contains("path F3:curve1 ")),
        "{piped:?}"
    );
    let sketch = circle_sketch(&mut doc);
    let sweep = add(
        &mut doc,
        json!({"type": "sweep", "curves": {"sketch": sketch, "curves": ["c1"]},
               "path": {"feature": curve}, "operation": "new_body", "surface": true}),
    );
    assert_eq!(status(&doc, &sweep), FeatureStatus::Ok);
    assert!(
        doc.feature(uid(&sweep))
            .unwrap()
            .def
            .references()
            .features
            .contains(&uid(&curve))
    );
}

#[test]
fn a_curve_on_a_face_is_edited_and_kept_through_save_and_reopen() {
    let mut doc = block();
    let curve = add(
        &mut doc,
        json!({"type": "curve_on_face", "face": on_top(), "points": [[5, 5, 20], [55, 35, 20]]}),
    );
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": curve}, "size": 2, "operation": "new_body"}),
    );
    // Edited in the Timeline: a point added between, the pipe follows.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": curve, "def": {"type": "curve_on_face",
               "face": on_top(), "points": [[5, 5, 20], [20, 30, 20], [55, 35, 20]]}}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    assert_eq!(status(&doc, &pipe), FeatureStatus::Ok);
    let edited = doc.feature_curve(uid(&curve)).expect("a curve");
    assert_polyline(
        &edited[0].curve,
        &[[5.0, 5.0, 20.0], [20.0, 30.0, 20.0], [55.0, 35.0, 20.0]],
    );

    // Saved and reopened: the same definition and curve, linked to its face.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    assert_eq!(status(&loaded, &curve), FeatureStatus::Ok);
    assert_eq!(status(&loaded, &pipe), FeatureStatus::Ok);
    let reopened = loaded.feature_curve(uid(&curve)).expect("a curve");
    assert_eq!(reopened[0].curve, edited[0].curve);
    let feature = query(&loaded, json!({"query": "feature", "uid": curve}));
    assert_eq!(feature["def"]["face"]["face"], json!(top()), "{feature}");
    assert!(
        loaded
            .feature(uid(&curve))
            .unwrap()
            .def
            .references()
            .features
            .contains(&uid("F2"))
    );
}

#[test]
fn a_curve_on_a_face_is_checked_and_its_failures_said() {
    let mut doc = block();
    let add_def = |def: Value| json!({"cmd": "add_feature", "def": def});
    let one = refused(
        &mut doc,
        add_def(json!({"type": "curve_on_face", "face": on_top(), "points": [[5, 5, 20]]})),
    );
    assert!(one.contains("at least two points"), "{one}");
    let twice = refused(
        &mut doc,
        add_def(json!({"type": "curve_on_face", "face": on_top(),
                       "points": [[5, 5, 20], [5, 5, 20], [50, 5, 20]]})),
    );
    assert!(twice.contains("same place"), "{twice}");
    let axis = refused(
        &mut doc,
        add_def(json!({"type": "curve_on_face", "face": "z", "points": [[5, 5, 20], [50, 5, 20]]})),
    );
    assert!(axis.contains("a face"), "{axis}");
    // The mock's curve leaves the face past the block: said in words, the
    // feature kept to be edited.
    let off = add(
        &mut doc,
        json!({"type": "curve_on_face", "face": on_top(), "points": [[5, 5, 20], [90, 5, 20]]}),
    );
    let message = error(&doc, &off);
    assert!(message.contains("leaves the face"), "{message}");
}

#[test]
fn an_offset_curve_follows_its_distance_and_side() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "gap", "value": 5}),
    );
    let source = json!({"start": [10, 10, 20], "end": [50, 10, 20]});
    let offset = add(
        &mut doc,
        json!({"type": "offset_curve", "source": source, "face": on_top(), "distance": "gap"}),
    );
    assert_eq!(status(&doc, &offset), FeatureStatus::Ok);
    let called = specs(&doc, "offset_curve_on_face ");
    assert_eq!(
        called.last(),
        Some(&format!("offset_curve_on_face {} 5 from 1 pieces", top())),
        "{called:?}"
    );
    // To the left of the source seen from above: +Y.
    let made = doc.feature_curve(uid(&offset)).expect("a curve");
    assert_eq!(made[0].name, format!("{offset}:curve1"));
    let (start, end) = line_ends(&made[0].curve);
    assert!(near(start, [10.0, 15.0, 20.0]), "{start:?}");
    assert!(near(end, [50.0, 15.0, 20.0]), "{end:?}");
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": offset}, "size": 2, "operation": "new_body"}),
    );
    assert_eq!(status(&doc, &pipe), FeatureStatus::Ok);

    // The distance follows its parameter.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "gap", "value": 8}),
    );
    let (start, _) = line_ends(&doc.feature_curve(uid(&offset)).expect("a curve")[0].curve);
    assert!(near(start, [10.0, 18.0, 20.0]), "{start:?}");
    assert_eq!(status(&doc, &pipe), FeatureStatus::Ok);

    // The other side: Flip in the Timeline edit.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": offset, "def": {"type": "offset_curve",
               "source": source, "face": on_top(), "distance": "gap", "flip": true}}),
    );
    assert_eq!(status(&doc, &offset), FeatureStatus::Ok);
    let (start, end) = line_ends(&doc.feature_curve(uid(&offset)).expect("a curve")[0].curve);
    assert!(near(start, [10.0, 2.0, 20.0]), "{start:?}");
    assert!(near(end, [50.0, 2.0, 20.0]), "{end:?}");

    // Saved and reopened: the side and the distance's parameter kept.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    assert_eq!(status(&loaded, &offset), FeatureStatus::Ok);
    let (start, _) = line_ends(&loaded.feature_curve(uid(&offset)).expect("a curve")[0].curve);
    assert!(near(start, [10.0, 2.0, 20.0]), "{start:?}");
    let feature = query(&loaded, json!({"query": "feature", "uid": offset}));
    assert_eq!(feature["def"]["flip"], true, "{feature}");
    assert_eq!(feature["def"]["distance"], "gap", "{feature}");

    // Farther than the face reaches on that side: said in words.
    command(
        &mut loaded,
        json!({"cmd": "set_parameter", "name": "gap", "value": 15}),
    );
    let message = error(&loaded, &offset);
    assert!(message.contains("runs off the face"), "{message}");
}

#[test]
fn an_offset_curve_is_checked() {
    let mut doc = block();
    let source = json!({"start": [10, 10, 20], "end": [50, 10, 20]});
    let add_def = |def: Value| json!({"cmd": "add_feature", "def": def});
    let zero = refused(
        &mut doc,
        add_def(json!({"type": "offset_curve", "source": source, "face": on_top(), "distance": 0})),
    );
    assert!(zero.contains("distance is zero"), "{zero}");
    let plane = refused(
        &mut doc,
        add_def(json!({"type": "offset_curve", "source": source, "face": "xy", "distance": 5})),
    );
    assert!(plane.contains("a face"), "{plane}");
    // The flip is left out when it is off.
    let offset = add(
        &mut doc,
        json!({"type": "offset_curve", "source": source, "face": on_top(), "distance": 5}),
    );
    let feature = query(&doc, json!({"query": "feature", "uid": offset}));
    assert!(feature["def"].get("flip").is_none(), "{feature}");
}

#[test]
fn an_intersection_curve_of_a_plane_and_a_body_is_its_section() {
    let mut doc = block();
    let plane = add(
        &mut doc,
        json!({"type": "construction_plane", "definition": {"type": "offset", "plane": "xy",
               "distance": 10}}),
    );
    let curve = add(
        &mut doc,
        json!({"type": "intersection_curve", "first": {"geometry": [plane]},
               "second": {"geometry": [{"body": "F2.b0"}]}}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    // The block's section at z = 10: its four sides joined in one closed
    // curve, all at that height.
    let made = doc.feature_curve(uid(&curve)).expect("a curve");
    assert_eq!(made.len(), 4, "{made:?}");
    for piece in made.iter() {
        let (start, end) = line_ends(&piece.curve);
        assert!((start[2] - 10.0).abs() <= 1e-6 && (end[2] - 10.0).abs() <= 1e-6);
    }
    // It follows the plane.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": plane, "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 15}}}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let made = doc.feature_curve(uid(&curve)).expect("a curve");
    let (start, _) = line_ends(&made[0].curve);
    assert!((start[2] - 15.0).abs() <= 1e-6, "{start:?}");
    // The plane may be either input, an origin plane too.
    let other = add(
        &mut doc,
        json!({"type": "intersection_curve", "first": {"geometry": [{"body": "F2.b0"}]},
               "second": {"geometry": ["yz"]}}),
    );
    assert_eq!(status(&doc, &other), FeatureStatus::Ok);
    let made = doc.feature_curve(uid(&other)).expect("a curve");
    assert_eq!(made.len(), 4, "{made:?}");
    for piece in made.iter() {
        let (start, end) = line_ends(&piece.curve);
        assert!(
            start[0].abs() <= 1e-6 && end[0].abs() <= 1e-6,
            "off x = 0: {start:?} {end:?}"
        );
    }

    // Two planes, a plane beside a body and a plane missing the body.
    let add_def = |def: Value| json!({"cmd": "add_feature", "def": def});
    let two = refused(
        &mut doc,
        add_def(
            json!({"type": "intersection_curve", "first": {"geometry": [plane]},
                       "second": {"geometry": ["xz"]}}),
        ),
    );
    assert!(two.contains("both inputs are planes"), "{two}");
    let beside = refused(
        &mut doc,
        add_def(json!({"type": "intersection_curve",
                       "first": {"geometry": [plane, {"body": "F2.b0"}]},
                       "second": {"geometry": [{"body": "F2.b0"}]}})),
    );
    assert!(beside.contains("plane by itself"), "{beside}");
    let above = add(
        &mut doc,
        json!({"type": "construction_plane", "definition": {"type": "offset", "plane": "xy",
               "distance": 50}}),
    );
    let missed = add(
        &mut doc,
        json!({"type": "intersection_curve", "first": {"geometry": [above]},
               "second": {"geometry": [{"body": "F2.b0"}]}}),
    );
    let message = error(&doc, &missed);
    assert!(message.contains("does not cut"), "{message}");
}

/// A face of a component placed by an occurrence: Drum (Drum:1) moved 50
/// mm along X holds the block; the root's Curve on Face takes its top,
/// linked from Drum:1. The points clicked on the face are in Drum's
/// coordinates, where the view's clicks give them; the model moves them
/// with the face into the curve's, also after Drum:1 moves. Without the
/// link the face is Drum's, which the root's curve cannot read.
#[test]
fn a_curve_on_a_face_of_a_placed_component_follows_the_occurrence() {
    let mut doc = Document::new(MockKernel::default());
    let (_, occurrence) = doc
        .create_component(Some("Drum"), Transform::translation([50.0, 0.0, 0.0]), true)
        .unwrap();
    let sketch = command(&mut doc, json!({"cmd": "sketch.create"}))["uid"]
        .as_str()
        .expect("a sketch")
        .to_owned();
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0], "width": 60,
               "height": 40}),
    );
    let extrude = add(
        &mut doc,
        json!({"type": "extrude",
               "profiles": [{"sketch": sketch, "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}),
    );
    let body = format!("{extrude}.b0");
    let face = format!("{extrude}:end(r{{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}})")
        .parse::<TopoName>()
        .unwrap()
        .to_string();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let on_face = json!({"body": body, "face": face});
    let points = json!([[5, 5, 20], [55, 35, 20]]);

    let unlinked = add(
        &mut doc,
        json!({"type": "curve_on_face", "face": on_face, "points": points}),
    );
    let message = error(&doc, &unlinked);
    assert!(message.contains("Drum"), "{message}");
    doc.undo();

    let link = json!({body.clone(): {"source": occurrence.to_string()}});
    let curve = add(
        &mut doc,
        json!({"type": "curve_on_face", "face": on_face, "points": points, "links": link}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let called = specs(&doc, "curve_on_face ");
    assert_eq!(
        called.last(),
        Some(&format!(
            "curve_on_face {face} through 2 points: 55,5,20;105,35,20"
        )),
        "{called:?}"
    );
    // Drum:1 moves 100 along Y instead: the points go with the face.
    doc.set_occurrence_transform(occurrence, Transform::translation([0.0, 100.0, 0.0]), false)
        .unwrap();
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let made = doc.feature_curve(uid(&curve)).expect("a curve");
    assert_polyline(&made[0].curve, &[[5.0, 105.0, 20.0], [55.0, 135.0, 20.0]]);
    // The link is kept in the file, under the face's body.
    let feature = query(&doc, json!({"query": "feature", "uid": curve}));
    assert!(feature["def"]["links"].get(&body).is_some(), "{feature}");
    // A link of another body than the face's is refused.
    let refused_link = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "curve_on_face", "face": on_face,
               "points": points, "links": {"F1.b0": {"source": occurrence.to_string()}}}}),
    );
    assert!(
        refused_link.contains("not the one of its face"),
        "{refused_link}"
    );
}
