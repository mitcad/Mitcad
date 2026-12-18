// SPDX-License-Identifier: MIT
//! A drawn rectangle stays a rectangle, a drawn circle is edited by its
//! grips (mitcad#5357, GitHub mitcad/Mitcad#1722), on the mock kernel.
//!
//! Rectangle's four lines are tied as one (`rectangle`: the first side's
//! id); its corners set on any of its sides redraw all four along the
//! sheet's axes in one undo step, each keeping its id and pen, the tie
//! kept by a move, a save and a duplicated sheet. A side given new points
//! alone is a line of its own; then, and on four lines drawn one by one,
//! the rectangle's corners are refused in words. A circle's quadrant grip
//! sets its radius about its centre, its centre grip moves it, each in one
//! undo step, the circle staying whole.

use std::f64::consts::TAU;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

type Line = ([f64; 2], [f64; 2]);

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// Within 0.000001 mm.
fn at(p: [f64; 2], q: [f64; 2]) -> bool {
    (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6
}

/// The sheet `index` as the `drawing` query gives it when asked for that
/// sheet (only the sheet asked lists its annotations).
fn sheet(doc: &Document<MockKernel>, index: usize) -> Value {
    query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": index}),
    )["sheets"][index]
        .clone()
}

fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc, 0)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

/// The first item of the group `A<id>` on the first sheet.
fn item(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc, 0)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}").as_str())
        .and_then(|g| {
            g["items"]
                .as_array()
                .and_then(|items| items.first().cloned())
        })
        .unwrap_or_else(|| panic!("nothing drawn for {id}"))
}

/// The line `id` draws, on the sheet.
fn drawn_line(doc: &Document<MockKernel>, id: u64) -> Line {
    let line = item(doc, id)["line"].clone();
    (point(&line[0]), point(&line[1]))
}

/// The arc `id` draws, on the sheet: its centre, radius and turn.
fn drawn_arc(doc: &Document<MockKernel>, id: u64) -> ([f64; 2], f64, f64) {
    let arc = item(doc, id)["arc"].clone();
    let turn = arc["end"].as_f64().unwrap() - arc["start"].as_f64().unwrap();
    (point(&arc["center"]), arc["radius"].as_f64().unwrap(), turn)
}

fn undo_label(doc: &Document<MockKernel>) -> String {
    query(doc, json!({"query": "document"}))["undo"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// A drawing on an A3 sheet with nothing on it.
fn drawing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

/// The ids a command added.
fn ids_of(result: &Value) -> Vec<u64> {
    result["annotations"]
        .as_array()
        .unwrap_or_else(|| panic!("{result}"))
        .iter()
        .map(|v| v.as_u64().unwrap())
        .collect()
}

/// The four sides from the first corner `a` to the third `b`, as Rectangle
/// draws them.
fn sides(a: [f64; 2], b: [f64; 2]) -> [Line; 4] {
    let c = [a, [b[0], a[1]], b, [a[0], b[1]]];
    [(c[0], c[1]), (c[1], c[2]), (c[2], c[3]), (c[3], c[0])]
}

fn assert_sides(doc: &Document<MockKernel>, ids: &[u64], a: [f64; 2], b: [f64; 2]) {
    for (id, (from, to)) in ids.iter().zip(sides(a, b)) {
        let (f, t) = drawn_line(doc, *id);
        assert!(
            at(f, from) && at(t, to),
            "side {id}: {f:?} {t:?}, not {from:?} {to:?}"
        );
        let entry = annotation(doc, *id);
        assert_eq!(entry["rectangle"], ids[0], "{entry}");
        assert_eq!(entry["width"], "thick", "{entry}");
        assert_eq!(entry["pattern"], "dashed", "{entry}");
    }
}

#[test]
fn a_rectangle_is_edited_as_one_by_its_corners() {
    let mut doc = drawing();
    let result = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "rectangle", "points": [[20, 30], [60, 50]], "width": "thick",
               "pattern": "dashed"}),
    );
    let ids = ids_of(&result);
    assert_eq!(ids.len(), 4, "{result}");
    // Tied as one: each side names the rectangle, its first side's id.
    assert_sides(&doc, &ids, [20.0, 30.0], [60.0, 50.0]);

    // Its third corner dragged, given on its third side: all four drawn
    // anew, ids and pens kept, one undo step.
    let result = command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": ids[2],
               "rectangle": [[20, 30], [80, 70]]}),
    );
    assert_eq!(ids_of(&result), ids, "{result}");
    assert_sides(&doc, &ids, [20.0, 30.0], [80.0, 70.0]);
    assert!(
        undo_label(&doc).starts_with(&format!("Edit rectangle {}", ids[0])),
        "{}",
        undo_label(&doc)
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_sides(&doc, &ids, [20.0, 30.0], [60.0, 50.0]);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_sides(&doc, &ids, [20.0, 30.0], [80.0, 70.0]);

    // Its second corner (80, 30) dragged to (90, 20), as the sheet sends
    // it: the first corner's x and the third's y kept, the opposite corner
    // where it was.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": ids[0],
               "rectangle": [[20, 20], [90, 70]]}),
    );
    assert_sides(&doc, &ids, [20.0, 20.0], [90.0, 70.0]);

    // Moved whole, its four sides as one selection: still tied.
    let moves: Vec<Value> = ids
        .iter()
        .map(|id| {
            json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
                   "move": [5, -5]})
        })
        .collect();
    command(&mut doc, Value::Array(moves));
    assert_sides(&doc, &ids, [25.0, 15.0], [95.0, 65.0]);

    // Saved and read again: the tie kept.
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    assert!(saved.contains("\"rectangle\""), "the tie is saved");

    // A duplicated sheet's rectangle is tied to its own first side.
    command(
        &mut doc,
        json!({"cmd": "duplicate_drawing_sheet", "drawing": "D1", "sheet": 0}),
    );
    let copies: Vec<Value> = sheet(&doc, 1)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["type"] == "line")
        .cloned()
        .collect();
    assert_eq!(copies.len(), 4);
    let first = copies
        .iter()
        .map(|a| a["id"].as_u64().unwrap())
        .min()
        .unwrap();
    assert!(!ids.contains(&first), "{copies:?}");
    assert!(copies.iter().all(|a| a["rectangle"] == first), "{copies:?}");

    // Refused in words: no height; corners with other fields.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": ids[1],
               "rectangle": [[20, 30], [60, 30]]}),
    );
    assert!(error.contains("a width and a height"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": ids[1],
               "rectangle": [[20, 30], [60, 50]], "width": "thin"}),
    );
    assert!(error.contains("references only"), "{error}");

    // A side given new points alone is a line of its own: the rest no
    // longer makes a rectangle.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": ids[3],
               "points": [[25, 65], [10, 10]]}),
    );
    assert!(annotation(&doc, ids[3]).get("rectangle").is_none());
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": ids[0],
               "rectangle": [[20, 30], [60, 50]]}),
    );
    assert!(error.contains("lost a side"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": ids[3],
               "rectangle": [[20, 30], [60, 50]]}),
    );
    assert!(error.contains("Rectangle tool"), "{error}");
}

