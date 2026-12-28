// SPDX-License-Identifier: MIT
//! Projected Curve normal to the faces, and curve features as its curves
//! (mitcad#6977, GitHub mitcad/Mitcad#1958), with the mock kernel: `normal`
//! asks the kernel for the curves' nearest points on the picked faces and
//! sweeps nothing; the result is a path that follows its source, saved and
//! read back; a Composite Curve and a Blend Curve are projected in both
//! modes, along a direction only with one picked; what does not go together
//! is refused in words; a projection along a direction is asked for and
//! saved as before. The geometry is checked by `geometry.nearest_curve` and
//! with the real kernel by `cli.projected_curve_normal_6977`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const SIDE: &str = "F2:side(c1[c4,c2])";

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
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

/// The error of a refused `add_feature` of `def`.
fn refused(doc: &mut Document<MockKernel>, def: Value) -> String {
    let command = json!({"cmd": "add_feature", "def": def}).to_string();
    match doc.command(&command) {
        Ok(result) => panic!("not refused: {def}: {result}"),
        Err(e) => e.to_string(),
    }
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

/// Sketch1 (F1) and a 60 x 40 block 20 high (F2, F2.b0); Sketch2 (F3) on XY
/// with a line from (10, 5) to (10 + `d`, 5), c1; `d` = 30.
fn design() -> Document<MockKernel> {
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
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F3", "start": [10, 5], "end": [40, 5]}),
    );
    doc
}

fn onto() -> Value {
    json!({"geometry": [{"body": "F2.b0", "face": SIDE}]})
}

/// An intersection_curve of `curves` onto the side with the fields `more`.
fn projected(curves: Value, more: Value) -> Value {
    let mut def = json!({"type": "intersection_curve", "first": curves, "second": onto()});
    for (key, value) in more.as_object().unwrap() {
        def[key] = value.clone();
    }
    def
}

fn line() -> Value {
    json!({"sketch": "F3", "curves": ["c1"]})
}

/// A Composite Curve (F4) of the line alone.
fn composite(doc: &mut Document<MockKernel>) -> String {
    let curve = add(
        doc,
        json!({"type": "composite_curve", "curves": [{"sketch": "F3", "curve": "c1"}]}),
    );
    assert_eq!(status(doc, &curve), FeatureStatus::Ok);
    curve
}

fn saved_def(doc: &Document<MockKernel>) -> Value {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == "intersection_curve")
        .cloned()
        .expect("the curve saved")
}

#[test]
fn normal_to_the_faces_takes_the_nearest_points_and_sweeps_nothing() {
    let mut doc = design();
    let curve = add(&mut doc, projected(line(), json!({"normal": true})));
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let asked = specs(&doc, "nearest_curves ");
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(
        asked[0].starts_with("nearest_curves 1 curve(s) from 10,5,0 onto ")
            && asked[0].ends_with(&format!("[{SIDE}]")),
        "{asked:?}"
    );
    assert!(specs(&doc, "extrude_sheet(").is_empty());
    assert!(specs(&doc, "shape_section ").is_empty());
    // One curve, named and used as every Projected Curve.
    let made = doc.feature_curve(uid(&curve)).expect("a curve");
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].name, format!("{curve}:curve1"));
    let listed: Value =
        serde_json::from_str(&doc.query(r#"{"query": "feature_curves"}"#).unwrap()).unwrap();
    assert_eq!(listed[0]["name"], "ProjectedCurve1", "{listed}");
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": curve}, "size": 2, "operation": "new_body"}),
    );
    assert_eq!(status(&doc, &pipe), FeatureStatus::Ok);

    // Only the mode is saved, and read back.
    let def = saved_def(&doc);
    assert_eq!(def["normal"], json!(true), "{def}");
    for field in ["direction", "both_sides", "flip", "keep"] {
        assert!(def.get(field).is_none(), "{field}: {def}");
    }
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    assert_eq!(status(&loaded, &curve), FeatureStatus::Ok);
    assert!(!specs(&loaded, "nearest_curves ").is_empty());

    // Made again when the block changes.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
               "extent": {"type": "distance", "distance": 30}, "operation": "new_body"}}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    assert!(specs(&doc, "nearest_curves ").len() > 1);
}

