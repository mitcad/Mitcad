// SPDX-License-Identifier: MIT
//! Sheet Cut projected along the sketch's normal (mitcad#6262), independent
//! of OCCT: the definition's inputs and refusals and its round trip. The
//! cut itself is covered by the CLI tests `cli.sheet_cut_projected`,
//! `_bends` and `_beside`, its decisions by the unit tests of
//! `sheet/rederive_projected.rs`.

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::BodyUid;
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use serde_json::{Value, json};

/// A 40 x 20 face and a sketch of two rectangles on XY.
fn fixture() -> (Document<MockKernel>, BodyUid, Value) {
    let mut doc = Document::new(MockKernel::default());
    let rules = json!({"type":"sheet_rules","thickness":1,"bend_radius":2,
        "allowance":{"type":"k_factor","k":0.4},"reference_side":"front",
        "bend_relief":{"type":"round","width":1,"depth":3},
        "corner_relief":{"type":"rectangular","width":1,"depth":3}});
    let rules = doc.add_feature(&def(rules), None).unwrap().uid;
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(40.0), &num(20.0))
        .unwrap()
        .region;
    let face =
        json!({"type":"sheet_face","rules":rules,"profiles":[{"sketch":sketch,"region":region}]});
    let uid = doc.add_feature(&def(face), None).unwrap().uid;
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [5.0, 5.0], &num(4.0), &num(4.0))
        .unwrap()
        .region;
    let profile = json!({"sketch":sketch,"region":region});
    (doc, BodyUid::new(uid, 0), profile)
}

fn projected(body: BodyUid, profile: &Value) -> Value {
    json!({"type":"sheet_cut","body":body,"mode":"projected","surface":"middle",
        "extent":{"type":"distance","distance":8},"flip":true,"profiles":[profile]})
}

#[test]
fn a_projected_cut_is_saved_with_its_surface_and_sweep() {
    let (mut doc, body, profile) = fixture();
    // Whatever the mock kernel makes of the sweep, the definition stays.
    let uid = doc
        .add_feature(&def(projected(body, &profile)), None)
        .unwrap()
        .uid;
    let reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    let kept = &reopened.feature(uid).unwrap().def;
    assert_eq!(kept, &doc.feature(uid).unwrap().def);
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let saved = saved["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == "sheet_cut")
        .unwrap();
    assert_eq!(saved["mode"], "projected");
    assert_eq!(saved["surface"], "middle");
    assert_eq!(saved["flip"], true);
    assert_eq!(saved["extent"]["type"], "distance");
}
