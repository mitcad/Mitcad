// SPDX-License-Identifier: MIT
//! A drawing sketch in a view with a break, and the design sketch's
//! commands with a panel on it (mitcad#6318), on the plate of
//! `drawing_sketch_5837_tests` (40 x 30 x 5, seen in the top view of
//! Drawing1 at 2:1).
//!
//! - The view's x 10 to 25 taken out to 4 mm of paper: a line across it is
//!   drawn in two pieces, its true size kept; what lies in the removed
//!   part is not drawn, has no marks and no click hits it; a click beyond
//!   the break picks and draws where the sheet shows it, one in the gap is
//!   refused in words.
//! - Offset, Mirror and Scale make plain lines and circles; an offset
//!   linked to its source is refused in words.
//! - The later corners of one chamfer keep the first one's value itself.
//! - An edge projected again is answered as reused, nothing new.
//! - The outline repairs, Equal Spacing and Auto Constrain work on a
//!   drawing sketch's lines and points.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

use super::drawing_sketch_5837_tests::{
    at, command, made, on, origin, plate, point, point_on_sheet, sketch_command, sketch_query,
    sketch_refused,
};

type P2 = [f64; 2];

fn edit(doc: &mut Document<MockKernel>, edits: Value) -> Value {
    command(
        doc,
        json!({"cmd": "edit_drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1,
               "edits": edits}),
    )
}

fn edit_refused(doc: &mut Document<MockKernel>, edits: Value) -> String {
    let c = json!({"cmd": "edit_drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1,
                   "edits": edits});
    match doc.command(&c.to_string()) {
        Ok(answer) => panic!("{c} was taken: {answer}"),
        Err(e) => e.to_string(),
    }
}

/// The plate's view at 2:1 with x 10 to 25 taken out to 4 mm of paper:
/// what lies beyond moves back by 13 mm of the view.
fn broken() -> (Document<MockKernel>, P2) {
    let mut doc = plate("2:1");
    let o = origin(&doc);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "add_break": {"direction": "horizontal", "from": on(o, 2.0, [10.0, 0.0]),
                             "to": on(o, 2.0, [25.0, 0.0]), "gap": 4.0}}),
    );
    assert!(at(origin(&doc), o), "the view stays where it was placed");
    (doc, o)
}

