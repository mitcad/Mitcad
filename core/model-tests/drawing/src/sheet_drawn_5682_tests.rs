// SPDX-License-Identifier: MIT
//! Notes and balloons on what is drawn on a sheet, and the drags of
//! annotations of what is drawn (mitcad#5682), on the mock kernel, a
//! drawing with no views.
//!
//! `add_drawing_annotation` without a view makes a note or a balloon whose
//! arrow points at a drawn rectangle's corner or side: it is saved with
//! its drawn pick, follows the corner when the rectangle is dragged, keeps
//! its text, and its arrow slides along a drawn line. A balloon's number
//! is its own `text`, the sheet's next one when none is given.
//! `drawing_snap` of a drag of a dimension of what is drawn snaps it to the
//! spacing of the dimension placed before it and, while Snap to Grid is
//! on, to the sheet's grid; a note's leader to 45 degrees.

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

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn entry(doc: &Document<MockKernel>, id: u64) -> Value {
    query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": 0}),
    )["sheets"][0]["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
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

/// The lower left corner of an entry's box.
fn box_min(e: &Value) -> [f64; 2] {
    [
        e["box"][0][0].as_f64().unwrap(),
        e["box"][0][1].as_f64().unwrap(),
    ]
}

/// A drawing on an A3 sheet with a rectangle from (20, 30) to (60, 50)
/// drawn on it, and the rectangle's four sides.
fn drawing() -> (Document<MockKernel>, Vec<u64>) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let sides = ids_of(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "rectangle", "points": [[20, 30], [60, 50]]}),
    ));
    assert_eq!(sides.len(), 4);
    (doc, sides)
}

#[test]
fn a_note_points_at_a_drawn_corner_and_follows_it() {
    let (mut doc, sides) = drawing();
    // What a Note's click there picks: the corner.
    let pick = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "sheet": 0, "view": 0,
               "at": [60.3, 50.2], "type": "note"}),
    );
    assert_eq!(pick["drawn"], "end", "{pick}");
    // A note on the corner, its text up and to the right.
    let note = id_of(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "note", "picks": [[60.3, 50.2]], "at": [70, 60], "text": "CHECK"}),
    ));
    assert!(
        undo_label(&doc).starts_with(&format!("Add note {note}")),
        "{}",
        undo_label(&doc)
    );
    let e = entry(&doc, note);
    assert_eq!(e["type"], "note", "{e}");
    assert!(e["view"].is_null(), "{e}");
    assert_eq!(e["broken"], false, "{e}");
    assert_eq!(e["text"], "CHECK", "{e}");
    let drawn = e["drawn"].as_array().unwrap();
    assert_eq!(drawn.len(), 1, "{e}");
    assert!(sides.contains(&drawn[0]["item"].as_u64().unwrap()), "{e}");
    assert!(drawn[0]["point"].is_string(), "{e}");
    let before = box_min(&e);

    // The rectangle's corner dragged to (80, 70): the note goes with it.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": sides[2],
               "rectangle": [[20, 30], [80, 70]]}),
    );
    let after = box_min(&entry(&doc, note));
    assert!(
        near(after[0], before[0] + 20.0) && near(after[1], before[1] + 20.0),
        "{before:?} {after:?}"
    );
    command(&mut doc, json!({"cmd": "undo"}));
    let undone = box_min(&entry(&doc, note));
    assert!(near(undone[0], before[0]) && near(undone[1], before[1]));

    // Its text edited.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": note,
               "text": "DEBURR"}),
    );
    assert_eq!(entry(&doc, note)["text"], "DEBURR");
    // On a point its arrow cannot slide: nothing changes, and it says why.
    let slid = command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": note,
               "slide": [5, 0]}),
    );
    assert_eq!(
        slid["warning"], "the arrow is on a point and cannot slide",
        "{slid}"
    );

    // Saved and read again: kept.
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
}

