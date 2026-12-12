// SPDX-License-Identifier: MIT
//! Blind rivet nut holes (mitcad#4346): the `hole_sizes` query's rivet
//! nuts (M4 to M10: the mounting hole, the body, the flat and reduced
//! heads, the grips) and a hole that takes its diameter from them, with the
//! mock kernel.

use serde_json::{Value, json};

use mitcad_model::features::hole_sizes;
use mitcad_model::test_support::{Block, block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, FeatureUid};
use mitcad_model_api::DocumentApi;

const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn size(doc: &Document<MockKernel>, size: &str) -> Value {
    let answer = query(doc, json!({"query": "hole_sizes", "size": size}));
    assert_eq!(answer["sizes"].as_array().unwrap().len(), 1, "{answer}");
    answer["sizes"][0].clone()
}

/// A hole into the block's top at (30, 20) with `fields`.
fn hole(fields: Value) -> Value {
    let mut value = json!({"type": "hole",
        "placement": {"type": "face", "body": "F2.b0", "face": TOP, "points": [[30, 20, 20]]}});
    for (key, field) in fields.as_object().unwrap() {
        value[key] = field.clone();
    }
    value
}

fn add(b: &mut Block, value: Value) -> FeatureUid {
    let uid = b.doc.add_feature(&def(value), None).unwrap().uid;
    assert_eq!(b.doc.status(uid), Some(&FeatureStatus::Ok));
    uid
}

/// The last hole the kernel was asked for.
fn hole_spec(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|spec| spec.starts_with("hole "))
        .cloned()
        .unwrap_or_default()
}

#[test]
fn the_query_gives_each_size_its_rivet_nut() {
    let b = block();
    let m5 = size(&b.doc, "M5");
    assert_eq!(
        m5["rivet_nut"],
        json!({"hole": 7.0, "body": 7.0,
               "flat_head": {"diameter": 10.0, "height": 1.0},
               "reduced_head": {"diameter": 8.0, "height": 0.6},
               "grips": [{"name": "0.5-3", "min": 0.5, "max": 3.0, "length": 11.5},
                         {"name": "3-5.5", "min": 3.0, "max": 5.5, "length": 14.0}]})
    );
    // Every size of the rivet nuts has its mounting hole; M3 and M12 none.
    for (name, hole) in [
        ("M4", 6.0),
        ("M5", 7.0),
        ("M6", 9.0),
        ("M8", 11.0),
        ("M10", 13.0),
    ] {
        assert_eq!(
            size(&b.doc, name)["rivet_nut"]["hole"],
            json!(hole),
            "{name}"
        );
    }
    assert!(size(&b.doc, "M3").get("rivet_nut").is_none());
    assert!(size(&b.doc, "M12").get("rivet_nut").is_none());
    let all = query(&b.doc, json!({"query": "hole_sizes"}));
    assert!(
        all["standards"]["rivet_nut"]
            .as_str()
            .unwrap()
            .contains("rivet nuts"),
        "{all}"
    );
}

#[test]
fn a_rivet_nut_hole_takes_its_diameter_from_the_size() {
    // The hole the Hole panel's Rivet Nut makes: M5's 7 mm mounting hole
    // through a 2 mm wall, its size named.
    let mut b = block();
    let hole_m5 = size(&b.doc, "M5")["rivet_nut"]["hole"].clone();
    let uid = add(
        &mut b,
        hole(json!({"diameter": hole_m5, "flat": true,
            "extent": {"type": "distance", "depth": 2},
            "rivet_nut": {"size": "M5"}})),
    );
    let spec = hole_spec(&b.doc);
    assert!(spec.contains("diameter 7.000000 Simple"), "{spec}");
    let saved = query(&b.doc, json!({"query": "feature", "uid": uid}))["def"].clone();
    assert_eq!(saved["rivet_nut"], json!({"size": "M5"}), "{saved}");
    // A hole without it writes none.
    let plain = add(
        &mut b,
        hole(json!({"diameter": 5, "extent": {"type": "distance", "depth": 2}})),
    );
    let saved = query(&b.doc, json!({"query": "feature", "uid": plain}))["def"].clone();
    assert!(saved.get("rivet_nut").is_none(), "{saved}");

    // Refused: a size without a rivet nut, and a rivet nut hole with a
    // thread, an insert or a counterbore.
    for (fields, expected) in [
        (
            json!({"rivet_nut": {"size": "M3"}}),
            "no rivet nut for the screw size M3: the sizes are M4, M5, M6, M8, M10",
        ),
        (
            json!({"rivet_nut": {"size": "M5"}, "thread": {"designation": "M5x0.8", "class": "6H"}}),
            "a rivet nut's hole has no thread",
        ),
        (
            json!({"rivet_nut": {"size": "M5"}, "insert": {"size": "M5"}}),
            "a rivet nut's hole has no thread, clearance size, press fit or insert",
        ),
        (
            json!({"rivet_nut": {"size": "M5"},
                   "kind": {"type": "counterbore", "diameter": 12, "depth": 1}}),
            "a rivet nut's hole is a simple hole",
        ),
    ] {
        let mut value = hole(json!({"diameter": 7, "extent": {"type": "distance", "depth": 2}}));
        for (key, field) in fields.as_object().unwrap() {
            value[key] = field.clone();
        }
        let error = b
            .doc
            .add_feature(&def(value.clone()), None)
            .err()
            .unwrap_or_else(|| panic!("{value} was accepted"))
            .to_string();
        assert!(error.contains(expected), "'{expected}' not in '{error}'");
    }
}

#[test]
fn a_tube_wall_takes_the_rivet_nut_that_grips_it() {
    // The size choice Mount Component makes for a tube's first wall: a
    // 40x40x2 tube's 2 mm wall takes M5's 0.5 to 3 mm grip (the library
    // row `M5 0.5-3 Steel`); an 8 mm wall is refused in words.
    let m5 = hole_sizes::rivet_nut("M5").unwrap();
    let grip = m5.grip_for(2.0).unwrap();
    assert_eq!(
        m5.row(&grip, hole_sizes::RivetNutMaterial::Steel),
        "M5 0.5-3 Steel"
    );
    assert_eq!(m5.screw_reach(hole_sizes::RivetNutHead::Flat, &grip), 12.5);
    let refused = m5.grip_for(8.0).unwrap_err();
    assert!(
        refused.starts_with("the wall is too thick for a rivet nut M5"),
        "{refused}"
    );
}
