// SPDX-License-Identifier: MIT
//! The `sketch` query's `open_ends` (mitcad#5753, GitHub mitcad/Mitcad#1810):
//! a slot with a missed join and two lines on their own have six open
//! ends; joining the slot's ends (a drag) leaves four and closes its
//! region, Undo brings back six and Redo four again. Construction curves
//! and points have none.
//!
//! And its `touching_ends` (mitcad#7657, GitHub mitcad/Mitcad#2050): an end
//! that the regions take as joined while no shared point and no constraint
//! holds it on a curve it meets, until one does.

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

/// The touching ends as (curve, end point, the curve touched, x, y).
fn touching_ends(doc: &Document<MockKernel>) -> Vec<(String, String, String, f64, f64)> {
    let answer = query(doc, json!({"query": "sketch", "uid": "F1"}));
    assert!(answer["error"].is_null(), "{}", answer["error"]);
    let text = |end: &Value, key: &str| end[key].as_str().unwrap().to_owned();
    answer["touching_ends"]
        .as_array()
        .unwrap_or_else(|| panic!("no touching_ends: {answer}"))
        .iter()
        .map(|end| {
            (
                text(end, "curve"),
                text(end, "end"),
                text(end, "touches"),
                end["point"][0].as_f64().unwrap(),
                end["point"][1].as_f64().unwrap(),
            )
        })
        .collect()
}

/// The reported case: a V of the lines c4 and c5 from p1, and an arc c8
/// about p1 between them whose start p6 is on c5 with no constraint; its
/// end p7 is held on c4. The tip is told before anything moves; a
/// Coincident takes it away, Undo brings it back; dragged off the line, it
/// is an open end instead.
#[test]
fn an_arc_s_end_on_a_line_is_told_until_it_is_held() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [0, -20]},
            {"id": "p2", "type": "point", "at": [-24, 12]},
            {"id": "p3", "type": "point", "at": [24, 12]},
            {"id": "c4", "type": "line", "start": "p1", "end": "p2"},
            {"id": "c5", "type": "line", "start": "p1", "end": "p3"},
            {"id": "p6", "type": "point", "at": [18, 4]},
            {"id": "p7", "type": "point", "at": [-18, 4]},
            {"id": "c8", "type": "arc", "center": "p1", "start": "p6", "end": "p7"}],
            "constraints": [
            {"id": "k1", "type": "coincident", "point": "p7", "entity": "c4"}]}}),
    );
    let assert_told = |doc: &Document<MockKernel>| {
        let told = touching_ends(doc);
        assert_eq!(told.len(), 1, "{told:?}");
        let (curve, end, touches, x, y) = &told[0];
        assert_eq!([curve, end, touches], ["c8", "p6", "c5"]);
        assert!((x - 18.0).hypot(y - 4.0) <= 1e-6, "{told:?}");
        // The lines' far ends alone are open, and the sector is closed.
        let (ends, regions) = open_ends(doc);
        assert_eq!((ends.len(), regions), (2, 1), "{ends:?}");
    };
    assert_told(&doc);

    command(
        &mut doc,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "coincident", "point": "p6", "entity": "c5"}}),
    );
    let told = touching_ends(&doc);
    assert!(told.is_empty(), "{told:?}");
    assert_eq!(open_ends(&doc).0.len(), 2);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_told(&doc);

    command(
        &mut doc,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": "p6", "to": [10, 10]}),
    );
    let told = touching_ends(&doc);
    assert!(told.is_empty(), "{told:?}");
    let (ends, regions) = open_ends(&doc);
    assert_eq!((ends.len(), regions), (3, 0), "{ends:?}");
}

/// A rectangle whose corners are shared points, and in it the line c11 from
/// p9, held on the lower side c5, to p10 in the middle of the upper one c7,
/// where the free point p12 is too: p10 is told unless one of the ways to
/// hold it on c7 does. An inactive constraint holds nothing.
#[test]
fn each_way_to_hold_an_end_on_a_curve_attaches_it() {
    let on = |point: &str, entity: &str, active: bool| {
        let mut constraint = json!({"type": "coincident", "point": point, "entity": entity});
        if !active {
            constraint["active"] = json!(false);
        }
        constraint
    };
    for (holds, told) in [
        (vec![], true),
        (vec![on("p10", "c7", false)], true),
        (vec![on("p10", "c7", true)], false),
        (vec![on("p10", "c7:mid", true)], false),
        (
            vec![json!({"type": "midpoint", "point": "p10", "curve": "c7"})],
            false,
        ),
        (vec![on("p10", "p12", true)], true),
        (vec![on("p10", "p12", true), on("p12", "c7", true)], false),
    ] {
        let mut constraints = vec![on("p9", "c5", true)];
        constraints.extend(holds);
        for (i, constraint) in constraints.iter_mut().enumerate() {
            constraint["id"] = json!(format!("k{}", i + 1));
        }
        let mut doc = Document::new(MockKernel::default());
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
                {"id": "p1", "type": "point", "at": [-20, -10]},
                {"id": "p2", "type": "point", "at": [20, -10]},
                {"id": "p3", "type": "point", "at": [20, 10]},
                {"id": "p4", "type": "point", "at": [-20, 10]},
                {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
                {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
                {"id": "c7", "type": "line", "start": "p3", "end": "p4"},
                {"id": "c8", "type": "line", "start": "p4", "end": "p1"},
                {"id": "p9", "type": "point", "at": [0, -10]},
                {"id": "p10", "type": "point", "at": [0, 10]},
                {"id": "c11", "type": "line", "start": "p9", "end": "p10"},
                {"id": "p12", "type": "point", "at": [0, 10]}],
                "constraints": constraints}}),
        );
        let ends: Vec<(String, String)> = touching_ends(&doc)
            .into_iter()
            .map(|(_, end, touches, _, _)| (end, touches))
            .collect();
        let expected: &[(String, String)] = &[("p10".to_owned(), "c7".to_owned())];
        assert_eq!(ends, if told { expected } else { &[] }, "{constraints:?}");
        let (open, regions) = open_ends(&doc);
        assert_eq!((open.len(), regions), (0, 2), "{open:?}");
    }
}
