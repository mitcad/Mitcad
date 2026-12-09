// SPDX-License-Identifier: MIT
//! Edge break symbols on drawings' views (ISO 13715, mitcad#3793) on the
//! mock kernel: the reported external corners (`+1`, `-1`) and an internal
//! corner of a dovetail O-ring groove's cross-section with a range, drawn
//! by ISO 13715 whatever the drawing's standard and without a feature in
//! the design; edited as a whole, undone and redone, moved, kept in the
//! design file, following its view's scale, broken when the view no longer
//! shows what it picks, and refused on another type and when its limits do
//! not fit its type.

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
        .unwrap_or_else(|| panic!("no annotation {id}: {}", sheet(doc)["annotations"]))
}

/// The symbol's group on the sheet.
fn group(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}").as_str())
        .cloned()
        .unwrap_or_else(|| panic!("no group of annotation {id}"))
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
}

/// The texts of a group, top to bottom as listed, with their places.
fn texts(group: &Value) -> Vec<(String, [f64; 2])> {
    group["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| Some((i["text"].as_str()?.to_owned(), point(&i["at"]))))
        .collect()
}

fn words(group: &Value) -> Vec<String> {
    texts(group).into_iter().map(|(t, _)| t).collect()
}

/// Whether the group has a line from `a` to `b`.
fn has_line(group: &Value, a: [f64; 2], b: [f64; 2]) -> bool {
    group["items"].as_array().unwrap().iter().any(|i| {
        i.get("line")
            .is_some_and(|l| near(point(&l[0]), a) && near(point(&l[1]), b))
    })
}

/// The level lines through a height, by their ends left to right.
fn level_lines(group: &Value, y: f64) -> Vec<(f64, f64)> {
    group["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| {
            let line = i.get("line")?;
            let (a, b) = (point(&line[0]), point(&line[1]));
            ((a[1] - y).abs() < 1e-6 && (b[1] - y).abs() < 1e-6)
                .then_some((a[0].min(b[0]), a[0].max(b[0])))
        })
        .collect()
}

/// The arrowhead's tip: its fill's first point.
fn arrow_tip(group: &Value) -> [f64; 2] {
    group["items"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|i| i.get("fill").map(|f| point(&f[0])))
        .unwrap_or_else(|| panic!("no arrowhead: {group}"))
}

/// A 40 x 30 x 20 block (F2.b0) standing for a part whose cross-section
/// the front view shows (1:1, the model's x 0..40 and z 0..20 at sheet x
/// 80..120 and y 110..130; the view shows that block alone), and a second
/// block (F4.b0). Three of the
/// first block's edges run along y, so the front view sees each end on as
/// a corner: 0 the top right external corner (x 40, z 20: sheet 120, 130),
/// 1 the top left one (x 0, z 20: sheet 80, 130), 2 the internal corner at
/// the bottom of a dovetail O-ring groove cut into the top (x 14, z 16:
/// sheet 94, 126). Returns the three edges' names.
fn grooved() -> (Document<MockKernel>, Vec<String>) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [50, 0], "width": 20, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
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
        .take(3)
        .collect();
    assert_eq!(names.len(), 3, "{names:?}");
    let along_y = |x: f64, z: f64| CurveGeometry::Line {
        start: [x, 0.0, z],
        end: [x, 30.0, z],
    };
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        curves.insert(names[0].clone(), along_y(40.0, 20.0));
        curves.insert(names[1].clone(), along_y(0.0, 20.0));
        curves.insert(names[2].clone(), along_y(14.0, 16.0));
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1",
               "subject": {"type": "bodies", "bodies": [{"body": "F2.b0"}]}}),
    );
    (doc, names)
}

fn corner(edge: &str) -> Value {
    json!({"body": "F2.b0", "edge": edge, "point": "start"})
}

