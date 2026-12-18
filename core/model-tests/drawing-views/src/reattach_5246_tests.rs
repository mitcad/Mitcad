// SPDX-License-Identifier: MIT
//! Re-attach with the type reset and to another view (mitcad#5246) on the
//! mock kernel: `edit_drawing_annotation`'s `picks` with `"type":
//! "dimension"` lets the picks choose a dimension's type as a new one's
//! Auto (a linear dimension between two points becomes a circle's
//! diameter, or a single edge's length), its format and tolerance kept;
//! with `view` the annotation moves to that view of its sheet, its id and
//! settings kept, a note's text where it stands; each one undo step.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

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

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

/// A note's arrowhead's point on the sheet: its group's (`A<id>`) first
/// fill.
fn arrow_tip(doc: &Document<MockKernel>, id: u64) -> [f64; 2] {
    let groups = sheet(doc)["groups"].clone();
    let group = groups
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}").as_str())
        .unwrap_or_else(|| panic!("no group of annotation {id}"))
        .clone();
    group["items"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|i| i.get("fill"))
        .map(|points| point(&points[0]))
        .unwrap_or_else(|| panic!("annotation {id} has no arrowhead"))
}

fn value(entry: &Value) -> f64 {
    entry["value"].as_f64().unwrap()
}

fn line(start: [f64; 2], end: [f64; 2]) -> CurveGeometry {
    CurveGeometry::Line {
        start: [start[0], start[1], 20.0],
        end: [end[0], end[1], 20.0],
    }
}

fn circle(center: [f64; 2], radius: f64) -> CurveGeometry {
    let start = [center[0] + radius, center[1], 20.0];
    CurveGeometry::Circle {
        center: [center[0], center[1], 20.0],
        normal: [0.0, 0.0, 1.0],
        radius,
        start,
        end: start,
    }
}

/// A 40 x 30 x 20 block (F2.b0) whose top the kernel lists with four
/// edges: 0 the front edge (y 0), 1 the right edge (x 40), 2 the back
/// edge (y 30) and 3 a hole of radius 3 at (10, 8). Drawing1 has its
/// front view (view 1, at 1:1) and the top view above it (view 2).
/// Returns the edges' names.
fn plate() -> (Document<MockKernel>, Vec<String>) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    assert!(names.len() >= 4, "{names:?}");
    let curves = [
        line([0.0, 0.0], [40.0, 0.0]),
        line([40.0, 0.0], [40.0, 30.0]),
        line([0.0, 30.0], [40.0, 30.0]),
        circle([10.0, 8.0], 3.0),
    ];
    {
        let mut edge_curves = doc.kernel().edge_curves.borrow_mut();
        for (name, curve) in names.iter().zip(curves) {
            edge_curves.insert(name.clone(), curve);
        }
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "above"}),
    );
    (doc, names.into_iter().take(4).collect())
}

fn edge(name: &str) -> Value {
    json!({"body": "F2.b0", "edge": name})
}

fn end_of(name: &str, end: &str) -> Value {
    json!({"body": "F2.b0", "edge": name, "point": end})
}

/// A Linear Dimension on the top view between the front edge's two ends,
/// 40, with a tolerance and a text before its value; its id.
fn two_point_dimension(doc: &mut Document<MockKernel>, names: &[String]) -> u64 {
    let added = command(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 2, "type": "linear",
               "picks": [end_of(&names[0], "start"), end_of(&names[0], "end")],
               "tolerance": {"type": "symmetric", "value": 0.1}, "format": {"before": "2 x"}}),
    );
    let id = added["annotation"].as_u64().unwrap();
    let entry = annotation(doc, id);
    assert_eq!(entry["type"], "linear", "{entry}");
    assert!(near(value(&entry), 40.0), "{entry}");
    id
}

#[test]
fn a_linear_dimension_re_attached_with_auto_becomes_a_diameter_or_an_edges_length() {
    let (mut doc, names) = plate();
    let id = two_point_dimension(&mut doc, &names);
    let before = annotation(&doc, id);

    // To the hole alone with Auto: its diameter, the format and the
    // tolerance kept; one undo step.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "type": "dimension", "picks": [edge(&names[3])]}),
    );
    assert_eq!(undo_label(&doc), format!("Edit dimension {id} of Drawing1"));
    let diameter = annotation(&doc, id);
    assert_eq!(diameter["type"], "diameter", "{diameter}");
    assert!(near(value(&diameter), 6.0), "{diameter}");
    assert_eq!(diameter["tolerance"], before["tolerance"], "{diameter}");
    assert_eq!(diameter["format"], before["format"], "{diameter}");
    assert_eq!(diameter["view"], 2, "{diameter}");
    assert!(
        diameter.get("along").is_none_or(Value::is_null),
        "{diameter}"
    );

    // One undo: the Linear Dimension between its two points again.
    command(&mut doc, json!({"cmd": "undo"}));
    let undone = annotation(&doc, id);
    assert_eq!(undone["type"], "linear", "{undone}");
    assert_eq!(undone["picks"], before["picks"], "{undone}");
    assert!(near(value(&undone), 40.0), "{undone}");

    // To the right edge alone with Auto: its length, between its ends,
    // along it (the old horizontal measures nothing there).
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "type": "dimension", "picks": [edge(&names[1])]}),
    );
    let length = annotation(&doc, id);
    assert_eq!(length["type"], "linear", "{length}");
    assert_eq!(length["along"], "vertical", "{length}");
    assert!(near(value(&length), 30.0), "{length}");
    assert_eq!(length["picks"][0]["edge"], names[1].as_str(), "{length}");
    assert_eq!(length["picks"][0]["point"], "start", "{length}");
    assert_eq!(length["picks"][1]["point"], "end", "{length}");
    assert_eq!(length["tolerance"], before["tolerance"], "{length}");
    assert_eq!(length["format"], before["format"], "{length}");
}

