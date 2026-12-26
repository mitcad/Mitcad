// SPDX-License-Identifier: MIT
//! Contour Flange's options (mitcad#3317) on the mock kernel: a centred
//! wall, Two Sides and Symmetric widths, several chains as bodies of their
//! own, New Component and the refusals. The bent geometry and its Flat
//! Patterns are checked with OCCT by the CLI fixture
//! `sheet_contour_options` and its reopen pass.

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

/// Rules of thickness 2 and a sketch on XY with the chain
/// (0,0)-(40,0)-(40,30)-(70,30) as `c1`, `c4`, `c6`.
fn chain() -> (Document<MockKernel>, FeatureUid, FeatureUid) {
    let mut doc = Document::new(MockKernel::default());
    let rules = json!({"type":"sheet_rules","thickness":2,"bend_radius":3,
        "allowance":{"type":"k_factor","k":0.3},"reference_side":"front",
        "bend_relief":{"type":"rectangular","width":2,"depth":3},
        "corner_relief":{"type":"round","width":2,"depth":3}});
    let rules = doc.add_feature(&def(rules), None).unwrap().uid;
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    for (start, end) in [
        (json!([0, 0]), json!([40, 0])),
        (json!("p3"), json!([40, 30])),
        (json!("p5"), json!([70, 30])),
    ] {
        doc.command(
            &json!({"cmd":"sketch.add_line","sketch":sketch,"start":start,"end":end}).to_string(),
        )
        .unwrap();
    }
    (doc, rules, sketch)
}

fn contour(rules: FeatureUid, sketch: FeatureUid, curves: &[&str], extra: Value) -> Value {
    let mut def = json!({"type":"sheet_contour","rules":rules,"sketch":sketch,"curves":curves,
        "width":50});
    for (key, value) in extra.as_object().unwrap() {
        def[key] = value.clone();
    }
    def
}

fn bounds(doc: &Document<MockKernel>, body: BodyUid) -> ([f64; 3], [f64; 3]) {
    let b = doc.body_shape(body).unwrap().bounds.unwrap();
    (b.min, b.max)
}

#[test]
fn a_centred_wall_has_half_the_thickness_on_each_side_of_the_line() {
    let (mut doc, rules, sketch) = chain();
    let line = contour(rules, sketch, &["c1"], json!({"side":"center"}));
    let uid = doc.add_feature(&def(line), None).unwrap().uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(
        bounds(&doc, BodyUid::new(uid, 0)),
        ([0.0, -1.0, 0.0], [40.0, 1.0, 50.0])
    );
    // Without `side` the material stays right of the line.
    let right = contour(rules, sketch, &["c1"], json!({}));
    doc.edit_feature(uid, &def(right)).unwrap();
    assert_eq!(
        bounds(&doc, BodyUid::new(uid, 0)),
        ([0.0, -2.0, 0.0], [40.0, 0.0, 50.0])
    );
}

#[test]
fn two_sides_and_symmetric_widths_lie_about_the_sketch_plane() {
    let (mut doc, rules, sketch) = chain();
    let two = contour(rules, sketch, &["c1"], json!({"width":30,"width2":10}));
    let uid = doc.add_feature(&def(two), None).unwrap().uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let body = BodyUid::new(uid, 0);
    assert_eq!(bounds(&doc, body), ([0.0, -2.0, -10.0], [40.0, 0.0, 30.0]));
    // Reversed, the 30 runs against the sketch's normal and the 10 along it.
    let turned = contour(
        rules,
        sketch,
        &["c1"],
        json!({"width":30,"width2":10,"reverse":true}),
    );
    doc.edit_feature(uid, &def(turned)).unwrap();
    assert_eq!(bounds(&doc, body), ([0.0, -2.0, -30.0], [40.0, 0.0, 10.0]));
    let symmetric = contour(rules, sketch, &["c1"], json!({"width":40,"symmetric":true}));
    doc.edit_feature(uid, &def(symmetric)).unwrap();
    assert_eq!(bounds(&doc, body), ([0.0, -2.0, -20.0], [40.0, 0.0, 20.0]));
    // Refused: a second width with Symmetric, a negative second width.
    let both = contour(
        rules,
        sketch,
        &["c1"],
        json!({"width":40,"symmetric":true,"width2":5}),
    );
    assert!(doc.edit_feature(uid, &def(both)).is_err());
    let negative = contour(rules, sketch, &["c1"], json!({"width":40,"width2":-5}));
    assert!(doc.edit_feature(uid, &def(negative)).is_err());
}

