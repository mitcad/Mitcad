// SPDX-License-Identifier: MIT
//! Curve on Face across several faces (mitcad#4640, GitHub
//! mitcad/Mitcad#1526) with the mock kernel: two and three faces of a
//! block meeting at edges, points on each, made by the kernel's curve on
//! faces as one curve `F3:curve1`, a path for a Pipe, kept through save
//! and reopen; faces that do not meet refused in words before a curve is
//! made; faces of another body and a face chosen twice refused by the
//! definition's check; a curve on one face made and written as before; the
//! faces of a placed component's body linked by its one link. The geometry
//! is checked with OCCT by `geometry/tests/test_curve_on_faces.cpp`
//! (`geometry.curve_on_faces`).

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

const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The face `role` of the block made by `feature`, as the model writes it.
fn face_name(feature: &str, role: &str) -> String {
    format!("{feature}:{role}")
        .parse::<TopoName>()
        .unwrap()
        .to_string()
}

/// The block's top (z 20).
fn top() -> String {
    face_name("F2", &format!("end({REGION})"))
}

/// The block's bottom (z 0), which meets none of the top's edges.
fn bottom() -> String {
    face_name("F2", &format!("start({REGION})"))
}

/// The block's side along y 0 (the rectangle's first line).
fn front() -> String {
    face_name("F2", "side(c1[c4,c2])")
}

/// The block's side along y 40 (the rectangle's third line).
fn back() -> String {
    face_name("F2", "side(c3[c2,c4])")
}

fn on(face: &str) -> Value {
    json!({"body": "F2.b0", "face": face})
}

/// Sketch1 (F1) and a 60 x 40 block 20 high (Extrude1, F2, body F2.b0).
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
               "profiles": [{"sketch": "F1", "region": REGION}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    doc
}

/// The poles of a B-spline of degree 1 (the mock's curve).
fn polyline(curve: &Curve3) -> Vec<[f64; 3]> {
    let Curve3::BSpline { degree, poles, .. } = curve else {
        panic!("not a B-spline: {curve:?}");
    };
    assert_eq!(*degree, 1);
    poles.clone()
}

#[test]
fn a_curve_over_two_faces_is_one_curve_and_a_path() {
    let mut doc = block();
    let curve = add(
        &mut doc,
        json!({"type": "curve_on_face", "face": on(&top()), "faces": [on(&front())],
               "points": [[30, 20, 20], [30, 5, 20], [30, 0, 10]]}),
    );
    assert_eq!(curve, "F3");
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    // The kernel's curve on both faces, the top first; no curve on one face.
    let called = specs(&doc, "curve_on_faces ");
    assert_eq!(
        called.last(),
        Some(&format!(
            "curve_on_faces {}+{} through 3 points: 30,20,20;30,5,20;30,0,10; start free; end free",
            top(),
            front()
        )),
        "{called:?}"
    );
    assert!(specs(&doc, "curve_on_face ").is_empty());
    // One curve, the feature's F3:curve1.
    let made = doc.feature_curve(uid(&curve)).expect("a curve");
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].name, "F3:curve1");
    assert_eq!(
        polyline(&made[0].curve),
        vec![[30.0, 20.0, 20.0], [30.0, 5.0, 20.0], [30.0, 0.0, 10.0]]
    );
    // It depends on the block and is a Pipe's path.
    let references = doc.feature(uid(&curve)).unwrap().def.references();
    assert!(references.features.contains(&uid("F2")));
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": curve}, "size": 2, "operation": "new_body"}),
    );
    assert_eq!(status(&doc, &pipe), FeatureStatus::Ok);
    assert!(
        specs(&doc, &format!("pipe {pipe} "))
            .last()
            .is_some_and(|s| s.contains("path F3:curve1 ")),
    );

    // Saved and reopened: the same definition, its faces, and curve.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    assert_eq!(status(&loaded, &curve), FeatureStatus::Ok);
    assert_eq!(status(&loaded, &pipe), FeatureStatus::Ok);
    assert_eq!(
        loaded.feature_curve(uid(&curve)).expect("a curve")[0].curve,
        made[0].curve
    );
    let feature = query(&loaded, json!({"query": "feature", "uid": curve}));
    assert_eq!(feature["def"]["face"]["face"], json!(top()), "{feature}");
    assert_eq!(
        feature["def"]["faces"],
        json!([{"body": "F2.b0", "face": front()}]),
        "{feature}"
    );
}