/// The lines a sheet draws in the sketch's group.
fn drawn_lines(doc: &Document<MockKernel>) -> Vec<(P2, P2)> {
    let answer = doc
        .query(&json!({"query": "drawing", "drawing": "D1"}).to_string())
        .unwrap();
    let answer: Value = serde_json::from_str(&answer).unwrap();
    answer["sheets"][0]["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["id"] == "V1S1")
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter(|i| i["line"].is_array())
        .map(|i| (point(&i["line"][0]), point(&i["line"][1])))
        .collect()
}

fn curve(answer: &Value, id: &str) -> Value {
    answer["curves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("no curve {id}: {answer}"))
        .clone()
}

fn curve_ids(answer: &Value) -> Vec<String> {
    answer["curves"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap().to_owned())
        .collect()
}

/// Whether two lines run between the same two points.
fn same_line(a: (P2, P2), b: (P2, P2)) -> bool {
    (at(a.0, b.0) && at(a.1, b.1)) || (at(a.0, b.1) && at(a.1, b.0))
}

#[test]
fn a_line_across_a_break_is_drawn_in_two_pieces_and_keeps_its_size() {
    let (mut doc, o) = broken();
    let line = made(&sketch_command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "start": [5.0, 5.0], "end": [35.0, 5.0]}),
    ));
    for c in [
        json!({"cmd": "sketch.add_constraint", "constraint": {"type": "horizontal", "line": line}}),
        json!({"cmd": "sketch.add_dimension", "dimension": {"type": "length", "line": line},
               "value": "30 mm"}),
    ] {
        sketch_command(&mut doc, c);
    }
    // Up to the band, and from it: 25 is drawn at 12, 35 at 22.
    let wanted = [
        (on(o, 2.0, [5.0, 5.0]), on(o, 2.0, [10.0, 5.0])),
        (on(o, 2.0, [12.0, 5.0]), on(o, 2.0, [22.0, 5.0])),
    ];
    let drawn = drawn_lines(&doc);
    assert_eq!(drawn.len(), 2, "{drawn:?}");
    let answer = sketch_query(&doc);
    let pieces = curve(&answer, &line)["pieces"].clone();
    assert_eq!(pieces.as_array().map(Vec::len), Some(2), "{pieces}");
    for (k, piece) in wanted.iter().enumerate() {
        assert!(drawn.iter().any(|d| same_line(*d, *piece)), "{drawn:?}");
        let answered = &pieces[k]["line"];
        assert!(
            same_line((point(&answered[0]), point(&answered[1])), *piece),
            "{pieces}"
        );
    }
    // The map names the break; the length stays true.
    assert_eq!(
        answer["map"]["breaks"],
        json!([{"axis": 0, "from": 10.0, "to": 25.0, "gap": 4.0}]),
        "{answer}"
    );
    let measured = answer["dimensions"][0]["measured"].as_f64().unwrap();
    assert!((measured - 30.0).abs() < 1e-6, "{answer}");
    // Its middle lies in the removed part: no symbol there. Its length runs
    // between its ends as they are drawn.
    assert_eq!(answer["marks"]["symbols"], json!([]), "{answer}");
    let shape = &answer["marks"]["dynamic"][0]["shape"];
    assert!(
        same_line(
            (point(&shape["a"]), point(&shape["b"])),
            (wanted[0].0, wanted[1].1)
        ),
        "{shape}"
    );
    assert!(shape["angle"].as_f64().unwrap().abs() < 1e-9, "{shape}");

    // The `sketch` form's map has the break too.
    let form = doc
        .query(
            &json!({"query": "drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1,
                    "form": "sketch"})
            .to_string(),
        )
        .unwrap();
    let form: Value = serde_json::from_str(&form).unwrap();
    assert_eq!(form["map"], answer["map"], "{form}");
}