#[test]
fn a_notes_arrow_slides_along_a_drawn_side() {
    let (mut doc, _) = drawing();
    // The bottom side whole, by a click near its middle.
    let note = id_of(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "note", "picks": [[40, 30.2]], "at": [50, 20], "text": "EDGE"}),
    ));
    let e = entry(&doc, note);
    assert!(e["drawn"][0].get("point").is_none(), "{e}");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": note,
               "slide": [5, 0]}),
    );
    assert!(
        undo_label(&doc).starts_with("Move note"),
        "{}",
        undo_label(&doc)
    );
    let e = entry(&doc, note);
    assert!(
        near(e["at"][0].as_f64().unwrap(), 45.0) && near(e["at"][1].as_f64().unwrap(), 30.0),
        "{e}"
    );
    assert_eq!(e["broken"], false, "{e}");
}

#[test]
fn a_balloon_on_a_drawn_corner_takes_its_number() {
    let (mut doc, _) = drawing();
    // No number given: the sheet's first.
    let first = id_of(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "balloon", "picks": [[20.2, 30.1]], "at": [10, 15]}),
    ));
    assert!(
        undo_label(&doc).starts_with(&format!("Add balloon {first}")),
        "{}",
        undo_label(&doc)
    );
    let e = entry(&doc, first);
    assert_eq!(e["type"], "balloon", "{e}");
    assert!(e["view"].is_null(), "{e}");
    assert_eq!(e["broken"], false, "{e}");
    assert_eq!(e["text"], "1", "{e}");
    // The next one: the next number.
    let second = id_of(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "balloon", "picks": [[60.2, 50.1]], "at": [72, 62]}),
    ));
    assert_eq!(entry(&doc, second)["text"], "2");
    // A number given is its own.
    let given = id_of(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "balloon", "picks": [[60.2, 29.9]], "at": [72, 20], "text": "7"}),
    ));
    assert_eq!(entry(&doc, given)["text"], "7");
    // Renumbered by hand.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": first,
               "text": "4"}),
    );
    assert_eq!(entry(&doc, first)["text"], "4");
    // Dragged: one step, the balloon moved. Its arrow's tip stays on the
    // corner, the box's lower left: the whole box is compared.
    let before = entry(&doc, second)["box"].clone();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": second,
               "move": [3, 4]}),
    );
    assert!(
        undo_label(&doc).starts_with("Move balloon"),
        "{}",
        undo_label(&doc)
    );
    let after = entry(&doc, second)["box"].clone();
    assert!(after != before, "{before} {after}");
    // The arrow's tip did not move off the corner.
    assert_eq!(box_min(&entry(&doc, second)), [60.0, 50.0]);
}

#[test]
fn notes_and_balloons_on_what_is_drawn_are_refused_in_words() {
    let (mut doc, sides) = drawing();
    // A note needs its text.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "note", "picks": [[60.2, 50.1]], "at": [70, 60]}),
    );
    assert!(error.contains("needs its text"), "{error}");
    // A balloon's number is not blank.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "balloon", "picks": [[60.2, 50.1]], "at": [70, 60], "text": " "}),
    );
    assert!(error.contains("not blank"), "{error}");
    // One arrow, one pick.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "note", "picks": [{"item": sides[0]}, {"item": sides[1]}],
               "at": [70, 60], "text": "A"}),
    );
    assert!(error.contains("one line, circle or point"), "{error}");
    // A note has no datum letter.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "note", "picks": [{"item": sides[0]}], "at": [70, 60], "text": "A",
               "letter": "B"}),
    );
    assert!(
        error.contains("its text, a height and a place only"),
        "{error}"
    );
    // Nothing drawn near the click.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "balloon", "picks": [[200, 200]], "at": [210, 210]}),
    );
    assert!(error.contains("nothing drawn"), "{error}");
}

