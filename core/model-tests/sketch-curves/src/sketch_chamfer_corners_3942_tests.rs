// SPDX-License-Identifier: MIT
//! Sketch Chamfer at several corners at once (mitcad#3942, GitHub
//! mitcad/Mitcad#1362): `sketch.chamfer` with `curves` and/or `points`
//! finds the corners as Sketch Fillet does, lines only; the first corner
//! has the chamfer's dimensions and the others expressions of its
//! parameters; `flip` swaps a corner's two lines. On a 40 × 30 rectangle
//! from (0, 0): Equal Distance on the whole rectangle in one step, driven
//! by the first distance, also after save and reopen; corner points; the
//! lines and the points together counted once; Distance and Distance with
//! and without Flip; Distance and Angle; a 60° corner; a corner left by
//! Trim and one of two ends held together; the sizes that do not fit and
//! the corners that are no corners of two lines refused with nothing
//! changed; the model's selection forms; Undo and Redo.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn with_sketch() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    d
}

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

/// Saved and opened again.
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let json = doc.to_json();
    let mut loaded = Document::from_json(&json, MockKernel::default()).unwrap();
    loaded.recompute();
    loaded
}

fn made(result: &Value) -> Vec<String> {
    result["made"]
        .as_array()
        .map(|a| a.iter().map(|v| v.as_str().unwrap().to_owned()).collect())
        .unwrap_or_default()
}

fn parameters_made(result: &Value) -> Vec<String> {
    result["parameters"]
        .as_array()
        .map(|a| a.iter().map(|v| v.as_str().unwrap().to_owned()).collect())
        .unwrap_or_default()
}

fn xy(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

/// Within the ticket's 1e-6 mm.
fn same(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() <= 1e-6 && (a[1] - b[1]).abs() <= 1e-6
}

fn lines(s: &Value) -> Vec<&Value> {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "line")
        .collect()
}

fn ends(line: &Value) -> ([f64; 2], [f64; 2]) {
    (xy(&line["geometry"]["start"]), xy(&line["geometry"]["end"]))
}

/// The id of the line from `p` to `q` (either way round).
fn line_id(s: &Value, p: [f64; 2], q: [f64; 2]) -> Option<String> {
    lines(s)
        .into_iter()
        .find(|line| {
            let (a, b) = ends(line);
            (same(a, p) && same(b, q)) || (same(a, q) && same(b, p))
        })
        .map(|line| line["id"].as_str().unwrap().to_owned())
}

fn assert_line(s: &Value, p: [f64; 2], q: [f64; 2]) {
    assert!(
        line_id(s, p, q).is_some(),
        "no line from {p:?} to {q:?}: {:?}",
        lines(s).iter().map(|l| ends(l)).collect::<Vec<_>>()
    );
}

/// The id of the (first) point at a position.
fn point_id(s: &Value, at: [f64; 2]) -> String {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "point" && same(xy(&e["at"]), at))
        .unwrap_or_else(|| panic!("no point at {at:?} in {s}"))["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn parameter(doc: &Document<MockKernel>, name: &str) -> Value {
    let all: Value = serde_json::from_str(
        &doc.query(&json!({"query": "parameters"}).to_string())
            .unwrap(),
    )
    .unwrap();
    all.as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("no parameter {name} in {all}"))
        .clone()
}

const BOTTOM: ([f64; 2], [f64; 2]) = ([0.0, 0.0], [40.0, 0.0]);
const RIGHT: ([f64; 2], [f64; 2]) = ([40.0, 0.0], [40.0, 30.0]);
const TOP: ([f64; 2], [f64; 2]) = ([40.0, 30.0], [0.0, 30.0]);
const LEFT: ([f64; 2], [f64; 2]) = ([0.0, 30.0], [0.0, 0.0]);
const CORNERS: [[f64; 2]; 4] = [[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]];

