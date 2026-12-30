// SPDX-License-Identifier: MIT
//! Boundary Surface's Network through the curves of Blend Curves
//! (mitcad#3909, GitHub mitcad/Mitcad#1346) with the mock kernel: a
//! network's curve may be a curve feature's curve, `{"feature": "F3"}` as
//! a path names it. Two 3D sketch lines one way and two Blend Curves
//! between their ends crossing them: the kernel gets the blends' curves in
//! the order listed, the feature refers to both blends and the design file
//! keeps the entries. A loop of such curves (mitcad#4714), its remake and
//! its refusals: boundary_loop_feature_curves_4714_tests.rs.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::FeatureUid;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, value: Value) -> String {
    match doc.command(&value.to_string()) {
        Ok(answer) => panic!("{value} was taken: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
}

fn uid(name: &str) -> FeatureUid {
    name.parse().unwrap()
}

fn status(doc: &Document<MockKernel>, feature: &str) -> FeatureStatus {
    doc.status(uid(feature)).cloned().expect("recomputed")
}

fn specs(doc: &Document<MockKernel>) -> Vec<String> {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with("boundary_surface"))
        .cloned()
        .collect()
}

/// A 3D sketch on XY with one line, c3, from `a` to `b`.
fn line_sketch(a: [f64; 3], b: [f64; 3]) -> Value {
    json!({"type": "spatial_sketch", "support": "xy",
           "points": [{"id": "p1", "at": a}, {"id": "p2", "at": b}],
           "curves": [{"id": "c3", "type": "line", "start": "p1", "end": "p2"}]})
}

/// A Blend Curve from an end of 3DSketch1's line to the same end of
/// 3DSketch2's, `continuity` at both.
fn blend(end: &str, continuity: &str) -> Value {
    let side = |sketch: &str| json!({"curve": {"sketch": sketch, "curve": "c3"}, "end": end, "continuity": continuity});
    json!({"type": "blend_curve", "first": side("F1"), "second": side("F2")})
}

/// 3DSketch1 (F1): a line from the origin to (0, 10, 0); 3DSketch2 (F2):
/// a line from (40, 0, 10) to (40, 10, 10); BlendCurve1 (F3) between the
/// lines' starts, BlendCurve2 (F4) between their ends: a bridge of two
/// lines one way and two blends crossing them, as the report's two bodies'
/// edges and the two blends between them.
fn bridge() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    assert_eq!(add(&mut doc, line_sketch([0.0; 3], [0.0, 10.0, 0.0])), "F1");
    assert_eq!(
        add(&mut doc, line_sketch([40.0, 0.0, 10.0], [40.0, 10.0, 10.0])),
        "F2"
    );
    assert_eq!(add(&mut doc, blend("start", "tangent")), "F3");
    assert_eq!(add(&mut doc, blend("end", "tangent")), "F4");
    assert_eq!(status(&doc, "F3"), FeatureStatus::Ok);
    assert_eq!(status(&doc, "F4"), FeatureStatus::Ok);
    doc
}

/// The network as Boundary Surface's Network writes it: the lines one
/// way, the blends crossing them in the order given.
fn network(crossing: [&str; 2]) -> Value {
    json!({"type": "boundary_surface",
           "u": [{"sketch": "F1", "curves": ["c3"]}, {"sketch": "F2", "curves": ["c3"]}],
           "v": [{"feature": crossing[0]}, {"feature": crossing[1]}]})
}

#[test]
fn a_network_runs_through_blend_curves_in_the_order_given() {
    let mut doc = bridge();
    // The second blend picked first: the kernel gets them so.
    let surface = add(&mut doc, network(["F4", "F3"]));
    assert_eq!(surface, "F5");
    assert_eq!(status(&doc, "F5"), FeatureStatus::Ok);
    let spec = specs(&doc).last().cloned().expect("a boundary surface");
    assert!(
        spec.starts_with("boundary_surface(F5: u [curves "),
        "{spec}"
    );
    assert!(
        spec.ends_with("v [curves F4:curve1 g0; curves F3:curve1 g0])"),
        "{spec}"
    );
    // The surface follows both blends.
    let references = doc.feature(uid("F5")).unwrap().def.references();
    assert!(
        references.features.contains(&uid("F3")) && references.features.contains(&uid("F4")),
        "{:?}",
        references.features
    );
    // The definition as given, in the design file too.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    assert_eq!(status(&loaded, "F5"), FeatureStatus::Ok);
    let feature: Value = serde_json::from_str(
        &loaded
            .query(&json!({"query": "feature", "uid": "F5"}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        feature["def"]["v"],
        json!([{"feature": "F4"}, {"feature": "F3"}]),
        "{feature}"
    );
    assert_eq!(
        specs(&loaded).last().map(String::as_str),
        Some(spec.as_str()),
        "the reopened design gives the kernel the same network"
    );
}

#[test]
fn a_feature_curve_is_refused_where_a_network_cannot_take_it() {
    let mut doc = bridge();
    // A 3D sketch makes no curve of its own: its curves are named.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": network(["F1", "F3"])}),
    );
    assert!(error.contains("makes no curve"), "{error}");
    // One entry, one kind.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "boundary_surface",
            "u": [{"sketch": "F1", "curves": ["c3"]}, {"sketch": "F2", "curves": ["c3"]}],
            "v": [{"feature": "F3", "sketch": "F1", "curves": ["c3"]}, {"feature": "F4"}]}}),
    );
    assert!(error.contains("one of them"), "{error}");
    // Nothing was added.
    assert!(doc.feature(uid("F5")).is_none());
}
