// SPDX-License-Identifier: MIT
//! Other sketch geometry held on the control polygon of a control point
//! spline (mitcad#6573, GitHub mitcad/Mitcad#1920) through the command
//! interface: a line's end on a segment, another's at its middle and a
//! third line on one line with a segment, kept while a control point is
//! dragged, through undo, redo and a saved and reopened design. Insert
//! Point, Remove Point and Split at Point take them away with the segment
//! in one undo step; a merge of the spline's end keeps the relation of
//! two segments of that spline. Refusals and conflicts are said in words.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::notice::FeatureError;
use mitcad_model::sketch::conflict;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const TOL: f64 = 1e-6;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn rejected(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|r| panic!("{command} must fail, got {r}"))
        .unwrap_err()
        .to_string()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn at(s: &Value, id: &str) -> [f64; 2] {
    let entity = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"));
    [0, 1].map(|k| entity["at"][k].as_f64().unwrap())
}

/// The distance of `p` from the infinite line through `a` and `b`.
fn off(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    ((p[0] - a[0]) * d[1] - (p[1] - a[1]) * d[0]).abs() / d[0].hypot(d[1])
}

fn types(s: &Value) -> Vec<String> {
    s["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["type"].as_str().unwrap().to_owned())
        .collect()
}

fn constraint(kind: Value) -> Value {
    json!({"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": kind})
}

/// A sketch of the cubic c5 by p1 (0, 0, fixed), p2 (10, 10), p3 (20, 10)
/// and p4 (30, 0, fixed), and three free lines: c8 from p6 (13, 14) to p7
/// (12, 25), c11 from p9 (16, 13) to p10 (22, 28) and c14 from p12 (24, 9)
/// to p13 (34, 1).
fn design() -> Document<MockKernel> {
    design_of(3)
}

/// [`design`] with c5 of another degree: a quadratic by four control
/// points can lose one, a cubic cannot.
fn design_of(degree: u32) -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    let point = |id: &str, at: [f64; 2]| json!({"id": id, "type": "point", "at": at});
    let fixed =
        |id: &str, at: [f64; 2]| json!({"id": id, "type": "point", "at": at, "fixed": true});
    let line = |id: &str, a: &str, b: &str| json!({"id": id, "type": "line", "start": a, "end": b});
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            fixed("p1", [0.0, 0.0]),
            point("p2", [10.0, 10.0]),
            point("p3", [20.0, 10.0]),
            fixed("p4", [30.0, 0.0]),
            {"id": "c5", "type": "spline", "degree": degree, "control": ["p1", "p2", "p3", "p4"]},
            point("p6", [13.0, 14.0]),
            point("p7", [12.0, 25.0]),
            line("c8", "p6", "p7"),
            point("p9", [16.0, 13.0]),
            point("p10", [22.0, 28.0]),
            line("c11", "p9", "p10"),
            point("p12", [24.0, 9.0]),
            point("p13", [34.0, 1.0]),
            line("c14", "p12", "p13"),
        ]}}),
    );
    assert_eq!(sketch(&d)["dof"], 16);
    d
}

/// The three relations: p6 on the middle segment, p9 at its middle and c14
/// on one line with the last segment.
fn relate(d: &mut Document<MockKernel>) {
    for (kind, dof) in [
        (
            json!({"type": "segment_coincident", "point": "p6", "segment": "c5:p2-p3"}),
            15,
        ),
        (
            json!({"type": "segment_midpoint", "point": "p9", "segment": "c5:p2-p3"}),
            13,
        ),
        (
            json!({"type": "segment_collinear", "segment": "c5:p3-p4", "to": "c14"}),
            11,
        ),
    ] {
        command(d, constraint(kind));
        assert_eq!(sketch(d)["dof"], dof);
    }
}

fn assert_held(s: &Value) {
    assert!(s["conflicts"].as_array().unwrap().is_empty(), "{s}");
    let (p2, p3, p4) = (at(s, "p2"), at(s, "p3"), at(s, "p4"));
    assert!(off(at(s, "p6"), p2, p3) <= TOL, "on the segment: {s}");
    let p9 = at(s, "p9");
    assert!(
        (p9[0] - (p2[0] + p3[0]) / 2.0).abs() <= TOL
            && (p9[1] - (p2[1] + p3[1]) / 2.0).abs() <= TOL,
        "at its middle: {s}"
    );
    assert!(
        off(at(s, "p12"), p3, p4) <= TOL && off(at(s, "p13"), p3, p4) <= TOL,
        "on one line: {s}"
    );
}

const RELATIONS: [&str; 3] = [
    "segment_coincident",
    "segment_midpoint",
    "segment_collinear",
];

#[test]
fn geometry_follows_the_control_polygon_through_a_drag_undo_redo_and_reopening() {
    let mut d = design();
    relate(&mut d);
    assert_held(&sketch(&d));

    // A control point dragged: the lines follow its segments.
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": "p2", "to": [6, 18]}),
    );
    let dragged = sketch(&d);
    let p2 = at(&dragged, "p2");
    assert!((p2[0] - 6.0).hypot(p2[1] - 18.0) <= 0.5, "{dragged}");
    assert_held(&dragged);
    assert_eq!(types(&dragged), RELATIONS);

    command(&mut d, json!({"cmd": "undo"}));
    let p2 = at(&sketch(&d), "p2");
    assert!((p2[0] - 6.0).hypot(p2[1] - 18.0) > 1.0);
    command(&mut d, json!({"cmd": "redo"}));
    assert_held(&sketch(&d));

    let file = d.to_json();
    let mut opened = Document::from_json(&file, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(opened.to_json(), file, "saving again");
    let s = sketch(&opened);
    assert_held(&s);
    assert_eq!(types(&s), RELATIONS);
}

