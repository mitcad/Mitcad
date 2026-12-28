// SPDX-License-Identifier: MIT
//! Silhouette Curve (mitcad#7003) with the mock kernel: the kernel is asked
//! for the picked faces, or for a whole body's, along the direction (an
//! axis, a planar face's normal into the material, turned round by the
//! flip) at the angle; the curves of neighbouring faces join into runs named
//! in the faces' order; the curve follows an edit of the body; one run is a
//! Pipe's path, several are refused as one; Split Face takes it as its tool;
//! the definition is kept through save and reopen; the refusals. The
//! geometry is checked with OCCT by `geometry/tests/test_face_outline.cpp`
//! and `tools/cli/tests/silhouette_curve_7003.json`
//! (`cli.silhouette_curve_7003`).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::TopoName;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

/// The refusal of a new feature.
fn refused(doc: &mut Document<MockKernel>, def: Value) -> String {
    let value = json!({"cmd": "add_feature", "def": def});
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

/// The failure's message a person reads.
fn failure(doc: &Document<MockKernel>, feature: &str) -> String {
    match status(doc, feature) {
        FeatureStatus::Failed(error) => error.message.clone(),
        other => panic!("expected a failure of {feature}, got {other:?}"),
    }
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
}

/// The last thing the kernel was asked for that starts with `prefix`.
fn last_spec(doc: &Document<MockKernel>, prefix: &str) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rfind(|s| s.starts_with(prefix))
        .cloned()
        .unwrap_or_default()
}

/// A side of the block, as its face is named.
fn side(over: &str) -> String {
    format!("F2:side({over})")
        .parse::<TopoName>()
        .unwrap()
        .to_string()
}

/// The sides over the rectangle's bottom (y = 0) and right (x = 60) lines.
fn front() -> String {
    side("c1[c4,c2]")
}

fn right() -> String {
    side("c2[c1,c3]")
}

fn on_block(face: &str) -> Value {
    json!({"body": "F2.b0", "face": face})
}

fn line(start: [f64; 3], end: [f64; 3]) -> Curve3 {
    Curve3::Line { start, end }
}

/// Gives a face its curves in the mock kernel.
fn give(doc: &Document<MockKernel>, face: &str, curves: Vec<Curve3>) {
    doc.kernel()
        .silhouettes
        .borrow_mut()
        .insert(face.to_owned(), curves);
}

/// Sketch1 (F1) and a 60 x 40 block 20 high (Extrude1, F2, body F2.b0, its
/// height the parameter d3) with one line half way up its front and one on
/// its right side, which meet at the edge between the two.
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
    give(
        &doc,
        &front(),
        vec![line([0.0, 0.0, 10.0], [60.0, 0.0, 10.0])],
    );
    // The other way round: the feature turns it along the run.
    give(
        &doc,
        &right(),
        vec![line([60.0, 40.0, 10.0], [60.0, 0.0, 10.0])],
    );
    doc
}

/// The curve's pieces: each one's name and ends.
fn pieces(doc: &Document<MockKernel>, feature: &str) -> Vec<(String, [f64; 3], [f64; 3])> {
    doc.feature_curve(uid(feature))
        .expect("a curve")
        .iter()
        .map(|piece| {
            let Curve3::Line { start, end } = &piece.curve else {
                panic!("not a line: {:?}", piece.curve);
            };
            (piece.name.clone(), *start, *end)
        })
        .collect()
}

#[test]
fn the_curves_of_neighbouring_faces_are_one_run() {
    let mut doc = block();
    let curve = add(
        &mut doc,
        json!({"type": "silhouette_curve", "faces": [on_block(&front()), on_block(&right())],
               "direction": "z"}),
    );
    assert_eq!(curve, "F3");
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    assert_eq!(
        last_spec(&doc, "isoclines "),
        format!("isoclines {},{} along 0,0,1 at 0", front(), right())
    );
    assert_eq!(
        pieces(&doc, &curve),
        [
            ("F3:curve1".to_owned(), [0.0, 0.0, 10.0], [60.0, 0.0, 10.0]),
            (
                "F3:curve2".to_owned(),
                [60.0, 0.0, 10.0],
                [60.0, 40.0, 10.0]
            ),
        ]
    );
    // Drawn and marked as the other curve features are.
    let drawn = query(&doc, json!({"query": "feature_curves"}));
    assert_eq!(drawn[0]["name"], "SilhouetteCurve1", "{drawn}");
    let timeline = query(&doc, json!({"query": "timeline"}));
    let marked = timeline["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == "F3")
        .expect("the curve in the timeline");
    assert_eq!(marked["curve_feature"], json!(true), "{marked}");
    // One run: a Pipe's path.
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": curve}, "size": 2, "operation": "new_body"}),
    );
    assert_eq!(status(&doc, &pipe), FeatureStatus::Ok);
}

