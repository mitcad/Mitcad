// SPDX-License-Identifier: MIT
//! An airfoil and an open sketch block (mitcad#6909), through the JSON api:
//! Finish Block refuses an airfoil drawn while the block was open, in place
//! or in a sketch of its own, and the block stays open; made ordinary
//! geometry it goes into the block and moves with the instance. An airfoil
//! that the sketch had before stays the sketch's, also when a change of its
//! values drew more of it meanwhile.

use serde_json::{Value, json};

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

fn sketch(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "sketch", "uid": uid}))
}

fn entity<'a>(s: &'a Value, id: &Value) -> &'a Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == *id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

/// Where the points of `s` are, with their ids.
fn places(s: &Value) -> Vec<(Value, [f64; 2])> {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "point")
        .map(|e| {
            let at = [e["at"][0].as_f64().unwrap(), e["at"][1].as_f64().unwrap()];
            (e["id"].clone(), at)
        })
        .collect()
}

#[track_caller]
fn solves(doc: &Document<MockKernel>) {
    let uid = "F1".parse().unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
}

/// Finish Block refused in words, with the block still open and the design
/// as it was.
#[track_caller]
fn finish_is_refused(doc: &mut Document<MockKernel>) {
    let before = doc.to_json();
    let error = doc
        .command(&json!({"cmd": "finish_sketch_block"}).to_string())
        .expect_err("an airfoil in the block")
        .to_string();
    assert!(
        error.contains(
            "an airfoil cannot go into a block: delete it, or make it ordinary geometry first \
             (Convert to Unlinked Sketch Geometry)"
        ),
        "{error}"
    );
    assert_eq!(doc.to_json(), before);
    assert_eq!(
        query(doc, json!({"query": "sketch_blocks"}))["open"]["block"],
        1
    );
}

/// The one block's number of points and curves.
fn block_size(doc: &Document<MockKernel>) -> u64 {
    query(doc, json!({"query": "sketch_blocks"}))["blocks"][0]["entities"]
        .as_u64()
        .unwrap()
}

/// Sketch F1 with an instance of block Rib, a line, and the instance.
fn rib(doc: &mut Document<MockKernel>) -> Value {
    let line = command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [2, -25], "end": [12, -25]}),
    )["made"][0]
        .clone();
    command(
        doc,
        json!({"cmd": "add_sketch_block", "sketch": "F1", "items": [line], "name": "Rib"}),
    )["instance"]
        .clone()
}

fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    doc
}

#[test]
fn an_airfoil_drawn_in_a_block_open_in_place_goes_in_as_ordinary_geometry_only() {
    let mut doc = design();
    let instance = rib(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "edit_sketch_block", "block": "Rib", "sketch": "F1", "instance": instance}),
    );
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.airfoil", "sketch": "F1", "designation": "2412", "chord": 100}),
    );
    let airfoil = &made["airfoil"];
    finish_is_refused(&mut doc);

    // The way out that the refusal names.
    command(
        &mut doc,
        json!({"cmd": "sketch.convert_projected", "sketch": "F1",
               "entities": [airfoil["upper"]]}),
    );
    command(&mut doc, json!({"cmd": "finish_sketch_block"}));
    solves(&doc);
    let s = sketch(&doc, "F1");
    assert_eq!(s["blocks"][0]["open"], false);
    assert_eq!(s["dof"], 3, "the instance's place and turn");
    let members = s["blocks"][0]["entities"].clone();
    for name in ["upper", "lower", "trailing_edge", "chord", "quarter_chord"] {
        assert!(
            members.as_array().unwrap().contains(&airfoil[name]),
            "{name} is not in {members}"
        );
    }

    // The whole instance, as a click on it selects it.
    let before = places(&s);
    command(
        &mut doc,
        json!({"cmd": "sketch.move", "sketch": "F1", "entities": members, "by": [15, -5]}),
    );
    solves(&doc);
    let moved = sketch(&doc, "F1");
    for (id, was) in &before {
        let at = &entity(&moved, id)["at"];
        let off = [
            at[0].as_f64().unwrap() - was[0] - 15.0,
            at[1].as_f64().unwrap() - was[1] + 5.0,
        ];
        assert!(off[0].hypot(off[1]) < 1e-6, "{id}: {at}, was {was:?}");
    }
}

