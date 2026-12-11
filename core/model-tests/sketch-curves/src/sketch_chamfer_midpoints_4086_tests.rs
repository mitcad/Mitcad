// SPDX-License-Identifier: MIT
//! Sketch Chamfer and Sketch Fillet keep what constraints hold of a trimmed
//! line's whole extent (mitcad#4086, MitCad Cloud report #1545): a Midpoint
//! on the line, its midpoint named by another constraint (`c7:mid`) and an
//! Equal length move to the line's full side, a construction line between
//! its far end (or its other kept corner) and the kept corner, as a length
//! dimension becomes the distance to the corner. The sketch solves with no
//! conflict, keeps its degrees of freedom, and nothing but the trimmed ends
//! moves.
//!
//! The sketch, as the report's: a 40 × 30 rectangle centred on a fixed
//! point by a construction diagonal, its width and height dimensioned; a
//! point held at the middle of each side, a vertical construction axis
//! between the bottom's and the top's and a horizontal centre line between
//! the left's and the right's; a point mirrored about the axis; a vertical
//! line Equal to the bottom; a point plumb with the top's midpoint
//! (`c7:mid`). Fully constrained, nothing redundant.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn xy(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn same(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() <= 1e-6 && (a[1] - b[1]).abs() <= 1e-6
}

fn entity<'a>(s: &'a Value, id: &str) -> Option<&'a Value> {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
}

fn at(s: &Value, id: &str) -> [f64; 2] {
    xy(&entity(s, id).unwrap_or_else(|| panic!("no {id} in {s}"))["at"])
}

/// The points of the sketch as it is made and where they are.
const POINTS: [(&str, [f64; 2]); 14] = [
    ("p1", [-20.0, -15.0]),
    ("p2", [20.0, -15.0]),
    ("p3", [20.0, 15.0]),
    ("p4", [-20.0, 15.0]),
    ("p9", [0.0, 0.0]),
    ("p11", [0.0, -15.0]),
    ("p12", [0.0, 15.0]),
    ("p14", [-20.0, 0.0]),
    ("p15", [20.0, 0.0]),
    ("p17", [-5.0, 5.0]),
    ("p18", [5.0, 5.0]),
    ("p19", [30.0, 0.0]),
    ("p20", [30.0, 40.0]),
    ("p22", [0.0, 40.0]),
];

/// The bottom, right, top and left lines.
const SIDES: [&str; 4] = ["c5", "c6", "c7", "c8"];

/// The sketch of the module's text. With `held`, the bottom-left corner is
/// two points held together, the bottom's p1 and the left's p39 (as Trim
/// and imports leave corners), and the diagonal runs from p2 to p4.
fn design(held: bool) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let point = |id: &str, at: [f64; 2], fixed: bool| json!({"id": id, "type": "point", "at": at, "fixed": fixed});
    let line = |id: &str, start: &str, end: &str, construction: bool| {
        json!({"id": id, "type": "line", "start": start, "end": end,
               "construction": construction})
    };
    let mut entities: Vec<Value> = POINTS
        .iter()
        .map(|&(id, at)| point(id, at, ["p9", "p17", "p19"].contains(&id)))
        .collect();
    let left_end = if held { "p39" } else { "p1" };
    let diagonal = if held { ("p2", "p4") } else { ("p1", "p3") };
    entities.extend([
        line("c5", "p1", "p2", false),
        line("c6", "p2", "p3", false),
        line("c7", "p3", "p4", false),
        line("c8", "p4", left_end, false),
        line("c10", diagonal.0, diagonal.1, true),
        line("c13", "p11", "p12", true),
        line("c16", "p14", "p15", true),
        line("c21", "p19", "p20", false),
    ]);
    let mut constraints = vec![
        json!({"id": "k23", "type": "horizontal", "line": "c5"}),
        json!({"id": "k24", "type": "vertical", "line": "c6"}),
        json!({"id": "k25", "type": "horizontal", "line": "c7"}),
        json!({"id": "k26", "type": "vertical", "line": "c8"}),
        json!({"id": "k27", "type": "midpoint", "point": "p9", "curve": "c10"}),
        json!({"id": "k28", "type": "midpoint", "point": "p11", "curve": "c5"}),
        json!({"id": "k29", "type": "midpoint", "point": "p12", "curve": "c7"}),
        json!({"id": "k30", "type": "midpoint", "point": "p14", "curve": "c8"}),
        json!({"id": "k31", "type": "midpoint", "point": "p15", "curve": "c6"}),
        json!({"id": "k32", "type": "symmetric", "a": "p17", "b": "p18", "axis": "c13"}),
        json!({"id": "k33", "type": "equal", "a": "c21", "b": "c5"}),
        json!({"id": "k34", "type": "vertical", "line": "c21"}),
        json!({"id": "k35", "type": "vertical_points", "a": "c7:mid", "b": "p22"}),
        json!({"id": "k36", "type": "horizontal_points", "a": "p22", "b": "p20"}),
    ];
    if held {
        entities.push(point("p39", [-20.0, -15.0], false));
        constraints.push(json!({"id": "k40", "type": "coincident", "point": "p1",
                                "entity": "p39"}));
    }
    for (name, value) in [("width", 40), ("height", 30)] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "value": value}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy",
            "entities": entities,
            "constraints": constraints,
            "dimensions": [
                {"id": "k37", "type": "length", "line": "c5", "value": "width"},
                {"id": "k38", "type": "length", "line": "c6", "value": "height"}]}}),
    );
    let s = sketch(&doc);
    assert_eq!(s["dof"], 0, "{}", s["fully_constrained"]);
    for (id, place) in POINTS {
        assert!(same(at(&s, id), place), "{id} at {:?}: {s}", at(&s, id));
    }
    doc
}

