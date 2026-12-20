// SPDX-License-Identifier: MIT
//! Copied drawing items pasted into another drawing and another design
//! (mitcad#3893, GitHub mitcad/Mitcad#1251). Into another drawing of the
//! same design views with their parents, their annotations, notes and
//! lines paste with that drawing's fresh ids, the projected view's parent
//! the copy, in one undo step; a view without its parent or an annotation
//! without its view is refused in words even where the other drawing has
//! a view of the same id, the drawing unchanged. Into another design only
//! notes and lines not attached to the model paste; views are refused in
//! words.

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

fn copied(doc: &Document<MockKernel>, asked: Value) -> Value {
    query(doc, asked)["items"].clone()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// A drawing's sheets as the design file keeps them, by its place, what is
/// drawn on each listed as its `sketch` ([`paper_items`]).
fn sheets(doc: &Document<MockKernel>, drawing: usize) -> Vec<Value> {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let drawing = &file["drawings"][drawing];
    drawing["sheets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|sheet| paper_items(drawing, sheet))
        .collect()
}

/// A sheet with the entities of its paper space (mitcad#4734: where the
/// design file keeps what is drawn on a sheet) as its `sketch`, each with
/// its handle as its `id`.
fn paper_items(drawing: &Value, sheet: &Value) -> Value {
    let mut sheet = sheet.clone();
    let Some(key) = sheet["paper"].as_str() else {
        return sheet;
    };
    let items: Vec<Value> = list(&drawing["drafting"]["papers"], key)
        .into_iter()
        .flat_map(|chunk| list(chunk, "entities"))
        .map(|entity| {
            let mut item = entity.clone();
            let handle = item.as_object_mut().unwrap().remove("handle").unwrap();
            let id = u64::from_str_radix(handle.as_str().unwrap(), 16).unwrap();
            item["id"] = json!(id);
            item
        })
        .collect();
    if !items.is_empty() {
        sheet["sketch"] = Value::Array(items);
    }
    sheet
}

fn list<'a>(value: &'a Value, key: &str) -> Vec<&'a Value> {
    value[key]
        .as_array()
        .map(|items| items.iter().collect())
        .unwrap_or_default()
}

fn ids(items: &[&Value]) -> Vec<u64> {
    items.iter().map(|v| v["id"].as_u64().unwrap()).collect()
}

fn view(sheet: &Value, id: u64) -> Value {
    list(sheet, "views")
        .into_iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id} in {sheet}"))
}

/// A 40 x 30 x 20 block; Drawing1 (D1) with a base view (1) carrying a
/// datum label, a view projected from it (2), a text note ALPHA and a
/// line drawn on the sheet; Drawing2 (D2) with a top view of its own (1).
fn designed() -> Document<MockKernel> {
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
    let edges: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    assert!(!edges.is_empty(), "{edges:?}");
    doc.kernel().edge_curves.borrow_mut().insert(
        edges[0].clone(),
        CurveGeometry::Line {
            start: [0.0, 0.0, 0.0],
            end: [0.0, 0.0, 20.0],
        },
    );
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
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "datum",
               "picks": [{"body": "F2.b0", "edge": edges[0]}]}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "text", "at": [30, 60], "text": "ALPHA"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "line", "sheet": 0,
               "points": [[20, 20], [60, 20]]}),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D2", "sheet": 0, "type": "base",
               "direction": "top", "at": [150, 150], "scale": "1:1"}),
    );
    doc
}