#[test]
fn a_dimension_re_attached_keeps_its_type_where_the_picks_fit_it() {
    let (mut doc, names) = plate();
    let id = two_point_dimension(&mut doc, &names);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "line_offset": 12, "text_offset": [3, 0]}),
    );
    let before = annotation(&doc, id);
    // Auto with the back edge's ends: linear, horizontal, its line's and
    // text's place kept.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "type": "dimension",
               "picks": [end_of(&names[2], "start"), end_of(&names[2], "end")]}),
    );
    let after = annotation(&doc, id);
    assert_eq!(after["type"], "linear", "{after}");
    assert_eq!(after["along"], before["along"], "{after}");
    assert!(
        near(after["line_offset"].as_f64().unwrap(), 12.0),
        "{after}"
    );
    assert_eq!(after["text_offset"], before["text_offset"], "{after}");
    assert!(near(value(&after), 40.0), "{after}");

    // A type given: the hole's radius; its dimension line's place goes
    // (a radius reads it otherwise), its text's stays.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "type": "radius", "picks": [edge(&names[3])]}),
    );
    let radius = annotation(&doc, id);
    assert_eq!(radius["type"], "radius", "{radius}");
    assert!(near(value(&radius), 3.0), "{radius}");
    assert!(
        radius.get("line_offset").is_none_or(Value::is_null),
        "{radius}"
    );
    assert_eq!(radius["text_offset"], before["text_offset"], "{radius}");
    assert_eq!(radius["tolerance"], before["tolerance"], "{radius}");
}

#[test]
fn a_dimension_re_attached_to_another_view_moves_to_it() {
    let (mut doc, names) = plate();
    let id = two_point_dimension(&mut doc, &names);
    let before = annotation(&doc, id);
    // The front edge's ends as the front view sees them: the top's front
    // line, 40 long.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "type": "dimension", "view": 1,
               "picks": [end_of(&names[0], "start"), end_of(&names[0], "end")]}),
    );
    let moved = annotation(&doc, id);
    assert_eq!(moved["view"], 1, "{moved}");
    assert_eq!(moved["type"], "linear", "{moved}");
    assert!(near(value(&moved), 40.0), "{moved}");
    assert_eq!(moved["tolerance"], before["tolerance"], "{moved}");
    assert_eq!(moved["format"], before["format"], "{moved}");
    assert_eq!(moved["broken"], false, "{moved}");
    // One undo: on the top view again.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(annotation(&doc, id)["view"], 2);
}

#[test]
fn a_note_re_attached_to_another_view_keeps_its_text_where_it_stands() {
    let (mut doc, names) = plate();
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 2, "type": "note",
               "picks": [edge(&names[1])], "text": "DEBURR"}),
    );
    let id = added["annotation"].as_u64().unwrap();
    // Its text put where the user wants it (a new note has none of its
    // own: the default shift).
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "text_offset": [6, 4]}),
    );
    let tip = arrow_tip(&doc, id);
    let label = [tip[0] + 6.0, tip[1] + 4.0];

    let reattach = json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
                          "view": 1, "picks": [edge(&names[0])]});
    command(&mut doc, reattach.clone());
    assert_eq!(undo_label(&doc), format!("Edit note {id} of Drawing1"));
    let note = annotation(&doc, id);
    assert_eq!(note["view"], 1, "{note}");
    assert_eq!(note["text"], "DEBURR", "{note}");
    assert_eq!(note["picks"][0]["edge"], names[0].as_str(), "{note}");
    let moved_tip = arrow_tip(&doc, id);
    let offset = point(&note["text_offset"]);
    assert!(
        near(moved_tip[0] + offset[0], label[0]) && near(moved_tip[1] + offset[1], label[1]),
        "{note}"
    );
    // One undo: on the top view again, its tip where it was.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(annotation(&doc, id)["view"], 2);
    let back = arrow_tip(&doc, id);
    assert!(near(back[0], tip[0]) && near(back[1], tip[1]), "{back:?}");

    // On the front view it goes where that view goes.
    command(&mut doc, reattach);
    let on_front = arrow_tip(&doc, id);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": [10, 0]}),
    );
    let after = arrow_tip(&doc, id);
    assert!(
        near(after[0], on_front[0] + 10.0) && near(after[1], on_front[1]),
        "{on_front:?} -> {after:?}"
    );
}

#[test]
fn a_new_type_or_view_is_refused_where_it_does_not_fit() {
    let (mut doc, names) = plate();
    let id = two_point_dimension(&mut doc, &names);
    let note = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 2, "type": "note",
               "picks": [edge(&names[1])], "text": "DEBURR"}),
    )["annotation"]
        .as_u64()
        .unwrap();
    // Without the picks.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "type": "dimension"}),
    );
    assert!(error.contains("with the picks"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id, "view": 1}),
    );
    assert!(error.contains("with the picks"), "{error}");
    // A type for a note, a dimension's type that is not a dimension's.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": note,
               "type": "dimension", "picks": [edge(&names[0])]}),
    );
    assert!(error.contains("takes another type"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "type": "note", "picks": [edge(&names[3])]}),
    );
    assert!(error.contains("a dimension re-attached is"), "{error}");
    // A view the sheet does not have.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "view": 9, "picks": [edge(&names[3])]}),
    );
    assert!(error.contains("view of its own sheet"), "{error}");
    // Refused, nothing changed.
    let entry = annotation(&doc, id);
    assert_eq!(entry["type"], "linear", "{entry}");
    assert_eq!(entry["view"], 2, "{entry}");
}