/// The 40 × 30 rectangle from (0, 0), fully constrained (`add_rectangle`
/// fixes its first corner and dimensions its width and height). Returns
/// its bottom, right, top and left lines.
fn rectangle(d: &mut Document<MockKernel>) -> [String; 4] {
    command(
        d,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": 40, "height": 30}),
    );
    let s = sketch(d);
    for at in CORNERS {
        point_id(&s, at);
    }
    assert_eq!(s["dof"], 0, "{}", s["fully_constrained"]);
    [BOTTOM, RIGHT, TOP, LEFT].map(|(p, q)| line_id(&s, p, q).expect("a side"))
}

/// The four chamfers of Equal Distance `e` on the rectangle.
fn assert_equal_chamfers(s: &Value, e: f64) {
    assert_line(s, [e, 0.0], [0.0, e]);
    assert_line(s, [40.0 - e, 0.0], [40.0, e]);
    assert_line(s, [40.0, 30.0 - e], [40.0 - e, 30.0]);
    assert_line(s, [e, 30.0], [0.0, 30.0 - e]);
    assert_eq!(lines(s).len(), 8, "{s}");
}

#[test]
fn whole_rectangle_equal_distance_in_one_step_driven_by_the_first_corner() {
    let mut d = with_sketch();
    let sides = rectangle(&mut d);
    let result = command(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "curves": sides, "distance": 5}),
    );
    assert_eq!(made(&result).len(), 4, "{result}");
    let s = sketch(&d);
    assert_equal_chamfers(&s, 5.0);
    assert_eq!(s["dof"], 0, "{}", s["fully_constrained"]);
    // The first corner's parameter, then one per other corner whose
    // expression names it: ordinary, editable expressions.
    let names = parameters_made(&result);
    assert_eq!(names.len(), 4, "{result}");
    for name in &names[1..] {
        assert_eq!(
            parameter(&d, name)["expression"],
            names[0].as_str(),
            "{name}"
        );
    }
    // Editing the first distance changes all four; the sketch solves.
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": names[0], "value": 4}),
    );
    let s = sketch(&d);
    assert_equal_chamfers(&s, 4.0);
    assert_eq!(s["dof"], 0, "{}", s["fully_constrained"]);
    // Saved and reopened: the expressions still follow the first.
    let mut again = reopened(&d);
    for name in &names[1..] {
        assert_eq!(
            parameter(&again, name)["expression"],
            names[0].as_str(),
            "{name}"
        );
    }
    command(
        &mut again,
        json!({"cmd": "set_parameter", "name": names[0], "value": 3}),
    );
    let s = sketch(&again);
    assert_equal_chamfers(&s, 3.0);
    assert_eq!(s["dof"], 0, "{}", s["fully_constrained"]);
    // One undo step takes the parameter change back, the next all four
    // chamfers; Redo makes them again.
    command(&mut d, json!({"cmd": "undo"}));
    assert_equal_chamfers(&sketch(&d), 5.0);
    command(&mut d, json!({"cmd": "undo"}));
    let s = sketch(&d);
    assert_eq!(lines(&s).len(), 4, "{s}");
    for (p, q) in [BOTTOM, RIGHT, TOP, LEFT] {
        assert_line(&s, p, q);
    }
    command(&mut d, json!({"cmd": "redo"}));
    assert_equal_chamfers(&sketch(&d), 5.0);
}

#[test]
fn corner_points_bevel_only_their_corners_and_duplicates_count_once() {
    let mut d = with_sketch();
    rectangle(&mut d);
    let s = sketch(&d);
    let points = [[0.0, 0.0], [40.0, 30.0]].map(|at| point_id(&s, at));
    let result = command(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "points": points, "distance": 5}),
    );
    assert_eq!(made(&result).len(), 2, "{result}");
    let s = sketch(&d);
    assert_eq!(lines(&s).len(), 6, "{s}");
    assert_line(&s, [5.0, 0.0], [0.0, 5.0]);
    assert_line(&s, [40.0, 25.0], [35.0, 30.0]);
    assert_eq!(s["dof"], 0, "{}", s["fully_constrained"]);

    // All four lines and all four corner points: four chamfers, not eight.
    let mut d = with_sketch();
    let sides = rectangle(&mut d);
    let s = sketch(&d);
    let points = CORNERS.map(|at| point_id(&s, at));
    let result = command(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "curves": sides, "points": points,
               "distance": 5}),
    );
    assert_eq!(made(&result).len(), 4, "{result}");
    assert_equal_chamfers(&sketch(&d), 5.0);
}