#[test]
fn a_whole_body_gives_every_face_and_the_direction_and_angle_are_the_picked_ones() {
    let mut doc = block();
    let curve = add(
        &mut doc,
        json!({"type": "silhouette_curve", "bodies": ["F2.b0"], "direction": "x",
               "flip": true, "angle": "3 deg"}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    assert_eq!(
        last_spec(&doc, "isoclines "),
        "isoclines all along -1,0,0 at 3"
    );
    assert_eq!(pieces(&doc, &curve).len(), 2);
    // A body picked whole besides one of its faces is asked for once.
    let curve = add(
        &mut doc,
        json!({"type": "silhouette_curve", "faces": [on_block(&front())], "bodies": ["F2.b0"],
               "direction": "xy"}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    assert_eq!(
        last_spec(&doc, "isoclines "),
        "isoclines all along 0,0,1 at 0"
    );
    // A planar face's direction is into its material, as Draft's pull
    // direction is.
    let back = side("c3[c2,c4]");
    doc.kernel().surfaces.borrow_mut().insert(
        back.clone(),
        SurfaceGeometry::Plane {
            origin: [30.0, 40.0, 10.0],
            normal: [0.0, 1.0, 0.0],
        },
    );
    for (flip, along) in [(false, "0,-1,0"), (true, "0,1,0")] {
        let curve = add(
            &mut doc,
            json!({"type": "silhouette_curve", "faces": [on_block(&front())],
                   "direction": on_block(&back), "flip": flip, "angle": "-2.5 deg"}),
        );
        assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
        assert_eq!(
            last_spec(&doc, "isoclines "),
            format!("isoclines {} along {along} at -2.5", front())
        );
    }
}

#[test]
fn the_curve_follows_the_body_and_is_kept_through_save() {
    let mut doc = block();
    let curve = add(
        &mut doc,
        json!({"type": "silhouette_curve", "faces": [on_block(&front())], "direction": "z",
               "angle": "3 deg"}),
    );
    // The block 30 high: its front has the line higher up.
    give(
        &doc,
        &front(),
        vec![line([0.0, 0.0, 15.0], [60.0, 0.0, 15.0])],
    );
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "d3", "value": 30}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    assert_eq!(
        pieces(&doc, &curve),
        [("F3:curve1".to_owned(), [0.0, 0.0, 15.0], [60.0, 0.0, 15.0])]
    );
    // Saved and reopened: the same definition, the curve made again.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    give(
        &loaded,
        &front(),
        vec![line([0.0, 0.0, 15.0], [60.0, 0.0, 15.0])],
    );
    loaded.recompute();
    assert_eq!(status(&loaded, &curve), FeatureStatus::Ok);
    assert_eq!(pieces(&loaded, &curve), pieces(&doc, &curve));
    // The face has none any more: failed in words.
    give(&doc, &front(), Vec::new());
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "d3", "value": 35}),
    );
    let message = failure(&doc, &curve);
    assert!(
        message.contains("nowhere on the faces does their draft"),
        "{message}"
    );
}

#[test]
fn split_face_takes_the_curve() {
    let mut doc = block();
    let curve = add(
        &mut doc,
        json!({"type": "silhouette_curve", "faces": [on_block(&front())], "direction": "z"}),
    );
    let split = add(
        &mut doc,
        json!({"type": "split_face", "body": "F2.b0", "faces": [front()],
               "tool": {"feature": curve}}),
    );
    assert_eq!(status(&doc, &split), FeatureStatus::Ok);
    let asked = last_spec(&doc, "split_faces_along_curves(");
    assert!(asked.contains(&front()), "{asked}");
    let split_faces = doc
        .body_shape("F2.b0".parse().unwrap())
        .unwrap()
        .faces
        .iter()
        .filter(|f| f.to_string().starts_with(&format!("{}#", front())))
        .count();
    assert_eq!(split_faces, 2);
}

#[test]
fn several_runs_are_drawn_apart_and_are_no_path() {
    let mut doc = block();
    give(
        &doc,
        &front(),
        vec![
            line([0.0, 0.0, 5.0], [60.0, 0.0, 5.0]),
            line([0.0, 0.0, 15.0], [60.0, 0.0, 15.0]),
        ],
    );
    let curve = add(
        &mut doc,
        json!({"type": "silhouette_curve", "faces": [on_block(&front())], "direction": "z"}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let drawn = query(&doc, json!({"query": "feature_curves"}));
    assert_eq!(
        drawn[0]["polylines"].as_array().map(Vec::len),
        Some(2),
        "{drawn}"
    );
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": curve}, "size": 2, "operation": "new_body"}),
    );
    let message = failure(&doc, &pipe);
    assert!(message.contains("in 2 separate runs"), "{message}");
}

#[test]
fn the_definition_is_checked() {
    let mut doc = block();
    let face = on_block(&front());
    for (def, expected) in [
        (json!({"direction": "z"}), "needs faces or bodies"),
        (
            json!({"faces": [face, face], "direction": "z"}),
            "a face of the silhouette curve is picked more than once",
        ),
        (
            json!({"bodies": ["F2.b0", "F2.b0"], "direction": "z"}),
            "a body of the silhouette curve is picked more than once",
        ),
        (
            json!({"faces": [face], "direction": "z", "angle": "90 deg"}),
            "must be between -90 and 90 degrees",
        ),
        (
            json!({"faces": [face], "direction": "origin"}),
            "the silhouette's direction: ",
        ),
    ] {
        let mut full = json!({"type": "silhouette_curve"});
        for (key, value) in def.as_object().unwrap() {
            full[key] = value.clone();
        }
        let error = refused(&mut doc, full);
        assert!(error.contains(expected), "{error}");
    }
    // A face that turns away nowhere.
    let left = side("c4[c3,c1]");
    let curve = add(
        &mut doc,
        json!({"type": "silhouette_curve", "faces": [on_block(&left)], "direction": "z"}),
    );
    let message = failure(&doc, &curve);
    assert!(
        message.contains("they have no silhouette along it"),
        "{message}"
    );
}