#[test]
fn the_reported_external_corners_read_plus_one_and_minus_one() {
    let (mut doc, names) = grooved();
    let file =
        |doc: &Document<MockKernel>| -> Value { serde_json::from_str(&doc.to_json()).unwrap() };
    let features = file(&doc)["features"].clone();
    // A passing of up to 1: its reference line starts where it was placed
    // and runs away from the arrow.
    let plus = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "edge_break",
               "picks": [corner(&names[0])], "at": [130, 140],
               "edge_break": {"deviation": "passing", "upper": 1}}),
    )["annotation"]
        .as_u64()
        .unwrap();
    assert_eq!(
        undo_label(&doc),
        format!("Add edge break symbol {plus} to Drawing1")
    );
    let entry = annotation(&doc, plus);
    assert_eq!(entry["type"], "edge_break");
    assert_eq!(entry["broken"], false, "{entry}");
    assert_eq!(entry["label"], "passing +1");
    let drawn = group(&doc, plus);
    assert_eq!(drawn["class"], "edge-break-symbol");
    assert_eq!(words(&drawn), ["+1"]);
    // The arrow on the corner, its line to the reference line's start.
    assert!(near(arrow_tip(&drawn), [120.0, 130.0]), "{drawn}");
    assert!(has_line(&drawn, [120.0, 130.0], [130.0, 140.0]), "{drawn}");
    let reference = level_lines(&drawn, 140.0);
    assert!(
        reference
            .iter()
            .any(|(from, to)| (from - 130.0).abs() < 1e-6 && *to > 130.0),
        "{drawn}"
    );
    // The text in the symbol's corner, above the reference line.
    assert!(texts(&drawn)[0].1[1] > 140.0, "{drawn}");

    // An undercut of up to 1 on the other corner, its line to the left.
    let minus = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "edge_break",
               "picks": [corner(&names[1])], "at": [50, 140],
               "edge_break": {"deviation": "undercut", "lower": -1}}),
    )["annotation"]
        .as_u64()
        .unwrap();
    assert_eq!(annotation(&doc, minus)["label"], "undercut -1");
    let left = group(&doc, minus);
    assert_eq!(words(&left), ["-1"]);
    assert!(
        level_lines(&left, 140.0)
            .iter()
            .any(|(from, to)| (to - 50.0).abs() < 1e-6 && *from < 50.0),
        "{left}"
    );

    // ISO 13715 whatever the drawing's standard.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "standard": "asme"}),
    );
    assert_eq!(group(&doc, plus), drawn);
    assert_eq!(group(&doc, minus), left);
    // No feature in the design for them: it keeps its nominal shape.
    assert_eq!(file(&doc)["features"], features);
    // Left out, an undercut's sign alone.
    let plain = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "edge_break",
               "picks": [corner(&names[0])], "at": [130, 100]}),
    )["annotation"]
        .as_u64()
        .unwrap();
    assert_eq!(words(&group(&doc, plain)), ["-"]);
}

