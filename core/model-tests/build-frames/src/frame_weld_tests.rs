// SPDX-License-Identifier: MIT
//! All the welds of a frame at once (mitcad#7286) with the mock kernel, on
//! tubes 40 x 40 x 3 along sketch lines (`steel.rs`): a corner gets a
//! fillet and flush ends a groove, sized from the 3 mm wall or as given,
//! together one folded timeline group and one undo step; a pair welded
//! already and the two sides of a bolted joint are left alone and counted;
//! a pair that cannot be welded is listed with the reason, the others are
//! made; the plates of the members are welded with them. The welds of a
//! real frame are measured in `cli.build_frame_plates`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::BodyUid;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::steel::*;
use mitcad_model_tests_support::test_library::*;

fn weld(doc: &mut Document<MockKernel>, fields: Value) -> Result<Value, String> {
    run(doc, "build_weld_frame", fields)
}

fn welds(doc: &Document<MockKernel>) -> usize {
    count(doc, |f| matches!(f, FeatureDef::Weld(_)))
}

/// The kinds of an answer's welds, sorted.
fn kinds(answer: &Value) -> Vec<String> {
    let mut out: Vec<String> = answer["welds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["kind"].as_str().unwrap().to_owned())
        .collect();
    out.sort();
    out
}

/// A column along Y, a rail from its side at x = 20 and another from its
/// other side.
const CROSS: [([f64; 2], [f64; 2]); 3] = [
    ([0.0, -500.0], [0.0, 500.0]),
    ([20.0, 0.0], [620.0, 0.0]),
    ([-20.0, 0.0], [-620.0, 0.0]),
];

#[test]
fn a_whole_frame_is_welded_in_one_step_and_not_twice() {
    let mut doc = steel();
    let (_, m) = flat_frame(&mut doc, &CROSS);
    // One member picked, the whole frame meant. Each rail's end on the
    // column: its two upright edges lie in corners, its top and bottom end
    // flush with the column's.
    let input = json!({"members": [m[1]], "frame": true, "bead": "cosmetic"});
    let shown = query(&doc, json!({"query": "build_frame_welds", "input": input}));
    assert_eq!(shown["count"], 4, "{shown}");
    assert!(
        !shown["welds"][0]["lines"].as_array().unwrap().is_empty(),
        "{shown}"
    );
    assert_eq!(welds(&doc), 0, "a preview changes nothing");
    let answer = weld(&mut doc, input.clone()).unwrap();
    assert_eq!(
        kinds(&answer),
        ["fillet", "fillet", "groove", "groove"],
        "{answer}"
    );
    assert_eq!(answer["left_out"], json!([]), "{answer}");
    assert_eq!(answer["welded"], 0, "{answer}");
    // 0.7 times the 3 mm wall is 2.1: 2 mm; two edges 40 long each.
    for made in answer["welds"].as_array().unwrap() {
        assert!(near(number(&made["size"]), 2.0), "{made}");
        assert!(near(number(&made["length"]), 80.0), "{made}");
    }
    // Ordinary Weld features in one folded group.
    assert_eq!(welds(&doc), 4);
    let group = answer["group"].as_str().unwrap();
    assert!(group.ends_with("Welds"), "{group}");
    let listed = query(&doc, json!({"query": "welds"}));
    assert_eq!(listed["count"], 4, "{listed}");
    // Again: all of them are welded.
    let refused = weld(&mut doc, input).unwrap_err();
    assert!(refused.contains("welded already"), "{refused}");
    // One undo step.
    assert!(doc.undo().is_some());
    assert_eq!(welds(&doc), 0);
    assert!(doc.redo().is_some());
    all_ok(&doc);
    assert_eq!(welds(&doc), 4);
}

#[test]
fn a_welded_pair_is_left_alone_and_the_rest_is_made() {
    let mut doc = steel();
    let (_, m) = flat_frame(&mut doc, &CROSS);
    let first = weld(
        &mut doc,
        json!({"members": [m[0], m[1]], "size": "3 mm", "bead": "cosmetic", "process": "135"}),
    )
    .unwrap();
    assert_eq!(first["count"], 2, "{first}");
    assert!(near(number(&first["welds"][0]["size"]), 3.0), "{first}");
    let rest = weld(
        &mut doc,
        json!({"members": [m[0], m[1], m[2]], "bead": "cosmetic"}),
    )
    .unwrap();
    assert_eq!(rest["welded"], 1, "{rest}");
    assert_eq!(rest["count"], 2, "{rest}");
    for made in rest["welds"].as_array().unwrap() {
        assert!(
            made["components"].as_array().unwrap().contains(&m[2]),
            "{made}"
        );
    }
    assert_eq!(welds(&doc), 4);
}

#[test]
fn a_bolted_joint_gets_none_between_its_two_sides() {
    let mut doc = steel();
    let (_, m) = flat_frame(&mut doc, &CROSS[..2]);
    // Taller than the rail both ways, so that its holes meet the column.
    let fields = json!({"kind": "end", "at": [{"component": m[1], "end": "a"}], "thickness": 8,
                        "width": 120, "depth": 120, "holes": 2, "hole_diameter": 9,
                        "edge_distance": 15});
    run(&mut doc, "build_frame_plate", fields.clone()).unwrap();
    // The rail's old end goes with its cut back, as in the geometry kernel:
    // its face's name is known once it is cut.
    let part = derived(&doc, uid(&m[1]));
    let shape = doc.body_shape(BodyUid::new(part, 0)).unwrap();
    let old: Vec<_> = shape
        .faces
        .iter()
        .filter(|f| f.to_string().contains(":start("))
        .cloned()
        .collect();
    assert_eq!(old.len(), 1, "{old:?}");
    assert!(doc.undo().is_some());
    doc.kernel().lose.borrow_mut().extend(old);
    let plate = run(&mut doc, "build_frame_plate", fields).unwrap();
    let c = plate["plates"][0]["component"].clone();
    let answer = weld(
        &mut doc,
        json!({"members": [m[0]], "frame": true, "bead": "cosmetic"}),
    )
    .unwrap();
    // The plate and the column are bolted; the rail is welded to its plate
    // all round.
    assert_eq!(answer["bolted"], 1, "{answer}");
    assert_eq!(kinds(&answer), ["fillet"], "{answer}");
    let joined = answer["welds"][0]["components"].as_array().unwrap();
    assert!(joined.contains(&c) && joined.contains(&m[1]), "{answer}");
    assert!(
        near(number(&answer["welds"][0]["length"]), 160.0),
        "{answer}"
    );
}

#[test]
fn what_cannot_be_welded_is_listed_with_its_reason() {
    let mut doc = steel();
    let (_, m) = flat_frame(&mut doc, &CROSS);
    lose_ends(&doc, &m[1]);
    // One rail coped with a gap: it does not touch the column.
    run(
        &mut doc,
        "build_edit",
        json!({"component": m[1], "joint": {"end": "a", "condition": "cope", "gap": 1}}),
    )
    .unwrap();
    let answer = weld(
        &mut doc,
        json!({"members": [m[0]], "frame": true, "bead": "cosmetic"}),
    )
    .unwrap();
    let left = answer["left_out"].as_array().unwrap();
    assert_eq!(
        left.len(),
        1,
        "{answer}\nrail: {}\ncolumn: {}",
        made_of(&doc, &m[1]),
        made_of(&doc, &m[0])
    );
    assert!(
        left[0]["reason"].as_str().unwrap().contains("leaves a gap"),
        "{answer}"
    );
    assert!(
        left[0]["components"].as_array().unwrap().contains(&m[1]),
        "{answer}"
    );
    assert_eq!(answer["count"], 2, "{answer}");
    // Nothing else to weld: said in words, with the reason.
    let refused = weld(&mut doc, json!({"members": [m[0], m[1]]})).unwrap_err();
    assert!(refused.contains("leaves a gap"), "{refused}");
    let refused = weld(&mut doc, json!({"members": [m[1]]})).unwrap_err();
    assert!(refused.contains("joins two components"), "{refused}");
}