#[test]
fn what_a_break_takes_out_is_not_drawn_and_not_hit() {
    let (mut doc, o) = broken();
    let circle = made(&sketch_command(
        &mut doc,
        json!({"cmd": "sketch.circle", "mode": "center", "center": [12.0, 20.0], "radius": 1.0}),
    ));
    let answer = sketch_query(&doc);
    let gone = curve(&answer, &circle);
    assert_eq!(gone["pieces"], json!([]), "{gone}");
    assert_eq!(answer["points"][0]["in_break"], true, "{answer}");
    // Beside the gap, 1.25 mm of the view from where the circle would be
    // with the view whole: nothing is there.
    let refusal = edit_refused(
        &mut doc,
        json!([{"op": "construction", "at": on(o, 2.0, [9.75, 20.0])}]),
    );
    assert!(
        refusal.contains("nothing of the sketch is there"),
        "{refusal}"
    );
    // A line drawn by clicks beyond the break lies where the view's own
    // geometry there is, and a click on it picks it.
    let drawn = edit(
        &mut doc,
        json!([{"op": "line", "points": [on(o, 2.0, [14.0, 10.0]), on(o, 2.0, [20.0, 10.0])]}]),
    );
    let line = drawn["entities"][2].as_str().unwrap().to_owned();
    let ends: Vec<P2> = sketch_query(&doc)["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| point(&p["at"]))
        .collect();
    for end in [[27.0, 10.0], [33.0, 10.0]] {
        assert!(ends.iter().any(|p| at(*p, end)), "{ends:?}");
    }
    edit(
        &mut doc,
        json!([{"op": "construction", "at": on(o, 2.0, [17.0, 10.3])}]),
    );
    assert_eq!(curve(&sketch_query(&doc), &line)["construction"], true);
    // A point in the gap itself is refused in words.
    let refusal = edit_refused(
        &mut doc,
        json!([{"op": "line", "points": [on(o, 2.0, [5.0, 10.0]), on(o, 2.0, [11.0, 10.0])]}]),
    );
    assert!(
        refusal.contains("the view leaves this part out"),
        "{refusal}"
    );
}

#[test]
fn offset_mirror_and_scale_make_plain_curves() {
    let mut doc = plate("2:1");
    let o = origin(&doc);
    sketch_command(
        &mut doc,
        json!({"cmd": "sketch.rectangle", "mode": "two_point", "a": [5.0, 5.0], "b": [15.0, 15.0]}),
    );
    let sides = curve_ids(&sketch_query(&doc));
    assert_eq!(sides.len(), 4, "{sides:?}");
    // Linked to its source: refused, nothing made.
    let linked = json!({"cmd": "sketch.offset", "curves": sides, "distance": "2 mm"});
    let refusal = sketch_refused(&mut doc, linked);
    assert!(refusal.contains("as plain curves"), "{refusal}");
    let offset = sketch_command(
        &mut doc,
        json!({"cmd": "sketch.offset", "curves": sides, "distance": "2 mm", "constrained": false}),
    );
    assert_eq!(offset["made"].as_array().map(Vec::len), Some(4), "{offset}");
    let answer = sketch_query(&doc);
    assert_eq!(curve_ids(&answer).len(), 8, "{answer}");
    assert_eq!(answer["dimensions"], json!([]), "{answer}");
    let has = |answer: &Value, p: P2| {
        answer["points"]
            .as_array()
            .unwrap()
            .iter()
            .any(|q| at(point(&q["at"]), p))
    };
    assert!(
        (has(&answer, [3.0, 3.0]) && has(&answer, [17.0, 17.0]))
            || (has(&answer, [7.0, 7.0]) && has(&answer, [13.0, 13.0])),
        "2 mm to one side: {answer}"
    );

    // Mirrored about a line drawn along x 20.
    let axis = made(&sketch_command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "start": [20.0, 0.0], "end": [20.0, 25.0]}),
    ));
    let mirrored = sketch_command(
        &mut doc,
        json!({"cmd": "sketch.mirror", "entities": sides, "axis": axis}),
    );
    assert_eq!(
        mirrored["made"].as_array().map(Vec::len),
        Some(4),
        "{mirrored}"
    );
    let answer = sketch_query(&doc);
    for corner in [[35.0, 5.0], [25.0, 15.0]] {
        point_on_sheet(&answer, on(o, 2.0, corner));
    }

    // Scaled about its own centre: twice the radius.
    let circle = made(&sketch_command(
        &mut doc,
        json!({"cmd": "sketch.circle", "mode": "center", "center": [10.0, 25.0], "radius": 1.5}),
    ));
    sketch_command(
        &mut doc,
        json!({"cmd": "sketch.scale", "entities": [circle], "factor": 2.0, "center": [10.0, 25.0]}),
    );
    let arc = curve(&sketch_query(&doc), &circle)["arc"].clone();
    assert!(
        (arc["radius"].as_f64().unwrap() - 6.0).abs() < 1e-6,
        "3 mm at 2:1: {arc}"
    );
}

#[test]
fn every_corner_of_one_chamfer_keeps_the_value_itself() {
    let mut doc = plate("2:1");
    let parameters = doc.parameters().len();
    sketch_command(
        &mut doc,
        json!({"cmd": "sketch.rectangle", "mode": "two_point", "a": [5.0, 5.0], "b": [35.0, 25.0]}),
    );
    let sides = curve_ids(&sketch_query(&doc));
    sketch_command(
        &mut doc,
        json!({"cmd": "sketch.chamfer", "curves": sides, "distance": "2 mm"}),
    );
    let answer = sketch_query(&doc);
    assert_eq!(curve_ids(&answer).len(), 8, "{answer}");
    let dimensions = answer["dimensions"].as_array().unwrap();
    assert!(dimensions.len() >= 4, "{answer}");
    for d in dimensions {
        // Not the name a parameter had while the command ran.
        assert_eq!(d["value"], "2 mm", "{answer}");
        assert!(
            (d["measured"].as_f64().unwrap() - 2.0).abs() < 1e-6,
            "{answer}"
        );
    }
    assert_eq!(answer["solved"], true, "{answer}");
    assert_eq!(doc.parameters().len(), parameters);
    // Edited again it still solves with them.
    sketch_command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "start": [10.0, 10.0], "end": [20.0, 12.0]}),
    );
    assert_eq!(sketch_query(&doc)["solved"], true);
}