#[test]
fn chains_apart_are_sheet_bodies_of_their_own() {
    let (mut doc, rules, sketch) = chain();
    // c1 and c6 do not touch: two chains of one line each.
    let two = contour(rules, sketch, &["c1", "c6"], json!({}));
    let uid = doc.add_feature(&def(two), None).unwrap().uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(
        bounds(&doc, BodyUid::new(uid, 0)),
        ([0.0, -2.0, 0.0], [40.0, 0.0, 50.0])
    );
    let second = BodyUid::new(uid, 1);
    assert_eq!(
        bounds(&doc, second),
        ([40.0, 28.0, 0.0], [70.0, 30.0, 50.0])
    );
    // The second chain's panel takes the slots from 1000.
    let state: Value = serde_json::from_str(
        &doc.query(&json!({"query":"sheet_state","body":second}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(state["status"], "valid");
    assert_eq!(
        state["charts"][0]["domain"]["id"]["slot"],
        json!(1000),
        "{}",
        state["charts"][0]["domain"]
    );
    // Chains that meet are refused: c6, then c1 and c4, which ends where
    // c6 starts.
    let meeting = contour(rules, sketch, &["c6", "c1", "c4"], json!({}));
    doc.edit_feature(uid, &def(meeting)).unwrap();
    assert!(matches!(
        doc.status(uid),
        Some(FeatureStatus::Failed(m)) if m.contains("two chains of the contour flange meet")
    ));
}

#[test]
fn new_component_puts_the_sheet_in_a_component_of_its_own() {
    let (mut doc, rules, sketch) = chain();
    let made = contour(rules, sketch, &["c1"], json!({"new_component":true}));
    let uid = doc.add_feature(&def(made), None).unwrap().uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let component = doc.assembly().created_by(uid).unwrap();
    let body = BodyUid::new(uid, 0);
    assert_eq!(doc.body_component(body), Some(component));
    let state: Value = serde_json::from_str(
        &doc.query(&json!({"query":"sheet_state","body":body}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(state["status"], "valid");
    // As a new body again, the component goes.
    let plain = contour(rules, sketch, &["c1"], json!({}));
    doc.edit_feature(uid, &def(plain)).unwrap();
    assert!(doc.assembly().created_by(uid).is_none());
}

/// mitcad#3430: the contour's rules stay in the root while its body goes
/// into the component it makes, its sheet state owned by that component;
/// a Flange added there reads the sheet and its rules, and one added in the
/// root is told the body is another component's. The mock kernel builds no
/// bends and trims no sheet domains (a flange stops there), so the bent
/// contour and the built Flange and Hem are the CLI fixture's
/// (`cli.sheet_contour_options`); here a one-line contour, a flat panel.
#[test]
fn later_sheet_features_work_on_a_new_component_contour() {
    let (mut doc, rules, sketch) = chain();
    let made = contour(rules, sketch, &["c1"], json!({"new_component":true}));
    let uid = doc.add_feature(&def(made), None).unwrap().uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let component = doc.assembly().created_by(uid).unwrap();
    let body = BodyUid::new(uid, 0);
    assert_eq!(doc.body_component(body), Some(component));
    assert_ne!(doc.feature(rules).unwrap().component, component);
    let state: Value = serde_json::from_str(
        &doc.query(&json!({"query":"sheet_state","body":body}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(state["status"], "valid", "{state}");
    assert_eq!(state["owner"], json!(component), "{state}");
    // As a new body again, the component goes; undone, it is back.
    let plain = contour(rules, sketch, &["c1"], json!({}));
    doc.edit_feature(uid, &def(plain)).unwrap();
    assert!(doc.assembly().created_by(uid).is_none());
    doc.undo();
    assert_eq!(doc.assembly().created_by(uid), Some(component));
    // The panel's far end (its rectangle's side at x = 40, slot 51).
    let flange = json!({"type":"sheet_flange","body":body,
        "boundary":{"panel":{"feature":uid,"slot":0},
                    "curve":{"type":"generated","feature":uid,"slot":51}},
        "angle":std::f64::consts::FRAC_PI_2,"length":{"mode":"tangent","value":10},
        "position":"edge"});
    // In the made component it gets past the sheet, its owner and its
    // rules: only an operation the mock kernel lacks (bends, trimming the
    // sheet's domains) may stop it.
    let added = doc
        .add_feature_to(&def(flange.clone()), None, Some(component))
        .unwrap()
        .uid;
    match doc.status(added) {
        Some(FeatureStatus::Ok) => {}
        Some(FeatureStatus::Failed(m)) => {
            assert!(m.contains("the geometry kernel does not support"), "{m:?}")
        }
        other => panic!("{other:?}"),
    }
    // In the root the body is not the feature's own.
    let root = doc.add_feature(&def(flange), None).unwrap().uid;
    match doc.status(root) {
        Some(FeatureStatus::Failed(m)) => {
            assert!(
                m.contains("component") && !m.contains("does not support"),
                "{m:?}"
            )
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_contour_roll_refuses_a_centred_wall() {
    let (mut doc, rules, sketch) = chain();
    doc.command(
        &json!({"cmd":"sketch.add_line","sketch":sketch,"start":[0,-20],"end":[70,-20]})
            .to_string(),
    )
    .unwrap();
    let roll = json!({"type":"sheet_contour_roll","rules":rules,"sketch":sketch,
        "curves":["c1"],"axis":"c8","angle":1.0,"side":"center"});
    let error = doc.add_feature(&def(roll), None).unwrap_err().to_string();
    assert!(error.contains("one side of its profile"), "{error}");
}
