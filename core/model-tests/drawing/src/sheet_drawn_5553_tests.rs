// SPDX-License-Identifier: MIT
//! What is drawn on a sheet snapped to, picked and dimensioned
//! (mitcad#5553), on the mock kernel, a drawing with no views.
//!
//! `drawing_pick` with `"view": 0` answers on the lines, arcs and circles
//! drawn on the sheet: a click near a corner picks it, one along a side the
//! side whole (alone a dimension), one on a circle the circle; with
//! `"want": "snap"` the snap targets: an end, a line's middle, a centre, a
//! quadrant, where two drawn curves cross, else the nearest point on a
//! curve, the items `except` left out. `add_drawing_annotation` without a
//! view makes a dimension of them (a side's length by a click on its
//! middle, a linear one between two corners, a circle's diameter, an angle
//! between two lines that cross), a centerline and a center mark; they are
//! saved with their picks, follow a rectangle's corner dragged and a
//! circle's radius changed, are moved and undone as one step each, go with
//! the line they pick when it is deleted, are copied with a duplicated
//! sheet onto the copies of their items, and are refused in words where
//! their picks make none.

use std::f64::consts::FRAC_PI_4;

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

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// The sheet `index` as the `drawing` query gives it when asked for it.
fn sheet(doc: &Document<MockKernel>, index: usize) -> Value {
    query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": index}),
    )["sheets"][index]
        .clone()
}

fn entry(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc, 0)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

fn value(doc: &Document<MockKernel>, id: u64) -> f64 {
    let e = entry(doc, id);
    assert_eq!(e["broken"], false, "{e}");
    e["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("no value: {e}"))
}

fn undo_label(doc: &Document<MockKernel>) -> String {
    query(doc, json!({"query": "document"}))["undo"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn ids_of(result: &Value) -> Vec<u64> {
    result["annotations"]
        .as_array()
        .unwrap_or_else(|| panic!("{result}"))
        .iter()
        .map(|v| v.as_u64().unwrap())
        .collect()
}

fn id_of(result: &Value) -> u64 {
    result["annotation"]
        .as_u64()
        .unwrap_or_else(|| panic!("{result}"))
}

/// What a click at `at` on the sheet picks (`want`: none, the Auto's).
fn pick(doc: &Document<MockKernel>, at: [f64; 2], want: Option<&str>) -> Value {
    let mut q = json!({"query": "drawing_pick", "drawing": "D1", "sheet": 0, "view": 0, "at": at});
    if let Some(want) = want {
        q["want"] = json!(want);
    }
    query(doc, q)
}

/// A drawing on an A3 sheet with a rectangle from (20, 30) to (60, 50) and
/// a circle of radius 10 about (100, 100) drawn on it: the rectangle's
/// four sides and the circle's id.
fn drawing() -> (Document<MockKernel>, Vec<u64>, u64) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let sides = ids_of(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "rectangle", "points": [[20, 30], [60, 50]]}),
    ));
    assert_eq!(sides.len(), 4);
    let circle = id_of(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "arc", "points": [[100, 100], [110, 100], [110, 100]]}),
    ));
    (doc, sides, circle)
}

#[test]
fn what_is_drawn_on_the_sheet_snaps() {
    let (mut doc, sides, circle) = drawing();
    // A corner: the end of the first side there.
    let answer = pick(&doc, [60.4, 29.7], Some("snap"));
    assert_eq!(answer["view"], 0, "{answer}");
    assert_eq!(answer["drawn"], "end", "{answer}");
    assert!(at(point(&answer["at"]), [60.0, 30.0]), "{answer}");
    assert_eq!(answer["pick"]["item"], sides[0], "{answer}");
    assert_eq!(answer["drawn_item"], "line", "{answer}");
    // A side's middle.
    let answer = pick(&doc, [40.4, 30.2], Some("snap"));
    assert_eq!(answer["drawn"], "middle", "{answer}");
    assert!(at(point(&answer["at"]), [40.0, 30.0]), "{answer}");
    // The circle's centre and its quadrant.
    let answer = pick(&doc, [100.3, 100.2], Some("snap"));
    assert_eq!(answer["drawn"], "center", "{answer}");
    assert_eq!(answer["pick"]["item"], circle, "{answer}");
    assert_eq!(answer["drawn_item"], "circle", "{answer}");
    let answer = pick(&doc, [100.2, 110.5], Some("snap"));
    assert_eq!(answer["drawn"], "quadrant", "{answer}");
    assert!(at(point(&answer["at"]), [100.0, 110.0]), "{answer}");
    // Near no point: the nearest point on a side.
    let answer = pick(&doc, [30.0, 30.5], Some("snap"));
    assert_eq!(answer["drawn"], "nearest", "{answer}");
    assert!(at(point(&answer["at"]), [30.0, 30.0]), "{answer}");
    // Where a drawn line crosses the circle.
    let line = id_of(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "line", "points": [[95, 80], [95, 120]]}),
    ));
    let answer = pick(&doc, [95.2, 108.4], Some("snap"));
    assert_eq!(answer["drawn"], "intersection", "{answer}");
    assert!(
        at(point(&answer["at"]), [95.0, 100.0 + 75f64.sqrt()]),
        "{answer}"
    );
    // The marks: the curves it lies on, then the point.
    let items = answer["items"].as_array().unwrap();
    assert_eq!(items.len(), 3, "{answer}");
    assert!(items[2]["point"].is_array(), "{answer}");
    // The items left out (a dragged line's own points): the corner is no
    // snap of the rectangle's own drag.
    let answer = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "sheet": 0, "view": 0,
               "at": [60.4, 29.7], "want": "snap", "except": sides}),
    );
    assert!(answer["pick"].is_null(), "{answer}");
    // Far from anything drawn: nothing.
    let answer = pick(&doc, [300.0, 200.0], Some("snap"));
    assert!(answer["pick"].is_null(), "{answer}");
    let _ = line;
}