#[test]
fn a_curve_over_three_faces_crosses_the_one_between() {
    let mut doc = block();
    let curve = add(
        &mut doc,
        json!({"type": "curve_on_face", "face": on(&front()), "faces": [on(&top()), on(&back())],
               "points": [[20, 0, 10], [30, 20, 20], [40, 40, 10]]}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let called = specs(&doc, "curve_on_faces ");
    assert_eq!(
        called.last(),
        Some(&format!(
            "curve_on_faces {}+{}+{} through 3 points: 20,0,10;30,20,20;40,40,10; start free; \
             end free",
            front(),
            top(),
            back()
        )),
        "{called:?}"
    );
    assert_eq!(doc.feature_curve(uid(&curve)).expect("a curve").len(), 1);
    // The middle face taken out: the two sides do not meet, said in words,
    // no curve made, the feature kept to be edited.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": curve, "def": {"type": "curve_on_face",
               "face": on(&front()), "faces": [on(&back())],
               "points": [[20, 0, 10], [30, 20, 20], [40, 40, 10]]}}),
    );
    let message = error(&doc, &curve);
    assert!(message.contains("must meet at edges"), "{message}");
    assert!(doc.feature_curve(uid(&curve)).is_none());
    // And the top again: made again.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": curve, "def": {"type": "curve_on_face",
               "face": on(&front()), "faces": [on(&top()), on(&back())],
               "points": [[20, 0, 10], [30, 20, 20], [40, 40, 10]]}}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
}

#[test]
fn faces_that_do_not_meet_are_refused_in_words() {
    let mut doc = block();
    let curve = add(
        &mut doc,
        json!({"type": "curve_on_face", "face": on(&top()), "faces": [on(&bottom())],
               "points": [[30, 20, 20], [30, 20, 0]]}),
    );
    let message = error(&doc, &curve);
    assert!(message.contains("must meet at edges"), "{message}");
    assert!(doc.feature_curve(uid(&curve)).is_none());
}

#[test]
fn the_faces_of_a_curve_are_checked() {
    let mut doc = block();
    // A second block, Extrude2 (F3, body F3.b0).
    add(
        &mut doc,
        json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": REGION}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}),
    );
    let add_def = |def: Value| json!({"cmd": "add_feature", "def": def});
    let points = json!([[30, 20, 20], [30, 0, 10]]);
    let other = refused(
        &mut doc,
        add_def(json!({"type": "curve_on_face", "face": on(&top()),
                       "faces": [{"body": "F3.b0", "face": face_name("F3", &format!("end({REGION})"))}],
                       "points": points})),
    );
    assert!(other.contains("one body"), "{other}");
    let twice = refused(
        &mut doc,
        add_def(json!({"type": "curve_on_face", "face": on(&top()),
                       "faces": [on(&front()), on(&top())], "points": points})),
    );
    assert!(twice.contains("chosen twice"), "{twice}");
    let axis = refused(
        &mut doc,
        add_def(
            json!({"type": "curve_on_face", "face": on(&top()), "faces": ["z"],
                       "points": points}),
        ),
    );
    assert!(axis.contains("a face"), "{axis}");
}

#[test]
fn a_curve_on_one_face_is_made_and_written_as_before() {
    let mut doc = block();
    let curve = add(
        &mut doc,
        json!({"type": "curve_on_face", "face": on(&top()),
               "points": [[5, 5, 20], [55, 35, 20]]}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    assert_eq!(
        specs(&doc, "curve_on_face ").last(),
        Some(&format!(
            "curve_on_face {} through 2 points: 5,5,20;55,35,20",
            top()
        ))
    );
    assert!(specs(&doc, "curve_on_faces ").is_empty());
    let feature = query(&doc, json!({"query": "feature", "uid": curve}));
    assert!(feature["def"].get("faces").is_none(), "{feature}");
}

#[test]
fn the_faces_of_a_placed_component_are_linked_by_their_body() {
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
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": REGION}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}),
    );
    let body = format!("{extrude}.b0");
    let top = face_name(&extrude, &format!("end({REGION})"));
    let front = face_name(&extrude, "side(c1[c4,c2])");
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let link = json!({body.clone(): {"source": occurrence.to_string()}});
    let curve = add(
        &mut doc,
        json!({"type": "curve_on_face", "face": {"body": body, "face": top},
               "faces": [{"body": body, "face": front}],
               "points": [[30, 20, 20], [30, 0, 10]], "links": link}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let called = specs(&doc, "curve_on_faces ");
    assert_eq!(
        called.last(),
        Some(&format!(
            "curve_on_faces {top}+{front} through 2 points: 80,20,20;80,0,10; start free; end free"
        )),
        "{called:?}"
    );
    // Drum:1 moved: the points go with the faces.
    doc.set_occurrence_transform(occurrence, Transform::translation([0.0, 100.0, 0.0]), false)
        .unwrap();
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let made = polyline(&doc.feature_curve(uid(&curve)).expect("a curve")[0].curve);
    let moved = [[30.0, 120.0, 20.0], [30.0, 100.0, 10.0]];
    assert_eq!(made.len(), moved.len(), "{made:?}");
    for (at, wanted) in made.iter().zip(moved) {
        assert!(
            (0..3).all(|k| (at[k] - wanted[k]).abs() <= 1e-6),
            "{made:?}"
        );
    }
}