/// The sketch solved with no conflict, still fully constrained, every
/// point of the design but `gone` where it was.
fn assert_nothing_moved(doc: &Document<MockKernel>, gone: &[&str]) -> Value {
    let s = sketch(doc);
    assert_eq!(s["solved"], true, "{s}");
    assert!(s["error"].is_null(), "{}", s["error"]);
    assert_eq!(s["dof"], 0, "{}", s["fully_constrained"]);
    for (id, place) in POINTS {
        if gone.contains(&id) {
            continue;
        }
        let now = at(&s, id);
        assert!(same(now, place), "{id} moved from {place:?} to {now:?}");
    }
    s
}

fn constraint<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {}", s["constraints"]))
}

/// The construction line `id` runs between points at `p` and `q`.
fn assert_full_side(s: &Value, id: &str, p: [f64; 2], q: [f64; 2]) {
    let line = entity(s, id).unwrap_or_else(|| panic!("no {id} in {s}"));
    assert_eq!(line["type"], "line", "{line}");
    assert_eq!(line["construction"], true, "{line}");
    let (a, b) = (
        at(s, line["start"].as_str().unwrap()),
        at(s, line["end"].as_str().unwrap()),
    );
    assert!(
        (same(a, p) && same(b, q)) || (same(a, q) && same(b, p)),
        "{id} runs from {a:?} to {b:?}, not from {p:?} to {q:?}"
    );
}

/// The Midpoint `k` holds its point at the middle of a full side from `p`
/// to `q`; returns the side.
fn midpoint_side(s: &Value, k: &str, p: [f64; 2], q: [f64; 2]) -> String {
    let c = constraint(s, k);
    assert_eq!(c["type"], "midpoint", "{c}");
    let side = c["curve"].as_str().unwrap().to_owned();
    assert!(!SIDES.contains(&side.as_str()), "{k} is still on {side}");
    assert_full_side(s, &side, p, q);
    side
}

const BL: [f64; 2] = [-20.0, -15.0];
const BR: [f64; 2] = [20.0, -15.0];
const TR: [f64; 2] = [20.0, 15.0];
const TL: [f64; 2] = [-20.0, 15.0];

/// What one corner at the bottom left leaves: the bottom's and the left's
/// constraints on their full sides, the top's and the right's on the
/// lines.
fn assert_one_corner_kept(s: &Value) {
    let bottom = midpoint_side(s, "k28", BL, BR);
    midpoint_side(s, "k30", TL, BL);
    assert_eq!(constraint(s, "k29")["curve"], "c7");
    assert_eq!(constraint(s, "k31")["curve"], "c6");
    let equal = constraint(s, "k33");
    assert_eq!(equal["a"], "c21", "{equal}");
    assert_eq!(equal["b"], bottom.as_str(), "{equal}");
    assert_eq!(constraint(s, "k35")["a"], "c7:mid");
}

/// What all four corners leave: every side's constraints on its full side.
fn assert_all_corners_kept(s: &Value) {
    let bottom = midpoint_side(s, "k28", BL, BR);
    midpoint_side(s, "k31", BR, TR);
    let top = midpoint_side(s, "k29", TR, TL);
    midpoint_side(s, "k30", TL, BL);
    assert_eq!(constraint(s, "k33")["b"], bottom.as_str());
    assert_eq!(constraint(s, "k35")["a"], format!("{top}:mid"));
}

