// SPDX-License-Identifier: MIT
//! Re-attach for every annotation on a view (mitcad#4574) on the mock
//! kernel: an annotation given other picks through
//! `edit_drawing_annotation`'s `picks` keeps its settings and its place (a
//! dimension's line and text offsets, a note's text where it stands on the
//! sheet, a weld symbol's welds), one undo step; `drawing_pick` asked of an
//! annotation's own pick answers how its view shows it (Re-attach marks
//! the pick it asks for), `"pick": null` for one the view does not find.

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

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn refused_query(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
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

/// The points of a drawn annotation's (`A<id>`) items of one kind.
fn items_of(doc: &Document<MockKernel>, id: u64, kind: &str) -> Vec<Vec<[f64; 2]>> {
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
        .filter_map(|i| i.get(kind))
        .map(|points| points.as_array().unwrap().iter().map(point).collect())
        .collect()
}

/// A note's arrowhead's point on the sheet.
fn arrow_tip(doc: &Document<MockKernel>, id: u64) -> [f64; 2] {
    items_of(doc, id, "fill")
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("annotation {id} has no arrowhead"))[0]
}

fn pick(edge: &str) -> Value {
    json!({"body": "F2.b0", "edge": edge})
}

/// A 40 x 30 x 20 block at the origin, the kernel listing two edges of
/// it: the front's left and right upright sides; a drawing with a front
/// view at 1:1, centred on the block (its front 80..120 x 110..130 on the
/// sheet: the left side at x 80, the right at x 120). Returns the edges'
/// names.
fn block() -> (Document<MockKernel>, Vec<String>) {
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
    assert!(names.len() >= 2, "{names:?}");
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        curves.insert(
            names[0].clone(),
            CurveGeometry::Line {
                start: [0.0, 0.0, 0.0],
                end: [0.0, 0.0, 20.0],
            },
        );
        curves.insert(
            names[1].clone(),
            CurveGeometry::Line {
                start: [40.0, 0.0, 0.0],
                end: [40.0, 0.0, 20.0],
            },
        );
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    (doc, names)
}

#[test]
fn a_dimension_re_attached_keeps_its_settings_and_its_place() {
    let (mut doc, names) = block();
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "picks": [pick(&names[0]), pick(&names[1])],
               "tolerance": {"type": "symmetric", "value": 0.1}, "format": {"before": "2 x"}}),
    );
    let id = added["annotation"].as_u64().unwrap();
    // Its line and its text put where the user wants them.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "line_offset": 12, "text_offset": [3, 0]}),
    );
    let before = annotation(&doc, id);
    assert_eq!(before["label"], "2 x 40 ±0.1", "{before}");

    // Its second pick re-attached to the right side's upper end, its first
    // kept: one edit, the tolerance, format and place kept.
    let second = json!({"body": "F2.b0", "edge": names[1], "point": "end"});
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "picks": [before["picks"][0].clone(), second]}),
    );
    assert_eq!(undo_label(&doc), format!("Edit dimension {id} of Drawing1"));
    let after = annotation(&doc, id);
    assert_eq!(after["picks"][0], before["picks"][0], "{after}");
    assert_eq!(after["picks"][1]["point"], "end", "{after}");
    assert_eq!(after["label"], "2 x 40 ±0.1", "{after}");
    assert_eq!(after["tolerance"], before["tolerance"], "{after}");
    assert_eq!(after["format"], before["format"], "{after}");
    assert!(
        near(after["line_offset"].as_f64().unwrap(), 12.0),
        "{after}"
    );
    let shift = point(&after["text_offset"]);
    assert!(near(shift[0], 3.0) && near(shift[1], 0.0), "{after}");

    // Undo: the picks as they were, in one step.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(annotation(&doc, id)["picks"], before["picks"]);
}

#[test]
fn a_note_re_attached_keeps_its_text_where_it_stands() {
    let (mut doc, names) = block();
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "note",
               "picks": [[80, 115]], "text": "DEBURR"}),
    );
    let id = added["annotation"].as_u64().unwrap();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "text_offset": [6, 4]}),
    );
    let tip = arrow_tip(&doc, id);
    assert!(near(tip[0], 80.0) && near(tip[1], 115.0), "{tip:?}");
    // Its shoulder on the sheet: the tip and its text's offset.
    let label = [tip[0] + 6.0, tip[1] + 4.0];

    // Re-attached to the right side: its arrow goes there, its text stays.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "picks": [pick(&names[1])]}),
    );
    assert_eq!(undo_label(&doc), format!("Edit note {id} of Drawing1"));
    let note = annotation(&doc, id);
    assert_eq!(note["picks"][0]["edge"], names[1].as_str(), "{note}");
    assert_eq!(note["text"], "DEBURR", "{note}");
    let tip = arrow_tip(&doc, id);
    assert!(near(tip[0], 120.0) && near(tip[1], 115.0), "{tip:?}");
    let offset = point(&note["text_offset"]);
    assert!(
        near(tip[0] + offset[0], label[0]) && near(tip[1] + offset[1], label[1]),
        "{note}"
    );
}

#[test]
fn a_weld_symbol_re_attached_keeps_its_welds() {
    let (mut doc, names) = block();
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "weld",
               "picks": [pick(&names[0])],
               "weld": {"arrow_side": {"symbol": "v", "penetration": 8},
                        "other_side": {"symbol": "back_weld"}, "field": true}}),
    );
    let id = added["annotation"].as_u64().unwrap();
    let before = annotation(&doc, id);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "picks": [pick(&names[1])]}),
    );
    let after = annotation(&doc, id);
    assert_eq!(after["picks"][0]["edge"], names[1].as_str(), "{after}");
    assert_eq!(after["weld"], before["weld"], "{after}");
    assert_eq!(after["label"], before["label"], "{after}");
}

#[test]
fn drawing_pick_answers_an_annotations_own_pick() {
    let (doc, names) = block();
    // The right side as the front view shows it: a line at x 120.
    let answer = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "pick": pick(&names[1])}),
    );
    assert_eq!(answer["pick"]["edge"], names[1].as_str(), "{answer}");
    assert_eq!(answer["seen"], "line", "{answer}");
    let line = &answer["items"][0]["line"];
    let (a, b) = (point(&line[0]), point(&line[1]));
    assert!(near(a[0], 120.0) && near(b[0], 120.0), "{answer}");
    assert!(
        near(a[1].min(b[1]), 110.0) && near(a[1].max(b[1]), 130.0),
        "{answer}"
    );
    // One the view does not find (a broken pick): no pick, nothing shown.
    let gone = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
               "pick": {"body": "F2.b0", "edge": "E{F2:start|F2:end}"}}),
    );
    assert!(gone["pick"].is_null(), "{gone}");
    // Asked of a pick, the view is given; neither a point nor a pick: no
    // answer.
    let error = refused_query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "pick": pick(&names[1])}),
    );
    assert!(error.contains("the view is needed"), "{error}");
    let error = refused_query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1}),
    );
    assert!(error.contains("at a sheet point"), "{error}");
    // A click's point as before.
    let clicked = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "at": [120, 120]}),
    );
    assert_eq!(clicked["pick"]["edge"], names[1].as_str(), "{clicked}");
}