#[test]
fn what_is_drawn_on_the_sheet_is_picked() {
    let (doc, sides, circle) = drawing();
    // A side's middle: the side whole, a dimension alone.
    let answer = pick(&doc, [40.0, 30.3], None);
    assert_eq!(answer["seen"], "line", "{answer}");
    assert_eq!(answer["pick"], json!({"item": sides[0]}), "{answer}");
    assert_eq!(answer["alone"], true, "{answer}");
    assert_eq!(answer["drawn"], "line", "{answer}");
    // A corner: a point, which needs a second pick.
    let answer = pick(&doc, [59.8, 50.3], None);
    assert_eq!(answer["seen"], "point", "{answer}");
    assert_eq!(answer["drawn"], "end", "{answer}");
    assert_eq!(answer["alone"], false, "{answer}");
    assert!(
        answer["next"].as_str().unwrap().contains("second"),
        "{answer}"
    );
    // The circle's rim: the circle, a diameter alone.
    let answer = pick(&doc, [107.2, 107.0], None);
    assert_eq!(answer["seen"], "circle", "{answer}");
    assert_eq!(answer["pick"], json!({"item": circle}), "{answer}");
    assert_eq!(answer["drawn"], "circle", "{answer}");
    // A Center Mark's click on it; a radius's.
    let answer = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "sheet": 0, "view": 0,
               "at": [107.2, 107.0], "type": "center_mark"}),
    );
    assert_eq!(answer["pick"], json!({"item": circle}), "{answer}");
    // An angle takes lines only: the circle's rim is nothing.
    let answer = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "sheet": 0, "view": 0,
               "at": [107.2, 107.0], "type": "angle"}),
    );
    assert!(answer["pick"].is_null(), "{answer}");
}

#[test]
fn a_rectangle_and_a_circle_on_the_sheet_are_dimensioned_and_followed() {
    let (mut doc, sides, circle) = drawing();
    // One side by a click on its middle: its length.
    let bottom = id_of(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "dimension", "picks": [[40, 30.2]], "at": [40, 20]}),
    ));
    assert!(
        undo_label(&doc).starts_with(&format!("Add dimension {bottom}")),
        "{}",
        undo_label(&doc)
    );
    let e = entry(&doc, bottom);
    assert_eq!(e["type"], "linear", "{e}");
    assert!(e["view"].is_null(), "{e}");
    assert_eq!(
        e["drawn"],
        json!([{"item": sides[0], "point": "start"}, {"item": sides[0], "point": "end"}]),
        "{e}"
    );
    assert!(near(value(&doc, bottom), 40.0));
    // Another by its two corners, clicked.
    let right = id_of(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "dimension", "picks": [[60.2, 29.8], [60.1, 50.2]], "at": [72, 40]}),
    ));
    assert_eq!(entry(&doc, right)["type"], "linear");
    assert!(near(value(&doc, right), 20.0));
    // The circle's diameter by a click on it.
    let across = id_of(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "dimension", "picks": [[107.2, 107.0]], "at": [120, 120]}),
    ));
    assert_eq!(entry(&doc, across)["type"], "diameter");
    assert!(near(value(&doc, across), 20.0));
    // Drawn on the sheet: its group's lines.
    let groups = sheet(&doc, 0)["groups"].as_array().unwrap().clone();
    assert!(
        groups
            .iter()
            .any(|g| g["id"] == format!("A{bottom}").as_str()),
        "no group for {bottom}"
    );

    // The rectangle's third corner dragged: both follow.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": sides[2],
               "rectangle": [[20, 30], [80, 70]]}),
    );
    assert!(near(value(&doc, bottom), 60.0));
    assert!(near(value(&doc, right), 40.0));
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(near(value(&doc, bottom), 40.0));
    command(&mut doc, json!({"cmd": "redo"}));
    // The circle's radius changed by its quadrant: its diameter follows.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": circle,
               "points": [[100, 100], [115, 100], [115, 100]]}),
    );
    assert!(near(value(&doc, across), 30.0));

    // Saved and read again: the picks kept.
    let saved = doc.to_json();
    assert!(saved.contains("\"drawn_annotations\""), "saved");
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);

    // Dragged: its line moves, one undo step.
    let before = entry(&doc, bottom)["box"].clone();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": bottom,
               "move": [0, -6]}),
    );
    assert!(undo_label(&doc).starts_with("Move"), "{}", undo_label(&doc));
    let after = entry(&doc, bottom)["box"].clone();
    assert!(
        near(
            after[0][1].as_f64().unwrap(),
            before[0][1].as_f64().unwrap() - 6.0
        ),
        "{before} {after}"
    );
    // Its value's format, as a view's dimension's.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": bottom,
               "format": {"decimals": 2}}),
    );
    assert!(
        entry(&doc, bottom)["label"]
            .as_str()
            .unwrap()
            .contains("60.00")
    );

    // A duplicated sheet's dimensions measure the copies.
    command(
        &mut doc,
        json!({"cmd": "duplicate_drawing_sheet", "drawing": "D1", "sheet": 0}),
    );
    let copies: Vec<Value> = sheet(&doc, 1)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a.get("drawn").is_some_and(Value::is_array))
        .cloned()
        .collect();
    assert_eq!(copies.len(), 3, "{copies:?}");
    for copy in &copies {
        assert_eq!(copy["broken"], false, "{copy}");
        for p in copy["drawn"].as_array().unwrap() {
            let item = p["item"].as_u64().unwrap();
            assert!(!sides.contains(&item) && item != circle, "{copy}");
        }
    }

    // The side a dimension picks deleted: the dimension goes with it.
    let result = command(
        &mut doc,
        json!({"cmd": "delete_drawing_annotation", "drawing": "D1", "annotation": sides[1]}),
    );
    let deleted: Vec<u64> = result["deleted"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap())
        .collect();
    assert!(deleted.contains(&right), "{result}");
    assert!(
        !sheet(&doc, 0)["annotations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["id"] == right)
    );
}