#[test]
fn a_dimension_of_what_is_drawn_snaps_as_it_is_dragged() {
    let (mut doc, _) = drawing();
    // The bottom side's length 10 mm below the rectangle: the spacing.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "dimension", "picks": [[40, 30.2]], "at": [40, 20]}),
    );
    // The top side's length 7 mm above it.
    let top = id_of(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "dimension", "picks": [[40, 49.8]], "at": [40, 57]}),
    ));
    assert_eq!(entry(&doc, top)["type"], "linear");
    // Dragged 2.5 mm up: on to 10 mm, the spacing of the one before.
    let drag = json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": top,
                      "move": [0, 2.5]});
    let answer = query(
        &doc,
        json!({"query": "drawing_snap", "command": drag, "free": false}),
    );
    assert_eq!(answer["snapped"], true, "{answer}");
    assert!(near(answer["spacing"].as_f64().unwrap(), 10.0), "{answer}");
    assert_eq!(answer["multiple"], 1, "{answer}");
    assert!(near(answer["move"][0].as_f64().unwrap(), 0.0), "{answer}");
    assert!(near(answer["move"][1].as_f64().unwrap(), 3.0), "{answer}");
    assert!(answer["preview"]["group"].is_object(), "{answer}");
    // Free (Shift or Alt): as dragged.
    let answer = query(
        &doc,
        json!({"query": "drawing_snap", "command": drag, "free": true}),
    );
    assert_eq!(answer["snapped"], false, "{answer}");
    assert!(near(answer["move"][1].as_f64().unwrap(), 2.5), "{answer}");

    // Snap to Grid on: the grid, in place of the spacing.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "grid": 5, "snap_grid": true}),
    );
    let answer = query(
        &doc,
        json!({"query": "drawing_snap", "command": drag, "free": false}),
    );
    assert_eq!(answer["snapped"], true, "{answer}");
    assert!(near(answer["grid"].as_f64().unwrap(), 5.0), "{answer}");
    assert!(answer.get("spacing").is_none(), "{answer}");

    // Center Dimension Text on too (mitcad#7441): its text in the middle,
    // dragged, and placed aside and centered.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "center_dimension_text": true}),
    );
    let id = drag["annotation"].as_u64().unwrap();
    let mut aside = drag.clone();
    aside["move"] = json!([3, 2.5]);
    let answer = query(
        &doc,
        json!({"query": "drawing_snap", "command": aside, "free": false}),
    );
    assert!(answer["text_offset"].is_null(), "{answer}");
    let line = answer["line_offset"].as_f64().unwrap();
    aside["move"] = answer["move"].clone();
    aside["on_grid"] = json!(true);
    command(&mut doc, aside);
    let made = entry(&doc, id);
    assert!(made["text_offset"].is_null(), "{made}");
    assert!(near(made["line_offset"].as_f64().unwrap(), line), "{made}");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "line_offset": line + 1.2, "text_offset": [4, 0]}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "center_text": true}),
    );
    let made = entry(&doc, id);
    assert!(made["text_offset"].is_null(), "{made}");
    assert!(near(made["line_offset"].as_f64().unwrap(), line), "{made}");
}

#[test]
fn a_notes_leader_on_what_is_drawn_snaps_to_45_degrees() {
    let (mut doc, _) = drawing();
    // Its text about 46 degrees up and to the right of the corner.
    let note = id_of(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "note", "picks": [[60.2, 50.1]], "at": [70, 60.5], "text": "A"}),
    ));
    let drag = json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": note,
                      "move": [0, 0.1]});
    let answer = query(
        &doc,
        json!({"query": "drawing_snap", "command": drag, "free": false}),
    );
    assert_eq!(answer["snapped"], true, "{answer}");
    assert!(near(answer["angle"].as_f64().unwrap(), 45.0), "{answer}");
    let answer = query(
        &doc,
        json!({"query": "drawing_snap", "command": drag, "free": true}),
    );
    assert_eq!(answer["snapped"], false, "{answer}");
}