#[test]
fn a_removed_segment_takes_its_relations_in_one_undo_step() {
    let mut d = design();
    relate(&mut d);
    let before = sketch(&d);
    // Insert Point between p2 and p3: the relations of that segment go,
    // the last segment keeps its own.
    command(
        &mut d,
        json!({"cmd": "sketch.insert_spline_point", "sketch": "F1", "curve": "c5",
               "at": [15, 7.5]}),
    );
    assert_eq!(types(&sketch(&d)), ["segment_collinear"]);
    command(&mut d, json!({"cmd": "undo"}));
    assert_eq!(sketch(&d)["constraints"], before["constraints"]);
    // Split at Point: each piece is a spline with inner control points of
    // its own, so all three segments are gone.
    command(
        &mut d,
        json!({"cmd": "sketch.break", "sketch": "F1", "curve": "c5", "at": [15, 7.5],
               "mode": "point"}),
    );
    let s = sketch(&d);
    assert!(!types(&s).iter().any(|t| t.starts_with("segment_")), "{s}");
    command(&mut d, json!({"cmd": "undo"}));
    assert_eq!(sketch(&d)["constraints"], before["constraints"]);

    // Remove Point of p3, an end of both segments.
    let mut d = design_of(2);
    relate(&mut d);
    let before = sketch(&d);
    command(
        &mut d,
        json!({"cmd": "sketch.remove_spline_point", "sketch": "F1", "curve": "c5",
               "point": "p3"}),
    );
    let s = sketch(&d);
    assert!(types(&s).is_empty(), "{s}");
    command(&mut d, json!({"cmd": "undo"}));
    assert_eq!(sketch(&d)["constraints"], before["constraints"]);
}

#[test]
fn two_segments_of_one_spline_stay_on_one_line_when_its_end_is_joined() {
    let mut d = design();
    // The first two segments share p2.
    command(
        &mut d,
        constraint(json!({"type": "segment_collinear", "segment": "c5:p1-p2", "to": "c5:p2-p3"})),
    );
    let on_one_line = |d: &Document<MockKernel>, start: &str| {
        let s = sketch(d);
        assert!(off(at(&s, "p3"), at(&s, start), at(&s, "p2")) <= TOL, "{s}");
        assert_eq!(types(&s), ["segment_collinear"], "{s}");
    };
    on_one_line(&d, "p1");
    // A line's end joined with the spline's end: the two become one point,
    // the fixed one, and the relation stays.
    let joined = command(
        &mut d,
        constraint(json!({"type": "coincident", "point": "p7", "entity": "p1"})),
    );
    assert_eq!(joined["merged"]["kept"], "p1", "{joined}");
    on_one_line(&d, "p1");
}

#[test]
fn refusals_and_conflicts_are_in_words() {
    let mut d = design();
    // The segment's own control point.
    let e = rejected(
        &mut d,
        constraint(json!({"type": "segment_coincident", "point": "p2", "segment": "c5:p2-p3"})),
    );
    assert!(e.contains("constrained to itself"), "{e}");
    let e = rejected(
        &mut d,
        constraint(json!({"type": "segment_midpoint", "point": "p3", "segment": "c5:p2-p3"})),
    );
    assert!(e.contains("constrained to itself"), "{e}");
    let e = rejected(
        &mut d,
        constraint(json!({"type": "segment_midpoint", "point": "p6", "segment": "c5:p1-p3"})),
    );
    assert!(e.contains("not consecutive control points"), "{e}");
    let e = rejected(
        &mut d,
        constraint(json!({"type": "segment_coincident", "point": "p99", "segment": "c5:p2-p3"})),
    );
    assert!(e.contains("p99 is not a point"), "{e}");
    let e = rejected(
        &mut d,
        constraint(json!({"type": "segment_collinear", "segment": "c5:p2-p3", "to": "c5"})),
    );
    assert!(e.contains("is not a line"), "{e}");
    assert!(types(&sketch(&d)).is_empty());

    // A point held on a fixed segment cannot go to a fixed point off it:
    // the message names what holds it.
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": ["p2", "p3"]}),
    );
    command(
        &mut d,
        constraint(json!({"type": "segment_coincident", "point": "p6", "segment": "c5:p2-p3"})),
    );
    let made = command(
        &mut d,
        json!({"cmd": "sketch.add_point", "sketch": "F1", "at": [40, 40], "fixed": true}),
    );
    let far = made["entities"][0].as_str().unwrap().to_owned();
    let e = rejected(
        &mut d,
        constraint(json!({"type": "coincident", "point": "p6", "entity": far})),
    );
    let (message, ids) = conflict::split(&e);
    assert_eq!(
        FeatureError::from_text(message).agent_text(),
        "the Coincident between a control polygon segment and a point can't hold with the new \
         constraint",
        "{e}"
    );
    assert_eq!(ids.map(|ids| ids.len()), Some(1), "{e}");
}