#[test]
fn distance_and_distance_with_flip_and_distance_and_angle() {
    // Distance 1 on the line from which a counter-clockwise turn of less
    // than 180 degrees reaches the other.
    let mut d = with_sketch();
    rectangle(&mut d);
    let s = sketch(&d);
    let points = [[0.0, 0.0], [40.0, 30.0]].map(|at| point_id(&s, at));
    command(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "points": points, "distance": 2,
               "distance2": 5}),
    );
    let s = sketch(&d);
    assert_line(&s, [2.0, 0.0], [0.0, 5.0]);
    assert_line(&s, [38.0, 30.0], [40.0, 25.0]);
    assert_eq!(s["dof"], 0, "{}", s["fully_constrained"]);

    // Flip at (0, 0), its lines in either order and named twice: once.
    let mut d = with_sketch();
    let [bottom, _, _, left] = rectangle(&mut d);
    let s = sketch(&d);
    let points = [[0.0, 0.0], [40.0, 30.0]].map(|at| point_id(&s, at));
    command(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "points": points, "distance": 2,
               "distance2": 5, "flip": [[left, bottom], [bottom, left]]}),
    );
    let s = sketch(&d);
    assert_line(&s, [5.0, 0.0], [0.0, 2.0]);
    assert_line(&s, [38.0, 30.0], [40.0, 25.0]);

    // Distance and Angle 4 and 30° at (0, 0): the angle from the line
    // that takes the distance.
    let mut d = with_sketch();
    rectangle(&mut d);
    let s = sketch(&d);
    let corner = point_id(&s, [0.0, 0.0]);
    command(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "points": [corner], "distance": 4,
               "angle": "30 deg"}),
    );
    let s = sketch(&d);
    assert_line(&s, [4.0, 0.0], [0.0, 2.309401076758503]);
    assert_eq!(s["dof"], 0, "{}", s["fully_constrained"]);

    // Distance and Angle at two corners: the second corner's distance and
    // angle are expressions of the first's.
    let mut d = with_sketch();
    rectangle(&mut d);
    let s = sketch(&d);
    let points = [[0.0, 0.0], [40.0, 30.0]].map(|at| point_id(&s, at));
    let result = command(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "points": points, "distance": 4,
               "angle": "30 deg"}),
    );
    let names = parameters_made(&result);
    assert_eq!(names.len(), 4, "{result}");
    assert_eq!(parameter(&d, &names[2])["expression"], names[0].as_str());
    assert_eq!(parameter(&d, &names[3])["expression"], names[1].as_str());
    let s = sketch(&d);
    assert_line(&s, [36.0, 30.0], [40.0, 30.0 - 2.309401076758503]);

    // Exactly two lines and no points: the first given takes Distance, as
    // with "a" and "b".
    let mut d = with_sketch();
    let [bottom, _, _, left] = rectangle(&mut d);
    command(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "curves": [left, bottom],
               "distance": 2, "distance2": 5}),
    );
    assert_line(&sketch(&d), [0.0, 2.0], [5.0, 0.0]);
}