#[test]
fn angles_centerlines_and_center_marks_of_what_is_drawn() {
    let (mut doc, sides, circle) = drawing();
    let slant = id_of(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "line", "points": [[120, 30], [150, 60]]}),
    ));
    let flat = id_of(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "line", "points": [[120, 30], [170, 30]]}),
    ));
    // Two lines that cross: an angle.
    let angle = id_of(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "dimension", "picks": [{"item": slant}, {"item": flat}],
               "at": [150, 40]}),
    ));
    assert_eq!(entry(&doc, angle)["type"], "angle");
    assert!(near(value(&doc, angle), FRAC_PI_4));
    // A centerline between the rectangle's two long sides.
    let middle = id_of(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "centerline", "picks": [{"item": sides[0]}, {"item": sides[2]}]}),
    ));
    let e = entry(&doc, middle);
    assert_eq!(e["type"], "centerline", "{e}");
    assert_eq!(e["broken"], false, "{e}");
    // A center mark on the circle, by its centre too: the circle.
    let mark = id_of(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "center_mark", "picks": [{"item": circle, "point": "center"}]}),
    ));
    let e = entry(&doc, mark);
    assert_eq!(e["type"], "center_mark", "{e}");
    assert_eq!(e["drawn"], json!([{"item": circle}]), "{e}");
    assert_eq!(e["broken"], false, "{e}");
}

#[test]
fn what_makes_no_annotation_is_refused_in_words() {
    let (mut doc, sides, circle) = drawing();
    // Nothing drawn there.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "dimension", "picks": [[300, 200]], "at": [300, 190]}),
    );
    assert!(
        error.contains("nothing drawn on the sheet there"),
        "{error}"
    );
    // Parallel sides make no angle.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "angle", "picks": [{"item": sides[0]}, {"item": sides[2]}]}),
    );
    assert!(error.contains("not parallel"), "{error}");
    // A line has no diameter.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "diameter", "picks": [{"item": sides[0]}]}),
    );
    assert!(error.contains("circle or an arc"), "{error}");
    // A circle has no ends.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "linear", "picks": [{"item": circle, "point": "start"},
                                           {"item": sides[0], "point": "end"}]}),
    );
    assert!(error.contains("no ends"), "{error}");
    // A pick of the model is no pick of what is drawn on the sheet.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "dimension", "picks": [{"body": "F2.b0", "edge": "E{F2:a|F2:b}"}]}),
    );
    assert!(error.contains("not the model's edges"), "{error}");
    // A datum label is of a view still (a note goes on what is drawn
    // since mitcad#5682).
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "datum", "picks": [[40, 30]], "letter": "A"}),
    );
    assert!(error.contains("is on a view"), "{error}");
    // A dimension of what is drawn has no text of its own.
    let id = id_of(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "dimension", "picks": [{"item": sides[0]}], "at": [40, 20]}),
    ));
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "text": "A"}),
    );
    assert!(error.contains("format"), "{error}");
}
