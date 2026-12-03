// SPDX-License-Identifier: MIT
//! New bodies made from a body take its material and appearance
//! (mitcad#3103) with the mock kernel: a Rectangular Pattern's copies of a
//! wooden board, of a body with an appearance of its own and of two
//! sources with different materials; a copy's own material through an
//! edit of the pattern, a save and a reopen, a larger count and a later
//! change of the source; Move/Copy's copies and Split Body's pieces.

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

/// The `bodies` query's entry of a body.
fn body(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["uid"] == uid)
        .cloned()
        .unwrap_or_else(|| panic!("no body {uid}"))
}

fn uids(doc: &Document<MockKernel>) -> Vec<String> {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["uid"].as_str().unwrap().to_owned())
        .collect()
}

fn uid(text: &str) -> BodyUid {
    text.parse().unwrap()
}

/// A material's default appearance, as the `materials` query lists it.
fn look_of(doc: &Document<MockKernel>, material: &str) -> Value {
    query(doc, json!({"query": "materials"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == material)
        .map(|m| m["appearance"].clone())
        .unwrap_or_else(|| panic!("no material {material}"))
}

fn set_material(doc: &mut Document<MockKernel>, body: &str, material: Value) {
    command(
        doc,
        json!({"cmd": "set_body_material", "uid": body, "material": material}),
    );
}

/// A narrow board, 20 x 20 x 20 (F2.b0), on a rectangle on XY.
fn board() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    doc
}

/// A Rectangular Pattern of bodies along x, 30 mm apart, as a definition.
fn pattern(bodies: &[&str], quantity: u32) -> Value {
    json!({"type": "rectangular_pattern",
           "objects": {"type": "bodies", "bodies": bodies},
           "direction1": {"axis": {"type": "origin", "axis": "x"},
                          "quantity": quantity, "distance": 30},
           "distance_type": "spacing"})
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    let added = command(doc, json!({"cmd": "add_feature", "def": def}));
    added["uid"].as_str().unwrap().to_owned()
}

#[test]
fn a_pattern_copies_the_source_material_and_its_look() {
    let mut doc = board();
    set_material(&mut doc, "F2.b0", json!("wood_oak"));
    let oak = look_of(&doc, "wood_oak");
    assert!(oak.is_string(), "{oak}");
    add(&mut doc, pattern(&["F2.b0"], 3));
    assert_eq!(uids(&doc), ["F2.b0", "F3.b0", "F3.b1"]);
    for copy in ["F3.b0", "F3.b1"] {
        let listed = body(&doc, copy);
        assert_eq!(listed["material"], "wood_oak", "{listed}");
        assert_eq!(listed["appearance"], oak, "{listed}");
        assert_eq!(listed["made_from"], "F2.b0", "{listed}");
        assert!(listed.get("appearance_set_by_hand").is_none(), "{listed}");
        // Its material, as the Material tool and the masses read it.
        let material = query(&doc, json!({"query": "body_material", "body": copy}));
        assert_eq!(material["id"], "wood_oak", "{material}");
        assert_eq!(material["source"], "body", "{material}");
        assert_eq!(material["made_from"], "F2.b0", "{material}");
        let (made_of, source) = doc.body_material(uid(copy), None);
        assert_eq!(made_of.id, "wood_oak");
        assert_eq!(source, MaterialSource::Body);
        assert_eq!(made_of.density, doc.material("wood_oak").unwrap().density);
        assert_eq!(doc.body_look(uid(copy), None), oak.as_str());
        // Nothing is written into the copy's own attributes.
        assert!(doc.body_attributes(uid(copy)).is_default());
    }
    // The source itself is unchanged.
    let source = body(&doc, "F2.b0");
    assert_eq!(source["material"], "wood_oak");
    assert!(source.get("made_from").is_none(), "{source}");
    // The properties give the copies the board's density.
    doc.kernel().measures.set(true);
    doc.kernel().physical.set(true);
    let properties = query(&doc, json!({"query": "properties"}));
    let listed = properties["bodies"].as_array().unwrap();
    assert_eq!(listed.len(), 3, "{properties}");
    for b in listed {
        assert_eq!(b["material"], "wood_oak", "{properties}");
        assert_eq!(b["density"], listed[0]["density"], "{properties}");
    }
}

#[test]
fn a_body_appearance_carries_over_on_its_own() {
    let mut doc = board();
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "paint_red"}),
    );
    add(&mut doc, pattern(&["F2.b0"], 2));
    let copy = body(&doc, "F3.b0");
    assert_eq!(copy["appearance"], "paint_red", "{copy}");
    // No material anywhere: the copy has none either.
    assert!(copy.get("material").is_none(), "{copy}");
    // Set by hand on the source, so on the copy too.
    assert_eq!(copy["appearance_set_by_hand"], true, "{copy}");
    assert_eq!(
        doc.body_material(uid("F3.b0"), None).1,
        MaterialSource::Default
    );
    // A material on the copy keeps the source's appearance set by hand
    // (unless asked to replace it), as it would on the source.
    set_material(&mut doc, "F3.b0", json!("pla"));
    let copy = body(&doc, "F3.b0");
    assert_eq!(copy["material"], "pla", "{copy}");
    assert_eq!(copy["appearance"], "paint_red", "{copy}");
}