#[test]
fn a_sixty_degree_corner() {
    let mut d = with_sketch();
    let h = 20.0 * 3f64.sqrt();
    let a = made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [40, 0]}),
    ))[0]
        .clone();
    let origin = point_id(&sketch(&d), [0.0, 0.0]);
    let b = made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": origin, "end": [20, h]}),
    ))[0]
        .clone();
    command(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "curves": [a, b], "distance": 5}),
    );
    assert_line(&sketch(&d), [5.0, 0.0], [2.5, 4.330127018922193]);
    // By its corner point the same.
    let mut d = with_sketch();
    command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [40, 0]}),
    );
    let origin = point_id(&sketch(&d), [0.0, 0.0]);
    command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": origin, "end": [20, h]}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "points": [origin], "distance": 5}),
    );
    assert_line(&sketch(&d), [5.0, 0.0], [2.5, 4.330127018922193]);
}

#[test]
fn a_corner_left_by_trim_and_two_ends_held_together() {
    // Two crossing lines, both trimmed back to the crossing.
    let mut d = with_sketch();
    let across = made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [-10, 0], "end": [40, 0]}),
    ))[0]
        .clone();
    let up = made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, -10], "end": [0, 30]}),
    ))[0]
        .clone();
    command(
        &mut d,
        json!({"cmd": "sketch.trim", "sketch": "F1", "curve": across, "at": [-5, 0]}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.trim", "sketch": "F1", "curve": up, "at": [0, -5]}),
    );
    let corner = point_id(&sketch(&d), [0.0, 0.0]);
    let result = command(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "points": [corner], "distance": 5}),
    );
    assert_eq!(made(&result).len(), 1, "{result}");
    assert_line(&sketch(&d), [5.0, 0.0], [0.0, 5.0]);

    // Two lines whose ends are two points held together (one on the other
    // line), by either end and by the two lines.
    for pick in 0..3 {
        let mut d = with_sketch();
        let bottom = made(&command(
            &mut d,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [40, 0], "end": [0, 0]}),
        ))[0]
            .clone();
        let bottom_end = point_id(&sketch(&d), [0.0, 0.0]);
        let left = made(&command(
            &mut d,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 30], "end": [0, 0]}),
        ))[0]
            .clone();
        // The left line's own end: the other point at the corner.
        let left_end = sketch(&d)["entities"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["type"] == "point" && same(xy(&e["at"]), [0.0, 0.0]))
            .map(|e| e["id"].as_str().unwrap().to_owned())
            .find(|id| *id != bottom_end)
            .expect("the left line's own end");
        command(
            &mut d,
            json!({"cmd": "sketch.add_constraint", "sketch": "F1",
                   "constraint": {"type": "coincident", "point": left_end, "entity": bottom}}),
        );
        let picked = match pick {
            0 => json!({"points": [left_end]}),
            1 => json!({"points": [bottom_end]}),
            _ => json!({"curves": [left, bottom]}),
        };
        let mut chamfer = json!({"cmd": "sketch.chamfer", "sketch": "F1", "distance": 5});
        for (key, value) in picked.as_object().unwrap() {
            chamfer[key] = value.clone();
        }
        let result = command(&mut d, chamfer);
        assert_eq!(made(&result).len(), 1, "{pick}: {result}");
        assert_line(&sketch(&d), [5.0, 0.0], [0.0, 5.0]);
    }
}

#[test]
fn sizes_that_do_not_fit_are_refused_naming_the_line() {
    let mut d = with_sketch();
    let sides = rectangle(&mut d);
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "curves": sides, "distance": 15}),
    );
    assert!(error.contains("do not fit on a 30 mm line"), "{error}");
    assert!(error.contains("take 30 mm"), "{error}");
    let s = sketch(&d);
    assert_eq!(lines(&s).len(), 4, "nothing changed: {s}");
    let result = command(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "curves": sides, "distance": 14}),
    );
    assert_eq!(made(&result).len(), 4, "{result}");
    assert_equal_chamfers(&sketch(&d), 14.0);
}