#[test]
fn an_edge_projected_again_is_answered_as_reused() {
    let mut doc = plate("1:1");
    let o = origin(&doc);
    let click = json!([{"op": "project", "at": on(o, 1.0, [20.0, 0.0])}]);
    let first = edit(&mut doc, click.clone());
    assert_eq!(first["entities"].as_array().map(Vec::len), Some(3));
    assert_eq!(first["reused"], json!([]), "{first}");
    let again = edit(&mut doc, click);
    assert_eq!(again["entities"], json!([]), "{again}");
    assert_eq!(again["reused"], first["entities"], "{again}");
    assert_eq!(curve_ids(&sketch_query(&doc)).len(), 1);
}

#[test]
fn an_outline_is_joined_closed_and_checked() {
    let mut doc = plate("1:1");
    let first = made(&sketch_command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "start": [5.0, 5.0], "end": [15.0, 5.0]}),
    ));
    sketch_command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "start": [15.02, 5.0], "end": [15.0, 15.0]}),
    );
    let joined = sketch_command(
        &mut doc,
        json!({"cmd": "sketch.join_open_ends", "tolerance": 0.05}),
    );
    assert_eq!(joined["changed"], true, "{joined}");
    assert_eq!(
        joined["repair"]["joined"].as_array().map(Vec::len),
        Some(1),
        "{joined}"
    );
    sketch_command(
        &mut doc,
        json!({"cmd": "sketch.close_with_line", "curve": first}),
    );
    let closed = sketch_query(&doc);
    assert_eq!(curve_ids(&closed).len(), 3, "{closed}");
    // Nothing left to repair, and a check alone changes nothing.
    let checked = sketch_command(&mut doc, json!({"cmd": "sketch.check"}));
    assert_eq!(checked["changed"], false, "{checked}");
    assert_eq!(checked["repair"]["unresolved"], 0, "{checked}");
    assert_eq!(sketch_query(&doc)["curves"], closed["curves"]);
}

#[test]
fn points_are_spaced_evenly_by_one_value() {
    let mut doc = plate("1:1");
    let o = origin(&doc);
    let anchors: Vec<String> = [0.0, 4.0, 12.0]
        .iter()
        .map(|x| {
            let added = sketch_command(
                &mut doc,
                json!({"cmd": "sketch.add_point", "at": [x, 40.0]}),
            );
            added["entities"][0].as_str().unwrap().to_owned()
        })
        .collect();
    sketch_command(
        &mut doc,
        json!({"cmd": "sketch.add_equal_spacing", "anchors": anchors, "mode": "horizontal",
               "spacing": "5 mm"}),
    );
    let answer = sketch_query(&doc);
    assert_eq!(answer["solved"], true, "{answer}");
    assert_eq!(answer["dimensions"][0]["value"], "5 mm", "{answer}");
    let mut across: Vec<f64> = answer["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| point(&p["sheet"])[0] - o[0])
        .collect();
    across.sort_by(f64::total_cmp);
    assert_eq!(across.len(), 3, "{answer}");
    for pair in across.windows(2) {
        assert!((pair[1] - pair[0] - 5.0).abs() < 1e-6, "{across:?}");
    }
}

#[test]
fn auto_constrain_holds_a_level_line_level() {
    let mut doc = plate("1:1");
    let parameters = doc.parameters().len();
    sketch_command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "start": [5.0, 5.0], "end": [15.0, 5.001]}),
    );
    let answer = sketch_command(
        &mut doc,
        json!({"cmd": "sketch.auto_constrain", "dimensions": false}),
    );
    assert_eq!(answer["added"]["horizontal"], 1, "{answer}");
    let as_sketch = doc
        .query(
            &json!({"query": "drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1,
                    "form": "sketch"})
            .to_string(),
        )
        .unwrap();
    let as_sketch: Value = serde_json::from_str(&as_sketch).unwrap();
    assert!(
        as_sketch["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k["type"] == "horizontal"),
        "{as_sketch}"
    );
    assert_eq!(doc.parameters().len(), parameters);
}