#[test]
fn an_internal_corner_of_a_dovetail_groove_takes_limits_that_are_edited_moved_and_kept() {
    let (mut doc, names) = grooved();
    // A rounding of 0.2 to 0.8 left in the groove's internal corner: the
    // machinist's cutter may have any corner radius in it.
    let id = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "edge_break",
               "picks": [corner(&names[2])], "at": [104, 150],
               "edge_break": {"deviation": "passing", "upper": 0.8, "lower": 0.2}}),
    )["annotation"]
        .as_u64()
        .unwrap();
    let entry = annotation(&doc, id);
    assert_eq!(entry["broken"], false, "{entry}");
    assert_eq!(entry["label"], "passing +0.8 / +0.2");
    let drawn = group(&doc, id);
    assert!(near(arrow_tip(&drawn), [94.0, 126.0]), "{drawn}");
    let written = texts(&drawn);
    assert_eq!(written.len(), 2, "{drawn}");
    assert_eq!(written[0].0, "+0.8");
    assert_eq!(written[1].0, "+0.2");
    assert!(
        written[0].1[1] > written[1].1[1],
        "the upper above: {drawn}"
    );

    // Edited as a whole: a relief of 0.1 to 0.5 instead.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "edge_break": {"deviation": "undercut", "upper": -0.1, "lower": -0.5}}),
    );
    assert_eq!(
        undo_label(&doc),
        format!("Edit edge break symbol {id} of Drawing1")
    );
    assert_eq!(annotation(&doc, id)["label"], "undercut -0.1 / -0.5");
    assert_eq!(words(&group(&doc, id)), ["-0.1", "-0.5"]);
    // Either way by one size: written once.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "edge_break": {"deviation": "either", "upper": 0.05, "lower": -0.05}}),
    );
    assert_eq!(words(&group(&doc, id)), ["±0.05"]);
    // Undone and redone.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(words(&group(&doc, id)), ["-0.1", "-0.5"]);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(words(&group(&doc, id)), ["±0.05"]);

    // Moved by a drag: its reference line by the drag, the arrow staying.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "move": [5, -2]}),
    );
    assert_eq!(
        undo_label(&doc),
        format!("Move edge break symbol {id} of Drawing1")
    );
    let offset = point(&annotation(&doc, id)["text_offset"]);
    assert!(near(offset, [15.0, 22.0]), "{offset:?}");
    let moved = group(&doc, id);
    assert!(near(arrow_tip(&moved), [94.0, 126.0]), "{moved}");
    assert!(has_line(&moved, [94.0, 126.0], [109.0, 148.0]), "{moved}");

    // The view at 2:1: the arrow follows the corner, the reference line
    // keeps its place from it in paper millimetres.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "scale": "2:1"}),
    );
    let scaled = group(&doc, id);
    let tip = arrow_tip(&scaled);
    assert!(
        !near(tip, [94.0, 126.0]),
        "the corner moved with the scale: {scaled}"
    );
    assert!(
        has_line(&scaled, tip, [tip[0] + 15.0, tip[1] + 22.0]),
        "{scaled}"
    );
    assert_eq!(words(&scaled), ["±0.05"]);
    assert_eq!(annotation(&doc, id)["broken"], false);

    // Kept in the design file.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let kept = &file["drawings"][0]["sheets"][0]["views"][0]["annotations"][0];
    assert_eq!(kept["type"], "edge_break");
    assert_eq!(
        kept["edge_break"],
        json!({"deviation": "either", "upper": 0.05, "lower": -0.05})
    );
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);

    // The view no longer showing the body it picks: broken, not drawn;
    // back with an undo.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "subject": {"type": "bodies", "bodies": [{"body": "F4.b0"}]}}),
    );
    let broken = annotation(&doc, id);
    assert_eq!(broken["broken"], true, "{broken}");
    assert!(
        !sheet(&doc)["groups"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["id"] == format!("A{id}").as_str())
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(annotation(&doc, id)["broken"], false);
}

#[test]
fn edge_break_symbols_refuse_what_they_cannot_be() {
    let (mut doc, names) = grooved();
    let add = |edge_break: Value| {
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "edge_break",
               "picks": [corner(&names[0])], "edge_break": edge_break})
    };
    // Either way needs both limits.
    let error = refused(&mut doc, add(json!({"deviation": "either", "upper": 0.1})));
    assert!(error.contains("both limits"), "{error}");
    // A passing's limits are more than 0, an undercut's less.
    let error = refused(&mut doc, add(json!({"deviation": "passing", "upper": -1})));
    assert!(error.contains("more than 0"), "{error}");
    let error = refused(&mut doc, add(json!({"deviation": "undercut", "lower": 1})));
    assert!(error.contains("less than 0"), "{error}");
    // The upper limit above the lower.
    let error = refused(
        &mut doc,
        add(json!({"deviation": "undercut", "upper": -0.5, "lower": -0.1})),
    );
    assert!(error.contains("upper limit"), "{error}");
    // An unknown type of edge, an unknown field.
    let error = refused(&mut doc, add(json!({"deviation": "chamfer"})));
    assert!(
        error.contains("chamfer") || error.contains("variant"),
        "{error}"
    );
    let error = refused(&mut doc, add(json!({"deviation": "undercut", "size": 1})));
    assert!(error.contains("size") || error.contains("field"), "{error}");
    // On a note.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "note",
               "text": "BREAK EDGES", "picks": [corner(&names[0])],
               "edge_break": {"deviation": "undercut"}}),
    );
    assert!(error.contains("only an edge break symbol"), "{error}");
    // A text note has none.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "text",
               "at": [30, 60], "text": "NOTES"}),
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1,
               "edge_break": {"deviation": "undercut"}}),
    );
    assert!(error.contains("text note"), "{error}");
}
