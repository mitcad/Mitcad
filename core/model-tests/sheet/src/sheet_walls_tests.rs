// SPDX-License-Identifier: MIT
//! The walls an Extrude cut leaves in sheet metal (mitcad#3088,
//! `sheet_walls`), independent of OCCT: only a cut chooses them, and the
//! choice, or its absence in a design saved before it, is kept through
//! saving and opening again. The rebuilt walls themselves (square to
//! inclined flanges and across a bend, the Flat Pattern, the cutter's own
//! walls refused for the Flat Pattern) are covered by the CLI fixture
//! `sheet_cut_square_walls`.

use mitcad_model::Document;
use mitcad_model::features::extrude::SheetWalls;
use mitcad_model::features::{FeatureDef, SketchPlane, ValueInput};
use mitcad_model::ids::BodyUid;
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use serde_json::{Value, json};

/// A 40 x 20 face in z in [0, 1] and a 4 x 4 square inside it to cut.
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
    let body = BodyUid::new(uid, 0);
    let holes = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let square = doc
        .add_rectangle(holes, [5.0, 5.0], &num(4.0), &num(4.0))
        .unwrap()
        .region;
    (doc, body, json!([{"sketch":holes,"region":square}]))
}

fn extrusion(profiles: &Value, body: BodyUid, operation: &str) -> Value {
    json!({"type":"extrude","profiles":profiles,
        "extent":{"type":"through_all","both_sides":true},
        "operation":operation,"participants":[body]})
}

fn walls(doc: &Document<MockKernel>, uid: mitcad_model::ids::FeatureUid) -> Option<SheetWalls> {
    match &doc.feature(uid).unwrap().def {
        FeatureDef::Extrude(d) => d.sheet_walls,
        other => panic!("an extrusion, not {other:?}"),
    }
}

#[test]
fn only_a_cut_chooses_its_walls_in_sheet_metal() {
    let (mut doc, body, profiles) = fixture();
    let mut join = extrusion(&profiles, body, "join");
    join["sheet_walls"] = json!("square");
    let refused = doc.add_feature(&def(join), None).unwrap_err().to_string();
    assert!(
        refused.contains("only a cut chooses the walls it leaves in sheet metal"),
        "{refused}"
    );
    let mut cut = extrusion(&profiles, body, "cut");
    cut["sheet_walls"] = json!("sideways");
    // Walls it does not know are no definition at all.
    let unknown = serde_json::from_value::<FeatureDef<ValueInput>>(cut)
        .unwrap_err()
        .to_string();
    assert!(unknown.contains("unknown variant `sideways`"), "{unknown}");
}

#[test]
fn the_walls_chosen_are_kept_through_saving_and_opening_again() {
    let (mut doc, body, profiles) = fixture();
    let mut square = extrusion(&profiles, body, "cut");
    square["sheet_walls"] = json!("square");
    let first = doc.add_feature(&def(square), None).unwrap().uid;
    let mut cutter = extrusion(&profiles, body, "cut");
    cutter["sheet_walls"] = json!("cutter");
    let second = doc.add_feature(&def(cutter), None).unwrap().uid;
    // A cut saved before the choice names none: it stays without one.
    let before = doc
        .add_feature(&def(extrusion(&profiles, body, "cut")), None)
        .unwrap()
        .uid;
    assert_eq!(walls(&doc, first), Some(SheetWalls::Square));
    assert_eq!(walls(&doc, second), Some(SheetWalls::Cutter));
    assert_eq!(walls(&doc, before), None);
    let saved = doc.to_json();
    let reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(walls(&reopened, first), Some(SheetWalls::Square));
    assert_eq!(walls(&reopened, second), Some(SheetWalls::Cutter));
    assert_eq!(walls(&reopened, before), None);
    for uid in [first, second, before] {
        assert_eq!(
            reopened.feature(uid).unwrap().def,
            doc.feature(uid).unwrap().def
        );
    }
    // The file writes the choice by its name, and nothing without one.
    assert!(
        saved.contains("\"sheet_walls\": \"square\"")
            || saved.contains("\"sheet_walls\":\"square\"")
    );
    assert!(
        saved.contains("\"sheet_walls\": \"cutter\"")
            || saved.contains("\"sheet_walls\":\"cutter\"")
    );
    // An edit to the other walls is the feature's new choice.
    let mut edited = extrusion(&profiles, body, "cut");
    edited["sheet_walls"] = json!("cutter");
    doc.edit_feature(first, &def(edited)).unwrap();
    assert_eq!(walls(&doc, first), Some(SheetWalls::Cutter));
}