#[test]
fn a_chamfer_at_one_corner_keeps_the_midpoints_and_the_equal_length() {
    let mut d = design(false);
    command(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "a": "c5", "b": "c8", "distance": 5}),
    );
    let s = assert_nothing_moved(&d, &[]);
    assert_one_corner_kept(&s);
    // The length dimension became the distance to the kept corner, as
    // before.
    let width = s["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["id"] == "k37")
        .unwrap();
    assert_eq!(width["type"], "distance", "{width}");
    // The chamfer is there: the bottom starts 5 mm from the corner.
    let bottom = entity(&s, "c5").unwrap();
    let ends = [
        at(&s, bottom["start"].as_str().unwrap()),
        at(&s, bottom["end"].as_str().unwrap()),
    ];
    assert!(ends.iter().any(|&p| same(p, [-15.0, -15.0])), "{ends:?}");
    // The width still drives: 50 mm keeps the midpoints in the middle.
    assert_eq!(width["value"], "width", "{width}");
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "width", "value": 50}),
    );
    let s = sketch(&d);
    assert_eq!(s["dof"], 0, "{}", s["fully_constrained"]);
    assert!(same(at(&s, "p11"), [0.0, -15.0]), "{:?}", at(&s, "p11"));
    assert!(same(at(&s, "p1"), [-25.0, -15.0]), "{:?}", at(&s, "p1"));
    assert!(same(at(&s, "p20"), [30.0, 50.0]), "{:?}", at(&s, "p20"));
}

#[test]
fn a_chamfer_of_all_four_corners_keeps_every_side_s_constraints() {
    let mut d = design(false);
    let result = command(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "curves": SIDES, "distance": 5}),
    );
    assert_eq!(result["made"].as_array().unwrap().len(), 4, "{result}");
    let s = assert_nothing_moved(&d, &[]);
    assert_all_corners_kept(&s);
    // The corner points as the selection: the same.
    let mut d = design(false);
    command(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "points": ["p1", "p2", "p3", "p4"],
               "distance": 5}),
    );
    let s = assert_nothing_moved(&d, &[]);
    assert_all_corners_kept(&s);
    // One corner after another: the full side of a line trimmed at both
    // ends runs between its two kept corners.
    let mut d = design(false);
    for (a, b) in [("c5", "c8"), ("c6", "c5"), ("c7", "c6"), ("c8", "c7")] {
        command(
            &mut d,
            json!({"cmd": "sketch.chamfer", "sketch": "F1", "a": a, "b": b, "distance": 5}),
        );
    }
    let s = assert_nothing_moved(&d, &[]);
    assert_all_corners_kept(&s);
}

#[test]
fn a_fillet_at_one_corner_and_at_all_four_keeps_the_constraints() {
    let mut d = design(false);
    command(
        &mut d,
        json!({"cmd": "sketch.fillet", "sketch": "F1", "a": "c5", "b": "c8", "radius": 5}),
    );
    let s = assert_nothing_moved(&d, &[]);
    assert_one_corner_kept(&s);

    let mut d = design(false);
    let result = command(
        &mut d,
        json!({"cmd": "sketch.fillet", "sketch": "F1", "curves": SIDES, "radius": 5}),
    );
    assert_eq!(result["made"].as_array().unwrap().len(), 4, "{result}");
    let s = assert_nothing_moved(&d, &[]);
    assert_all_corners_kept(&s);
}

#[test]
fn held_ends_keep_the_full_sides_on_the_kept_corners() {
    // Sketch Chamfer's corner of two held ends: each stays on its own line,
    // the full sides end at them.
    let mut d = design(true);
    command(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "points": ["p1"], "distance": 5}),
    );
    let s = assert_nothing_moved(&d, &[]);
    assert_one_corner_kept(&s);
    assert!(same(at(&s, "p39"), BL), "{:?}", at(&s, "p39"));

    // The bottom right first, then the held corner by its two lines, which
    // makes one new corner point: the bottom's full side, made at the first
    // corner, now ends at it.
    let mut d = design(true);
    command(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "a": "c5", "b": "c6", "distance": 5}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "a": "c5", "b": "c8", "distance": 5}),
    );
    let s = assert_nothing_moved(&d, &["p1"]);
    assert!(entity(&s, "p1").is_none(), "the old end p1 stays: {s}");
    midpoint_side(&s, "k28", BL, BR);
    midpoint_side(&s, "k30", TL, BL);
    midpoint_side(&s, "k31", BR, TR);
}

#[test]
fn lines_without_such_constraints_get_no_full_side() {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": 40, "height": 30}),
    );
    let before = sketch(&d)["entities"].as_array().unwrap().len();
    command(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "a": "c1", "b": "c2", "distance": 4}),
    );
    let s = sketch(&d);
    // The chamfer line and its two ends, nothing else.
    assert_eq!(s["entities"].as_array().unwrap().len(), before + 3, "{s}");
    assert_eq!(s["dof"], 0, "{}", s["fully_constrained"]);
}
