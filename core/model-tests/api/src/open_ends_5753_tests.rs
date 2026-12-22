// SPDX-License-Identifier: MIT
//! The `sketch` query's `open_ends` (mitcad#5753, GitHub mitcad/Mitcad#1810):
//! a slot with a missed join and two lines on their own have six open
//! ends; joining the slot's ends (a drag) leaves four and closes its
//! region, Undo brings back six and Redo four again. Construction curves
//! and points have none.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|error| panic!("{value}: {error}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

/// The open ends as (curve, x, y), and the regions' count.
fn open_ends(doc: &Document<MockKernel>) -> (Vec<(String, f64, f64)>, usize) {
    let answer = query(doc, json!({"query": "sketch", "uid": "F1"}));
    let ends = answer["open_ends"]
        .as_array()
        .unwrap_or_else(|| panic!("no open_ends: {answer}"))
        .iter()
        .map(|end| {
            (
                end["curve"].as_str().unwrap().to_owned(),
                end["point"][0].as_f64().unwrap(),
                end["point"][1].as_f64().unwrap(),
            )
        })
        .collect();
    (ends, answer["regions"].as_array().unwrap().len())
}

fn has_end(ends: &[(String, f64, f64)], curve: &str, at: [f64; 2]) -> bool {
    ends.iter()
        .any(|(c, x, y)| c == curve && (x - at[0]).abs() <= 1e-9 && (y - at[1]).abs() <= 1e-9)
}

/// A slot (lines c10 and c12, arcs c11 and c13 about p2 and p1) whose
/// upper line c10 stops 0.1 mm short of the right arc's end p4, two lines
/// on their own (c20, c23), a construction line (c30) and a point (p33).
fn sketch() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [0, 0]},
            {"id": "p2", "type": "point", "at": [40, 0]},
            {"id": "p3", "type": "point", "at": [0, 5]},
            {"id": "p4", "type": "point", "at": [40, 5]},
            {"id": "p5", "type": "point", "at": [40, -5]},
            {"id": "p6", "type": "point", "at": [0, -5]},
            {"id": "p7", "type": "point", "at": [39.9, 5]},
            {"id": "c10", "type": "line", "start": "p3", "end": "p7"},
            {"id": "c11", "type": "arc", "center": "p2", "start": "p5", "end": "p4"},
            {"id": "c12", "type": "line", "start": "p5", "end": "p6"},
            {"id": "c13", "type": "arc", "center": "p1", "start": "p3", "end": "p6"},
            {"id": "p21", "type": "point", "at": [0, 30]},
            {"id": "p22", "type": "point", "at": [30, 40]},
            {"id": "c20", "type": "line", "start": "p21", "end": "p22"},
            {"id": "p24", "type": "point", "at": [-20, -30]},
            {"id": "p25", "type": "point", "at": [20, -30]},
            {"id": "c23", "type": "line", "start": "p24", "end": "p25"},
            {"id": "p31", "type": "point", "at": [60, 0]},
            {"id": "p32", "type": "point", "at": [80, 0]},
            {"id": "c30", "type": "line", "start": "p31", "end": "p32", "construction": true},
            {"id": "p33", "type": "point", "at": [70, 20]}]}}),
    );
    doc
}

fn assert_four_lines_ends(ends: &[(String, f64, f64)]) {
    for (curve, at) in [
        ("c20", [0.0, 30.0]),
        ("c20", [30.0, 40.0]),
        ("c23", [-20.0, -30.0]),
        ("c23", [20.0, -30.0]),
    ] {
        assert!(has_end(ends, curve, at), "{curve} at {at:?}: {ends:?}");
    }
}

#[test]
fn a_missed_join_shows_until_joined_and_undo_brings_it_back() {
    let mut doc = sketch();
    let (ends, regions) = open_ends(&doc);
    assert_eq!(regions, 0, "the open slot bounds no region");
    assert_eq!(ends.len(), 6, "{ends:?}");
    assert!(has_end(&ends, "c10", [39.9, 5.0]), "{ends:?}");
    assert!(has_end(&ends, "c11", [40.0, 5.0]), "{ends:?}");
    assert_four_lines_ends(&ends);
    // Neither the construction line nor the point has open ends.
    assert!(!ends.iter().any(|(c, _, _)| c == "c30"), "{ends:?}");

    command(
        &mut doc,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": "p7", "to": [40, 5]}),
    );
    let (ends, regions) = open_ends(&doc);
    assert_eq!(regions, 1, "the joined slot bounds its region");
    assert_eq!(ends.len(), 4, "{ends:?}");
    assert_four_lines_ends(&ends);

    command(&mut doc, json!({"cmd": "undo"}));
    let (ends, regions) = open_ends(&doc);
    assert_eq!((ends.len(), regions), (6, 0), "{ends:?}");

    command(&mut doc, json!({"cmd": "redo"}));
    let (ends, regions) = open_ends(&doc);
    assert_eq!((ends.len(), regions), (4, 1), "{ends:?}");
}

#[test]
fn a_closed_slot_alone_has_no_open_ends() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [0, 0]},
            {"id": "p2", "type": "point", "at": [40, 0]},
            {"id": "p3", "type": "point", "at": [0, 5]},
            {"id": "p4", "type": "point", "at": [40, 5]},
            {"id": "p5", "type": "point", "at": [40, -5]},
            {"id": "p6", "type": "point", "at": [0, -5]},
            {"id": "c10", "type": "line", "start": "p3", "end": "p4"},
            {"id": "c11", "type": "arc", "center": "p2", "start": "p5", "end": "p4"},
            {"id": "c12", "type": "line", "start": "p5", "end": "p6"},
            {"id": "c13", "type": "arc", "center": "p1", "start": "p3", "end": "p6"}]}}),
    );
    let (ends, regions) = open_ends(&doc);
    assert_eq!(regions, 1);
    assert!(ends.is_empty(), "{ends:?}");
}