#[test]
fn an_airfoil_drawn_in_a_blocks_own_sketch_is_refused_and_can_be_deleted() {
    let mut doc = design();
    rib(&mut doc);
    let size = block_size(&doc);
    let own = command(
        &mut doc,
        json!({"cmd": "edit_sketch_block", "block": "Rib"}),
    )["sketch"]
        .clone();
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.airfoil", "sketch": own, "designation": "0012"}),
    );
    finish_is_refused(&mut doc);

    // The other way out.
    command(
        &mut doc,
        json!({"cmd": "sketch.remove", "sketch": own, "items": [made["airfoil"]["upper"]]}),
    );
    command(&mut doc, json!({"cmd": "finish_sketch_block"}));
    solves(&doc);
    assert_eq!(block_size(&doc), size);
}

#[test]
fn an_airfoil_beside_the_open_block_stays_the_sketchs() {
    let mut doc = design();
    let instance = rib(&mut doc);
    let size = block_size(&doc);
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.airfoil", "sketch": "F1", "designation": "2412",
               "trailing_edge": {"type": "sharp"}}),
    );
    let airfoil = made["airfoil"]["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "edit_sketch_block", "block": "Rib", "sketch": "F1", "instance": instance}),
    );
    // Its trailing edge's line and the lower surface's end are made while
    // the block is open.
    let edited = command(
        &mut doc,
        json!({"cmd": "sketch.edit_airfoil", "sketch": "F1", "airfoil": airfoil,
               "trailing_edge": {"type": "custom", "thickness": 1}}),
    );
    let edge = edited["airfoil"]["trailing_edge"].clone();
    assert!(edge.is_string(), "{edited}");
    command(&mut doc, json!({"cmd": "finish_sketch_block"}));
    solves(&doc);
    assert_eq!(block_size(&doc), size, "the block has only its line");
    let s = sketch(&doc, "F1");
    assert_eq!(s["airfoils"][0]["id"], airfoil);
    assert_eq!(s["airfoils"][0]["trailing_edge"], edge);
    let members = s["blocks"][0]["entities"].as_array().unwrap();
    assert!(!members.contains(&edge), "{edge} is in {members:?}");
}

/// The trailing edge that such an airfoil got while the block was open is
/// not the block's, and so an offset of it goes in as a plain line, tied to
/// nothing beside the block (mitcad#7073).
#[test]
fn an_offset_of_the_new_trailing_edge_beside_the_open_block_is_untied_from_it() {
    let mut doc = design();
    let instance = rib(&mut doc);
    let size = block_size(&doc);
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.airfoil", "sketch": "F1", "designation": "2412",
               "trailing_edge": {"type": "sharp"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_sketch_block", "block": "Rib", "sketch": "F1", "instance": instance}),
    );
    let edited = command(
        &mut doc,
        json!({"cmd": "sketch.edit_airfoil", "sketch": "F1", "airfoil": made["airfoil"]["id"],
               "trailing_edge": {"type": "custom", "thickness": 1}}),
    );
    let edge = edited["airfoil"]["trailing_edge"].clone();
    let beside = command(
        &mut doc,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": [edge], "distance": 3}),
    )["made"][0]
        .clone();
    command(&mut doc, json!({"cmd": "finish_sketch_block"}));
    solves(&doc);
    assert_eq!(block_size(&doc), size + 3, "the offset's line and its ends");
    let s = sketch(&doc, "F1");
    assert_eq!(s["offsets"], json!([]));
    assert_eq!(s["dimensions"], json!([]));
    let members = s["blocks"][0]["entities"].as_array().unwrap();
    assert!(members.contains(&beside), "{beside} is not in {members:?}");
    assert!(!members.contains(&edge), "{edge} is in {members:?}");
}