#[test]
fn items_paste_into_another_drawing_of_the_design_with_its_ids() {
    let mut doc = designed();
    let source = sheets(&doc, 0)[0].clone();
    let note = list(&source, "notes")[0]["id"].clone();
    let line = list(&source, "sketch")[0]["id"].clone();
    let answer = query(
        &doc,
        json!({"query": "copy_drawing_items", "drawing": "D1", "sheet": 0,
               "views": [1, 2], "annotations": [note, line]}),
    );
    let before = doc.to_json();
    let pasted = command(
        &mut doc,
        json!({"cmd": "paste_drawing_items", "drawing": "D2", "sheet": 0,
               "items": answer["items"], "from": answer["drawing"], "offset": [0, 0]}),
    );
    assert_eq!(pasted["drawing"], "D2");
    // D2's own view is 1: the copies are 2 and 3, the projected view's
    // parent its copy, not D2's view 1.
    assert_eq!(pasted["views"], json!([2, 3]));
    assert_eq!(undo_label(&doc), "Paste 4 items into Drawing2");
    let target = sheets(&doc, 1)[0].clone();
    assert_eq!(ids(&list(&target, "views")), [1, 2, 3]);
    assert_eq!(view(&target, 3)["kind"]["parent"], 2);
    // The base view's datum label came with it, the note and the line on
    // the sheet.
    assert_eq!(list(&view(&target, 2), "annotations").len(), 1);
    assert_eq!(list(&target, "notes")[0]["text"], "ALPHA");
    assert_eq!(list(&target, "sketch").len(), 1);
    // The source drawing as it was; one undo step.
    assert_eq!(sheets(&doc, 0)[0], source);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);
}

#[test]
fn into_another_drawing_a_view_needs_its_parent_and_an_annotation_its_view() {
    let mut doc = designed();
    let source = sheets(&doc, 0)[0].clone();
    let datum = list(&view(&source, 1), "annotations")[0]["id"].clone();
    let before = doc.to_json();
    // The projected view alone: D2 has a view 1, which is not its parent.
    let projected = copied(
        &doc,
        json!({"query": "copy_drawing_items", "drawing": "D1", "sheet": 0, "views": [2]}),
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "paste_drawing_items", "drawing": "D2", "sheet": 0,
               "items": projected, "from": "D1"}),
    );
    assert!(
        error.contains("copy them together to paste it into another drawing"),
        "{error}"
    );
    // The datum label without its view 1.
    let label = copied(
        &doc,
        json!({"query": "copy_drawing_items", "drawing": "D1", "sheet": 0,
               "annotations": [datum]}),
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "paste_drawing_items", "drawing": "D2", "sheet": 0,
               "items": label, "from": "D1"}),
    );
    assert!(error.contains("needs its view"), "{error}");
    assert_eq!(doc.to_json(), before);
    // Into the drawing it comes from (named as such) it still pastes onto
    // its view.
    let pasted = command(
        &mut doc,
        json!({"cmd": "paste_drawing_items", "drawing": "D1", "sheet": 0,
               "items": label, "from": "D1"}),
    );
    assert_eq!(pasted["annotations"].as_array().unwrap().len(), 1);
}

#[test]
fn into_another_design_only_notes_and_lines_off_the_model_paste() {
    let mut doc = designed();
    let source = sheets(&doc, 0)[0].clone();
    let note = list(&source, "notes")[0]["id"].clone();
    let line = list(&source, "sketch")[0]["id"].clone();
    let with_view = copied(
        &doc,
        json!({"query": "copy_drawing_items", "drawing": "D1", "sheet": 0,
               "views": [1], "annotations": [note, line]}),
    );
    let before = doc.to_json();
    let error = refused(
        &mut doc,
        json!({"cmd": "paste_drawing_items", "drawing": "D2", "sheet": 0,
               "items": with_view, "from": "D1", "other_design": true}),
    );
    assert!(
        error.contains("pasted only into a drawing of the design they were copied from"),
        "{error}"
    );
    assert_eq!(doc.to_json(), before);
    let off_model = copied(
        &doc,
        json!({"query": "copy_drawing_items", "drawing": "D1", "sheet": 0,
               "annotations": [note, line]}),
    );
    let pasted = command(
        &mut doc,
        json!({"cmd": "paste_drawing_items", "drawing": "D2", "sheet": 0,
               "items": off_model, "from": "D1", "other_design": true, "at": [200, 100]}),
    );
    assert_eq!(pasted["views"], json!([]));
    assert_eq!(pasted["annotations"].as_array().unwrap().len(), 2);
    let target = sheets(&doc, 1)[0].clone();
    assert_eq!(list(&target, "notes")[0]["text"], "ALPHA");
    assert_eq!(list(&target, "sketch").len(), 1);
}