#[test]
fn along_a_direction_asks_for_and_saves_what_it_did() {
    let mut doc = design();
    let curve = add(&mut doc, projected(line(), json!({})));
    // The mock's section gives nothing here; what is asked is the sweep.
    assert!(matches!(status(&doc, &curve), FeatureStatus::Failed(_)));
    assert_eq!(specs(&doc, "extrude_sheet(").len(), 1);
    assert!(specs(&doc, "nearest_curves ").is_empty());
    assert!(saved_def(&doc).get("normal").is_none());
}

#[test]
fn curve_features_are_projected_in_both_modes() {
    let mut doc = design();
    let source = composite(&mut doc);
    let curves = json!({"feature": source});
    let normal = add(&mut doc, projected(curves.clone(), json!({"normal": true})));
    assert_eq!(status(&doc, &normal), FeatureStatus::Ok);
    assert!(
        specs(&doc, "nearest_curves ")[0].starts_with("nearest_curves 1 curve(s) from 10,5,0 "),
        "{:?}",
        specs(&doc, "nearest_curves ")
    );
    assert_eq!(saved_def(&doc)["first"], curves);

    // Along a picked direction the feature's curve is swept, here with a
    // section that gives a line.
    *doc.kernel().crossing.borrow_mut() = Some(vec![Curve3::Line {
        start: [10.0, 0.0, 5.0],
        end: [40.0, 0.0, 5.0],
    }]);
    let along = add(
        &mut doc,
        json!({"type": "intersection_curve", "first": onto(), "second": curves,
               "direction": "y"}),
    );
    assert_eq!(status(&doc, &along), FeatureStatus::Ok);
    let swept = specs(&doc, "extrude_sheet(");
    assert!(
        swept
            .last()
            .is_some_and(|s| s.contains(" along [0, 1, 0] ")),
        "{swept:?}"
    );

    // Without one there is nothing to project along.
    let message = refused(&mut doc, projected(json!({"feature": source}), json!({})));
    assert!(message.contains("pick a direction"), "{message}");

    // A suppressed source: the projection says so, and comes back with it.
    command(
        &mut doc,
        json!({"cmd": "suppress_feature", "uid": source, "suppressed": true}),
    );
    assert!(!matches!(status(&doc, &normal), FeatureStatus::Ok));
    command(
        &mut doc,
        json!({"cmd": "suppress_feature", "uid": source, "suppressed": false}),
    );
    assert_eq!(status(&doc, &normal), FeatureStatus::Ok);
}

#[test]
fn a_blend_curve_is_projected_normal_to_the_faces() {
    let mut doc = design();
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F3", "start": [50, 15], "end": [55, 15]}),
    );
    let second = made["made"][0].as_str().expect("a line").to_owned();
    let blend = add(
        &mut doc,
        json!({"type": "blend_curve",
               "first": {"curve": {"sketch": "F3", "curve": "c1"}, "end": "end"},
               "second": {"curve": {"sketch": "F3", "curve": second}, "end": "start"}}),
    );
    assert_eq!(status(&doc, &blend), FeatureStatus::Ok);
    let curve = add(
        &mut doc,
        projected(json!({"feature": blend}), json!({"normal": true})),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    assert!(
        specs(&doc, "nearest_curves ")[0].contains(" from 40,5,0 "),
        "{:?}",
        specs(&doc, "nearest_curves ")
    );
}

#[test]
fn what_does_not_go_together_is_refused_in_words() {
    let mut doc = design();
    let source = composite(&mut doc);
    for more in [
        json!({"normal": true, "direction": "z"}),
        json!({"normal": true, "both_sides": false}),
        json!({"normal": true, "flip": true}),
    ] {
        let message = refused(&mut doc, projected(line(), more));
        assert!(message.contains("take no direction"), "{message}");
    }
    // Normal to the faces of a curve that is no projection.
    let message = refused(
        &mut doc,
        json!({"type": "intersection_curve", "first": onto(),
               "second": {"geometry": [{"body": "F2.b0"}]}, "normal": true}),
    );
    assert!(
        message.contains("only when curves are projected"),
        "{message}"
    );
    // A curve feature's curve beside a sketch's.
    let message = refused(
        &mut doc,
        json!({"type": "intersection_curve", "first": {"feature": source}, "second": line()}),
    );
    assert!(message.contains("only projected onto faces"), "{message}");
    // A feature that makes no curve.
    let message = refused(
        &mut doc,
        projected(json!({"feature": "F2"}), json!({"normal": true})),
    );
    assert!(message.contains("makes no curve"), "{message}");
}