#[test]
fn four_lines_drawn_one_by_one_stay_four_lines() {
    // As a rectangle drawn before mitcad#5357 was kept: four lines, none
    // tied.
    let mut doc = drawing();
    let mut ids = Vec::new();
    for (from, to) in sides([20.0, 30.0], [60.0, 50.0]) {
        let result = command(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
                   "type": "line", "points": [from, to]}),
        );
        ids.push(result["annotation"].as_u64().unwrap());
    }
    for id in &ids {
        assert!(annotation(&doc, *id).get("rectangle").is_none());
    }
    let saved = doc.to_json();
    assert!(!saved.contains("\"rectangle\""), "nothing tied is saved");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": ids[0],
               "rectangle": [[20, 30], [80, 70]]}),
    );
    assert!(error.contains("Rectangle tool"), "{error}");
    // An end moved alone, as before.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": ids[0],
               "points": [[20, 30], [70, 30]]}),
    );
    let (from, to) = drawn_line(&doc, ids[0]);
    assert!(
        at(from, [20.0, 30.0]) && at(to, [70.0, 30.0]),
        "{from:?} {to:?}"
    );
    let (from, _) = drawn_line(&doc, ids[1]);
    assert!(at(from, [60.0, 30.0]), "{from:?}");
}

#[test]
fn a_circles_grips_set_its_radius_and_move_it() {
    let mut doc = drawing();
    // As Circle sends it: a whole arc about the first click through the
    // second.
    let result = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "arc", "points": [[50, 50], [60, 50], [60, 50]]}),
    );
    let circle = result["annotation"].as_u64().unwrap();
    let (c, r, turn) = drawn_arc(&doc, circle);
    assert!(at(c, [50.0, 50.0]) && (r - 10.0).abs() < 1e-9, "{c:?} {r}");
    assert!((turn - TAU).abs() < 1e-9, "{turn}");

    // Its top quadrant grip dragged to (50, 65), as the sheet sends it: the
    // circle about its centre through the grip.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": circle,
               "points": [[50, 50], [50, 65], [50, 65]]}),
    );
    let (c, r, turn) = drawn_arc(&doc, circle);
    assert!(at(c, [50.0, 50.0]) && (r - 15.0).abs() < 1e-9, "{c:?} {r}");
    assert!((turn - TAU).abs() < 1e-9, "{turn}");
    assert_eq!(annotation(&doc, circle)["circle"], true);
    command(&mut doc, json!({"cmd": "undo"}));
    let (_, r, _) = drawn_arc(&doc, circle);
    assert!((r - 10.0).abs() < 1e-9, "{r}");
    command(&mut doc, json!({"cmd": "redo"}));

    // Its centre grip dragged to (70, 40): its point on it goes along, its
    // radius kept.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": circle,
               "points": [[70, 40], [70, 55], [70, 55]]}),
    );
    let (c, r, turn) = drawn_arc(&doc, circle);
    assert!(at(c, [70.0, 40.0]) && (r - 15.0).abs() < 1e-9, "{c:?} {r}");
    assert!((turn - TAU).abs() < 1e-9, "{turn}");
    assert_eq!(annotation(&doc, circle)["circle"], true);
    command(&mut doc, json!({"cmd": "undo"}));
    let (c, _, _) = drawn_arc(&doc, circle);
    assert!(at(c, [50.0, 50.0]), "{c:?}");
}
