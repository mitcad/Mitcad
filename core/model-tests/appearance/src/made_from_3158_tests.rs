// SPDX-License-Identifier: MIT
//! The new bodies a pattern or a mirror of features makes take the
//! material and appearance of the body the patterned feature made
//! (mitcad#3158, the follow-up of mitcad#3103) with the mock kernel: a
//! Rectangular Pattern of a New Body extrude, computed Adjust and
//! Identical, a copy given a material of its own through an edit of the
//! pattern and a change of the board, and a Mirror of the extrude.

use serde_json::{Value, json};

use mitcad_model::ids::BodyUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, MaterialSource};
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn bodies(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .clone()
}

/// The `bodies` query's entry of a body.
fn body(doc: &Document<MockKernel>, uid: &str) -> Value {
    bodies(doc)
        .into_iter()
        .find(|b| b["uid"] == uid)
        .unwrap_or_else(|| panic!("no body {uid}"))
}

/// The bodies other than the board.
fn copies(doc: &Document<MockKernel>) -> Vec<String> {
    bodies(doc)
        .iter()
        .map(|b| b["uid"].as_str().unwrap().to_owned())
        .filter(|uid| uid != "F2.b0")
        .collect()
}

fn uid(text: &str) -> BodyUid {
    text.parse().unwrap()
}

/// A board, 20 x 20 x 20 (F2.b0, made by the extrude F2), on a rectangle
/// on XY, of Wood - Oak painted red.
fn oak_board() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "set_body_material", "uid": "F2.b0", "material": "wood_oak"},
            {"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "paint_red"},
        ]),
    );
    doc
}

/// A Rectangular Pattern of the extrude F2 along x, 30 mm apart: copies
/// that touch nothing, new bodies.
fn feature_pattern(quantity: u32, compute: &str) -> Value {
    json!({"type": "rectangular_pattern",
           "objects": {"type": "features", "features": ["F2"]},
           "direction1": {"axis": {"type": "origin", "axis": "x"},
                          "quantity": quantity, "distance": 30},
           "distance_type": "spacing", "compute": compute})
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    let added = command(doc, json!({"cmd": "add_feature", "def": def}));
    added["uid"].as_str().unwrap().to_owned()
}

/// Every copy shows and weighs as the oak board.
fn assert_copies_follow_the_board(doc: &Document<MockKernel>, what: &str) {
    let copies = copies(doc);
    assert!(!copies.is_empty(), "{what}: no copies");
    for copy in &copies {
        let listed = body(doc, copy);
        assert_eq!(listed["made_from"], "F2.b0", "{what}: {listed}");
        assert_eq!(listed["material"], "wood_oak", "{what}: {listed}");
        assert_eq!(listed["appearance"], "paint_red", "{what}: {listed}");
        let material = query(doc, json!({"query": "body_material", "body": copy}));
        assert_eq!(material["id"], "wood_oak", "{what}: {material}");
        assert_eq!(material["made_from"], "F2.b0", "{what}: {material}");
        let (made_of, source) = doc.body_material(uid(copy), None);
        assert_eq!(made_of.id, "wood_oak", "{what}");
        assert_eq!(source, MaterialSource::Body, "{what}");
        assert_eq!(
            made_of.density,
            doc.material("wood_oak").unwrap().density,
            "{what}"
        );
        // Nothing is written into the copy's own attributes.
        assert!(doc.body_attributes(uid(copy)).is_default(), "{what}");
    }
}

#[test]
fn a_pattern_of_a_new_body_feature_copies_its_material_and_look() {
    for compute in ["adjust", "identical"] {
        let mut doc = oak_board();
        add(&mut doc, feature_pattern(3, compute));
        assert_eq!(copies(&doc).len(), 2, "{compute}: {:?}", copies(&doc));
        assert_copies_follow_the_board(&doc, compute);
        // The properties give the copies the board's density.
        doc.kernel().physical.set(true);
        let properties = query(&doc, json!({"query": "properties"}));
        let listed = properties["bodies"].as_array().unwrap();
        assert_eq!(listed.len(), 3, "{compute}: {properties}");
        for b in listed {
            assert_eq!(b["material"], "wood_oak", "{compute}: {properties}");
            assert_eq!(
                b["density"], listed[0]["density"],
                "{compute}: {properties}"
            );
        }
    }
}

#[test]
fn a_copy_of_a_feature_given_its_own_material_keeps_it() {
    let mut doc = oak_board();
    let feature = add(&mut doc, feature_pattern(3, "adjust"));
    let copies = copies(&doc);
    let own = copies.last().unwrap().clone();
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": own, "material": "pla"}),
    );
    let listed = body(&doc, &own);
    assert_eq!(listed["material"], "pla", "{listed}");
    // Its appearance set by hand still comes from the board.
    assert_eq!(listed["appearance"], "paint_red", "{listed}");
    // Its own material, and what the Material tool's Default gives it.
    assert!(listed.get("material_from").is_none(), "{listed}");
    assert_eq!(listed["default_material"], "wood_oak", "{listed}");
    assert_eq!(listed["default_material_from"], "F2.b0", "{listed}");
    let following = body(&doc, &copies[0]);
    assert_eq!(following["material_from"], "F2.b0", "{following}");
    assert_eq!(following["default_material"], "wood_oak", "{following}");
    // The board's own: nothing to take.
    let board = body(&doc, "F2.b0");
    assert!(board.get("material_from").is_none(), "{board}");
    assert!(board.get("default_material").is_none(), "{board}");
    // An edit of the pattern to more copies keeps it; the others follow
    // the board.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": feature, "def": feature_pattern(4, "adjust")}),
    );
    assert_eq!(self::copies(&doc).len(), 3, "{:?}", self::copies(&doc));
    assert_eq!(body(&doc, &own)["material"], "pla");
    for other in self::copies(&doc).iter().filter(|c| **c != own) {
        assert_eq!(body(&doc, other)["material"], "wood_oak", "{other}");
    }
    let other = &copies[0];
    // A later change of the board changes the copy that follows it.
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F2.b0", "material": "abs"}),
    );
    assert_eq!(body(&doc, other)["material"], "abs");
    assert_eq!(body(&doc, &own)["material"], "pla");
}

#[test]
fn a_mirror_of_a_new_body_feature_copies_its_material_and_look() {
    let mut doc = oak_board();
    add(
        &mut doc,
        json!({"type": "mirror", "objects": {"type": "features", "features": ["F2"]},
               "plane": {"type": "fixed", "origin": [30, 0, 0], "normal": [1, 0, 0]}}),
    );
    assert_eq!(copies(&doc).len(), 1, "{:?}", copies(&doc));
    assert_copies_follow_the_board(&doc, "mirror");
}