#[test]
fn corners_that_are_no_corners_of_two_lines_change_nothing() {
    let mut d = with_sketch();
    rectangle(&mut d);
    // A line and an arc ending together away from the rectangle.
    command(
        &mut d,
        json!({"cmd": "sketch.add_point", "sketch": "F1", "at": [100, 0]}),
    );
    let center = point_id(&sketch(&d), [100.0, 0.0]);
    let arc = made(&command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "center", "center": center,
               "start": [130, 0], "end": [100, 30]}),
    ))[0]
        .clone();
    let joint = point_id(&sketch(&d), [130.0, 0.0]);
    let line = made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": joint, "end": [150, 0]}),
    ))[0]
        .clone();
    // A third line ending at the rectangle's corner (40, 30).
    let far = point_id(&sketch(&d), [40.0, 30.0]);
    command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": far, "end": [50, 40]}),
    );
    let before = sketch(&d);
    let valid = point_id(&before, [0.0, 0.0]);
    let three = point_id(&before, [40.0, 30.0]);
    let refused = [
        (
            json!({"points": [joint]}),
            "Sketch Chamfer bevels corners of two lines",
        ),
        (
            json!({"curves": [line, arc]}),
            "Sketch Chamfer bevels corners of lines",
        ),
        (json!({"points": [three]}), "not the corner of two lines"),
        (
            json!({"points": [valid, joint]}),
            "Sketch Chamfer bevels corners of two lines",
        ),
    ];
    for (picked, text) in refused {
        let mut chamfer = json!({"cmd": "sketch.chamfer", "sketch": "F1", "distance": 2});
        for (key, value) in picked.as_object().unwrap() {
            chamfer[key] = value.clone();
        }
        let error = rejected(&mut d, chamfer);
        assert!(error.contains(text), "{picked}: {error}");
        assert_eq!(sketch(&d)["entities"], before["entities"], "{picked}");
    }
}

#[test]
fn the_selection_forms_and_flip_are_checked() {
    let mut d = with_sketch();
    let [bottom, right, top, left] = rectangle(&mut d);
    let corner = point_id(&sketch(&d), [0.0, 0.0]);
    let refusals = [
        // A flip of a corner that is not chamfered.
        (
            json!({"cmd": "sketch.chamfer", "sketch": "F1", "points": [corner], "distance": 2,
                   "distance2": 3, "flip": [[top, right]]}),
            "not one of the corners",
        ),
        // A flip of two lines that make no corner.
        (
            json!({"cmd": "sketch.chamfer", "sketch": "F1", "points": [corner], "distance": 2,
                   "distance2": 3, "flip": [[bottom, bottom]]}),
            "not one of the corners",
        ),
        // A flip with "a" and "b", whose order decides.
        (
            json!({"cmd": "sketch.chamfer", "sketch": "F1", "a": bottom, "b": left,
                   "distance": 2, "distance2": 3, "flip": [[bottom, left]]}),
            "\"flip\"",
        ),
        // "a" and "b" with "curves", and neither form.
        (
            json!({"cmd": "sketch.chamfer", "sketch": "F1", "a": bottom, "b": left,
                   "curves": [bottom, left], "distance": 2}),
            "\"curves\"",
        ),
        (
            json!({"cmd": "sketch.chamfer", "sketch": "F1", "a": bottom, "distance": 2}),
            "\"curves\"",
        ),
        (
            json!({"cmd": "sketch.chamfer", "sketch": "F1", "curves": [], "points": [],
                   "distance": 2}),
            "\"curves\"",
        ),
        // Two parallel lines.
        (
            json!({"cmd": "sketch.chamfer", "sketch": "F1", "curves": [bottom, top],
                   "distance": 2}),
            "parallel",
        ),
    ];
    let before = sketch(&d);
    for (chamfer, text) in refusals {
        let error = rejected(&mut d, chamfer.clone());
        assert!(error.contains(text), "{chamfer}: {error}");
        assert_eq!(sketch(&d)["entities"], before["entities"], "{chamfer}");
    }
    // The ordered single corner is as before.
    let result = command(
        &mut d,
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "a": left, "b": bottom,
               "distance": 2, "distance2": 5}),
    );
    assert_eq!(made(&result).len(), 1, "{result}");
    assert_line(&sketch(&d), [0.0, 2.0], [5.0, 0.0]);
}