#[test]
fn each_copy_takes_its_own_source() {
    let mut doc = board();
    // A second body (F4.b0) beside the board.
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 40], "width": 10, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
        ]),
    );
    set_material(&mut doc, "F2.b0", json!("wood_oak"));
    set_material(&mut doc, "F4.b0", json!("abs"));
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": "F4.b0", "appearance": "paint_red"}),
    );
    let feature = add(&mut doc, pattern(&["F2.b0", "F4.b0"], 2));
    let from_board = body(&doc, &format!("{feature}.b0"));
    let from_second = body(&doc, &format!("{feature}.b1"));
    assert_eq!(from_board["made_from"], "F2.b0", "{from_board}");
    assert_eq!(from_board["material"], "wood_oak", "{from_board}");
    assert_eq!(from_board["appearance"], look_of(&doc, "wood_oak"));
    assert_eq!(from_second["made_from"], "F4.b0", "{from_second}");
    assert_eq!(from_second["material"], "abs", "{from_second}");
    assert_eq!(from_second["appearance"], "paint_red", "{from_second}");
}

#[test]
fn a_copy_keeps_its_own_material_and_follows_the_source_otherwise() {
    let mut doc = board();
    set_material(&mut doc, "F2.b0", json!("wood_oak"));
    let feature = add(&mut doc, pattern(&["F2.b0"], 3));
    let pla = look_of(&doc, "pla");
    set_material(&mut doc, "F3.b1", json!("pla"));
    let own = body(&doc, "F3.b1");
    assert_eq!(own["material"], "pla", "{own}");
    assert_eq!(own["appearance"], pla, "{own}");
    assert!(own.get("made_from").is_none(), "{own}");
    // An edit of the pattern to more copies: the copy's own stays, the new
    // copy takes the source's.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": feature, "def": pattern(&["F2.b0"], 4)}),
    );
    assert_eq!(uids(&doc), ["F2.b0", "F3.b0", "F3.b1", "F3.b2"]);
    assert_eq!(body(&doc, "F3.b1")["material"], "pla");
    assert_eq!(body(&doc, "F3.b0")["material"], "wood_oak");
    assert_eq!(body(&doc, "F3.b2")["material"], "wood_oak");
    assert_eq!(body(&doc, "F3.b2")["made_from"], "F2.b0");
    // Saved and opened again: the same.
    let saved = doc.to_json();
    let mut doc = Document::from_json(&saved, MockKernel::default()).unwrap();
    // An opened design has its bodies once it is recomputed.
    doc.recompute();
    assert_eq!(uids(&doc), ["F2.b0", "F3.b0", "F3.b1", "F3.b2"]);
    assert_eq!(body(&doc, "F3.b1")["material"], "pla");
    assert_eq!(body(&doc, "F3.b1")["appearance"], pla);
    assert_eq!(body(&doc, "F3.b0")["material"], "wood_oak");
    assert_eq!(body(&doc, "F3.b2")["appearance"], look_of(&doc, "wood_oak"));
    // Nothing was written into the copies that follow the source.
    assert!(doc.body_attributes(uid("F3.b0")).is_default());
    // A later change of the source changes the copies that follow it.
    set_material(&mut doc, "F2.b0", json!("abs"));
    let abs = look_of(&doc, "abs");
    for copy in ["F3.b0", "F3.b2"] {
        assert_eq!(body(&doc, copy)["material"], "abs");
        assert_eq!(body(&doc, copy)["appearance"], abs);
    }
    assert_eq!(body(&doc, "F3.b1")["material"], "pla");
    // Its own material cleared, the copy takes the source's again.
    set_material(&mut doc, "F3.b1", Value::Null);
    let cleared = body(&doc, "F3.b1");
    assert_eq!(cleared["material"], "abs", "{cleared}");
    assert_eq!(cleared["appearance"], abs, "{cleared}");
    assert_eq!(cleared["made_from"], "F2.b0", "{cleared}");
    assert!(doc.body_attributes(uid("F3.b1")).is_default());
}

#[test]
fn copies_of_move_copy_and_pieces_of_a_split_take_their_body() {
    let mut doc = board();
    set_material(&mut doc, "F2.b0", json!("wood_oak"));
    let moved = add(
        &mut doc,
        json!({"type": "move", "bodies": ["F2.b0"], "copy": true,
               "transform": {"type": "translate_xyz", "x": 0, "y": 30, "z": 0}}),
    );
    let copy = body(&doc, &format!("{moved}.b0"));
    assert_eq!(copy["material"], "wood_oak", "{copy}");
    assert_eq!(copy["made_from"], "F2.b0", "{copy}");
    // A copy of the copy follows the chain back to the board.
    let again = add(
        &mut doc,
        json!({"type": "move", "bodies": [format!("{moved}.b0")], "copy": true,
               "transform": {"type": "translate_xyz", "x": 0, "y": 30, "z": 0}}),
    );
    let second = body(&doc, &format!("{again}.b0"));
    assert_eq!(second["material"], "wood_oak", "{second}");
    assert_eq!(second["made_from"], format!("{moved}.b0"), "{second}");

    // Split Body: the piece with an id of its own is made of the body.
    let mut doc = Document::new(MockKernel::default());
    let kernel = doc.kernel();
    kernel.box_faces.set(true);
    kernel.measures.set(true);
    kernel.split_bounds.set(true);
    kernel.copies_by_bounds.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 30, "width": 20, "height": 10, "operation": "new_body"}}),
    );
    set_material(&mut doc, "F1.b0", json!("wood_oak"));
    add(
        &mut doc,
        json!({"type": "split_body", "bodies": ["F1.b0"], "tool": "yz", "offset": 10}),
    );
    let bodies = uids(&doc);
    assert_eq!(bodies.len(), 2, "{bodies:?}");
    let piece = bodies.iter().find(|b| *b != "F1.b0").unwrap();
    let listed = body(&doc, piece);
    assert_eq!(listed["material"], "wood_oak", "{listed}");
    assert_eq!(listed["appearance"], look_of(&doc, "wood_oak"), "{listed}");
    assert_eq!(listed["made_from"], "F1.b0", "{listed}");
}
