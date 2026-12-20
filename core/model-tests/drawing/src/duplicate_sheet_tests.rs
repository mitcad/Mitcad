// SPDX-License-Identifier: MIT
//! Drawing sheets duplicated, and groups of a sheet's items copied and
//! pasted (mitcad#3651, GitHub mitcad/Mitcad#1250 and #1251). A duplicate
//! comes right after its sheet with copies of its views, annotations, text
//! notes and lines, each with a fresh id, a projected view's parent and a
//! frame's datum following their copies, a section's letter and a datum
//! label's letter given anew; it is edited and deleted without touching
//! the source; one undo step; saved and read again. Copied items paste
//! with fresh ids at a point or moved by an offset; an item whose view or
//! parent view is not on the sheet is refused in words; a cut sheet is
//! neither duplicated nor pasted onto.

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

/// Why a query is refused.
fn query_refused(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

/// The items `copy_drawing_items` gives.
fn copied(doc: &Document<MockKernel>, asked: Value) -> Value {
    query(doc, asked)["items"].clone()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// The first drawing's sheets as the design file keeps them, what is drawn
/// on each listed as its `sketch` ([`paper_items`]).
fn sheets(doc: &Document<MockKernel>) -> Vec<Value> {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let drawing = &file["drawings"][0];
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

fn names(doc: &Document<MockKernel>) -> Vec<String> {
    sheets(doc)
        .iter()
        .map(|s| s["name"].as_str().unwrap().to_owned())
        .collect()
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

/// Every annotation id of a sheet: its views' annotations and drawn items,
/// its notes and what is drawn on it.
fn annotation_ids(sheet: &Value) -> Vec<u64> {
    let mut out = Vec::new();
    for view in list(sheet, "views") {
        out.extend(ids(&list(view, "annotations")));
        out.extend(ids(&list(view, "sketch")));
    }
    out.extend(ids(&list(sheet, "notes")));
    out.extend(ids(&list(sheet, "sketch")));
    out
}

/// An item without its id, to compare a copy with its source.
fn without_id(item: &Value) -> Value {
    let mut item = item.clone();
    item.as_object_mut().unwrap().remove("id");
    item
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
}

/// A view of a sheet's definition by id.
fn view(sheet: &Value, id: u64) -> Value {
    list(sheet, "views")
        .into_iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id} in {sheet}"))
}

/// The annotation of a view on a sheet by type.
fn annotation_of(view: &Value, kind: &str) -> Value {
    list(view, "annotations")
        .into_iter()
        .find(|a| a["type"] == kind)
        .cloned()
        .unwrap_or_else(|| panic!("no {kind} on {view}"))
}

/// A 40 x 30 x 20 block and a drawing whose first sheet has a base view
/// (1) with a datum label A, a frame referring to it and a dimension; a
/// projected view (2) and a section A-A (3) of it; a text note ALPHA and a
/// line drawn on the sheet.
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
    assert!(edges.len() >= 2, "{edges:?}");
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        curves.insert(
            edges[0].clone(),
            CurveGeometry::Line {
                start: [0.0, 0.0, 0.0],
                end: [0.0, 0.0, 20.0],
            },
        );
        curves.insert(
            edges[1].clone(),
            CurveGeometry::Line {
                start: [40.0, 0.0, 0.0],
                end: [40.0, 0.0, 20.0],
            },
        );
    }
    let pick = |edge: &String| json!({"body": "F2.b0", "edge": edge});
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
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[90, 105], [90, 135]]}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "datum",
               "picks": [pick(&edges[0])]}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "frame",
               "picks": [pick(&edges[1])],
               "frame": {"characteristic": "perpendicularity", "value": 0.05, "datums": ["A"]}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "along": "horizontal", "picks": [pick(&edges[0]), pick(&edges[1])],
               "at": [100, 100]}),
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
    doc
}

#[test]
fn a_sheet_is_duplicated_after_itself_with_fresh_ids() {
    let mut doc = designed();
    let source = sheets(&doc)[0].clone();
    assert_eq!(ids(&list(&source, "views")), [1, 2, 3]);
    let file_before = doc.to_json();

    let result = command(
        &mut doc,
        json!({"cmd": "duplicate_drawing_sheet", "drawing": "D1", "sheet": 0}),
    );
    assert_eq!(result["drawing"], "D1");
    assert_eq!(result["sheet"], 1);
    assert_eq!(result["name"], "Sheet2");
    assert_eq!(undo_label(&doc), "Duplicate Sheet1 of Drawing1");
    assert_eq!(names(&doc), ["Sheet1", "Sheet2"]);
    let after = sheets(&doc);
    // The source as it was.
    assert_eq!(after[0], source);
    let copy = &after[1];
    // The sheet's setup copied.
    for key in ["size", "orientation", "projection", "title_block"] {
        assert_eq!(copy[key], source[key], "{key}");
    }
    // Fresh view ids; the projected view's and the section's parent is the
    // copy of the base view; the section has a letter of its own.
    assert_eq!(ids(&list(copy, "views")), [4, 5, 6]);
    assert_eq!(view(copy, 5)["kind"]["parent"], 4);
    assert_eq!(view(copy, 6)["kind"]["parent"], 4);
    assert_eq!(view(&source, 3)["kind"]["letter"], "A");
    assert_eq!(view(copy, 6)["kind"]["letter"], "B");
    // Each view at its source's place.
    for (copied, original) in [(4, 1), (5, 2), (6, 3)] {
        assert!(
            near(
                point(&view(copy, copied)["place"]),
                point(&view(&source, original)["place"])
            ),
            "{copied}"
        );
    }
    // Fresh annotation ids, none the source's.
    let old = annotation_ids(&source);
    let new = annotation_ids(copy);
    assert_eq!(new.len(), old.len());
    assert!(new.iter().all(|id| !old.contains(id)), "{old:?} {new:?}");
    // The datum label takes the next free letter, the frame copied with
    // it refers to it; the dimension is copied as it is.
    let base = view(copy, 4);
    assert_eq!(annotation_of(&base, "datum")["letter"], "B");
    assert_eq!(
        annotation_of(&base, "frame")["frame"]["datums"],
        json!(["B"])
    );
    assert_eq!(
        without_id(&annotation_of(&base, "linear")),
        without_id(&annotation_of(&view(&source, 1), "linear"))
    );
    // The text note and the line at their places.
    assert_eq!(list(copy, "notes").len(), 1);
    assert_eq!(
        without_id(list(copy, "notes")[0]),
        without_id(list(&source, "notes")[0])
    );
    assert_eq!(list(copy, "sketch").len(), 1);
    assert_eq!(
        without_id(list(copy, "sketch")[0]),
        without_id(list(&source, "sketch")[0])
    );
    // The duplicate is drawn: its views are listed with their boxes.
    let drawn = query(
        &doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": 1}),
    );
    let drawn_views = list(&drawn["sheets"][1], "views");
    assert_eq!(ids(&drawn_views), [4, 5, 6]);

    // One undo step, and redo.
    let duplicated = doc.to_json();
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), file_before);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(doc.to_json(), duplicated);

    // Saved and read again.
    let mut loaded = Document::from_json(&duplicated, MockKernel::default()).unwrap();
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(sheets(&loaded), after);

    // The duplicate edited and deleted on its own: the source stays.
    let note = list(copy, "notes")[0]["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": note,
               "text": "BRAVO"}),
    );
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": 6}),
    );
    let edited = sheets(&doc);
    assert_eq!(edited[0], source);
    assert_eq!(list(&edited[1], "notes")[0]["text"], "BRAVO");
    assert_eq!(ids(&list(&edited[1], "views")), [4, 5]);
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_sheet", "drawing": "D1", "sheet": 1}),
    );
    assert_eq!(sheets(&doc), [source]);
}

#[test]
fn a_duplicate_is_named_the_next_free_sheet_or_a_copy() {
    let mut doc = designed();
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
    );
    // Sheet1 duplicated between Sheet1 and Sheet2: the next free number.
    command(
        &mut doc,
        json!({"cmd": "duplicate_drawing_sheet", "drawing": "D1", "sheet": 0}),
    );
    assert_eq!(names(&doc), ["Sheet1", "Sheet3", "Sheet2"]);
    // An empty sheet duplicated: no views, no step refused.
    let result = command(
        &mut doc,
        json!({"cmd": "duplicate_drawing_sheet", "drawing": "D1", "sheet": 2}),
    );
    assert_eq!(result["sheet"], 3);
    assert_eq!(names(&doc), ["Sheet1", "Sheet3", "Sheet2", "Sheet4"]);
    // A name of its own: "<name> Copy", then "<name> Copy 2".
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "sheet": 0, "name": "Assembly"}),
    );
    command(
        &mut doc,
        json!({"cmd": "duplicate_drawing_sheet", "drawing": "D1", "sheet": 0}),
    );
    command(
        &mut doc,
        json!({"cmd": "duplicate_drawing_sheet", "drawing": "D1", "sheet": 0}),
    );
    assert_eq!(
        names(&doc),
        [
            "Assembly",
            "Assembly Copy 2",
            "Assembly Copy",
            "Sheet3",
            "Sheet2",
            "Sheet4"
        ]
    );
    // Every view id and every annotation id once in the drawing.
    let all = sheets(&doc);
    let mut views: Vec<u64> = all.iter().flat_map(|s| ids(&list(s, "views"))).collect();
    let mut annotations: Vec<u64> = all.iter().flat_map(annotation_ids).collect();
    let (v, a) = (views.len(), annotations.len());
    views.sort_unstable();
    views.dedup();
    annotations.sort_unstable();
    annotations.dedup();
    assert_eq!((views.len(), annotations.len()), (v, a));
    // A sheet that is not there.
    let error = refused(
        &mut doc,
        json!({"cmd": "duplicate_drawing_sheet", "drawing": "D1", "sheet": 9}),
    );
    assert!(error.contains("has no sheet 9"), "{error}");
}

#[test]
fn copied_items_paste_with_fresh_ids_at_a_point_or_moved() {
    let mut doc = designed();
    let source = sheets(&doc)[0].clone();
    let datum = annotation_of(&view(&source, 1), "datum")["id"].clone();
    let note = list(&source, "notes")[0]["id"].clone();
    let line = list(&source, "sketch")[0]["id"].clone();

    // A datum label, the note and the line, pasted on the same sheet
    // moved by the app's offset.
    let answer = query(
        &doc,
        json!({"query": "copy_drawing_items", "drawing": "D1", "sheet": 0,
               "annotations": [datum, note, line]}),
    );
    assert_eq!(answer["drawing"], "D1");
    assert_eq!(answer["sheet"], 0);
    let items = answer["items"].clone();
    assert!(items.get("views").is_none(), "{items}");
    assert_eq!(items["view_items"][0]["view"], 1);
    let before = doc.to_json();
    let pasted = command(
        &mut doc,
        json!({"cmd": "paste_drawing_items", "drawing": "D1", "sheet": 0,
               "items": items, "offset": [10, -10]}),
    );
    assert_eq!(pasted["views"], json!([]));
    let new: Vec<u64> = pasted["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap())
        .collect();
    assert_eq!(new.len(), 3);
    assert!(new.iter().all(|id| !annotation_ids(&source).contains(id)));
    assert_eq!(undo_label(&doc), "Paste 3 items into Drawing1");
    let sheet = sheets(&doc)[0].clone();
    // The datum label's copy on its view with the next free letter.
    let datums: Vec<Value> = list(&view(&sheet, 1), "annotations")
        .into_iter()
        .filter(|a| a["type"] == "datum")
        .map(|a| a["letter"].clone())
        .collect();
    assert_eq!(datums, [json!("A"), json!("B")]);
    // The note moved by the offset.
    let notes = list(&sheet, "notes");
    assert_eq!(notes.len(), 2);
    assert!(near(point(&notes[1]["at"]), [40.0, 50.0]), "{}", notes[1]);
    assert_eq!(notes[1]["text"], "ALPHA");
    // One undo step.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);

    // The base and the projected view pasted on another sheet with their
    // group's middle at a point: the projected view's parent is the copy.
    let items = copied(
        &doc,
        json!({"query": "copy_drawing_items", "drawing": "D1", "sheet": 0, "views": [1, 2]}),
    );
    let anchor = point(&items["anchor"]);
    let place1 = point(&view(&source, 1)["place"]);
    let place2 = point(&view(&source, 2)["place"]);
    // The middle of the two places (no tables, notes or lines with them).
    let middle = [(place1[0] + place2[0]) / 2.0, (place1[1] + place2[1]) / 2.0];
    assert!(near(anchor, middle), "{anchor:?}");
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
    );
    let pasted = command(
        &mut doc,
        json!({"cmd": "paste_drawing_items", "drawing": "D1", "sheet": 1,
               "items": items, "at": [200, 150]}),
    );
    assert_eq!(pasted["views"], json!([4, 5]));
    // The views' annotations come with them, so none on their own.
    assert_eq!(pasted["annotations"], json!([]));
    assert_eq!(undo_label(&doc), "Paste 2 items into Drawing1");
    let other = sheets(&doc)[1].clone();
    assert_eq!(view(&other, 5)["kind"]["parent"], 4);
    let moved = [place1[0] + 200.0 - anchor[0], place1[1] + 150.0 - anchor[1]];
    assert!(near(point(&view(&other, 4)["place"]), moved), "{other}");
    // The base view's datum label copied with it takes the next letter.
    assert_eq!(annotation_of(&view(&other, 4), "datum")["letter"], "B");
    assert_eq!(
        annotation_of(&view(&other, 4), "frame")["frame"]["datums"],
        json!(["B"])
    );
    // The source sheet as it was.
    assert_eq!(sheets(&doc)[0], source);
}

#[test]
fn an_item_without_its_view_or_parent_on_the_sheet_is_refused_in_words() {
    let mut doc = designed();
    let source = sheets(&doc)[0].clone();
    let datum = annotation_of(&view(&source, 1), "datum")["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
    );
    let before = doc.to_json();
    // A projected view without its parent, onto another sheet.
    let projected = copied(
        &doc,
        json!({"query": "copy_drawing_items", "drawing": "D1", "sheet": 0, "views": [2]}),
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "paste_drawing_items", "drawing": "D1", "sheet": 1,
               "items": projected, "offset": [0, 0]}),
    );
    assert!(error.contains("needs its parent view"), "{error}");
    // A datum label without its view, onto another sheet.
    let label = copied(
        &doc,
        json!({"query": "copy_drawing_items", "drawing": "D1", "sheet": 0,
               "annotations": [datum]}),
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "paste_drawing_items", "drawing": "D1", "sheet": 1,
               "items": label, "offset": [0, 0]}),
    );
    assert!(error.contains("needs its view"), "{error}");
    assert_eq!(doc.to_json(), before);
    // On the sheet of its parent the projected view pastes.
    let pasted = command(
        &mut doc,
        json!({"cmd": "paste_drawing_items", "drawing": "D1", "sheet": 0,
               "items": projected, "offset": [0, 40]}),
    );
    assert_eq!(pasted["views"], json!([4]));
    assert_eq!(view(&sheets(&doc)[0], 4)["kind"]["parent"], 1);
    // Nothing selected, and an id the sheet does not have.
    let error = query_refused(
        &doc,
        json!({"query": "copy_drawing_items", "drawing": "D1", "sheet": 0}),
    );
    assert!(error.contains("nothing is selected"), "{error}");
    let error = query_refused(
        &doc,
        json!({"query": "copy_drawing_items", "drawing": "D1", "sheet": 1, "views": [1]}),
    );
    assert!(error.contains("not on this sheet"), "{error}");
}

#[test]
fn a_cut_sheet_is_neither_duplicated_nor_pasted_onto() {
    let mut doc = designed();
    let items = copied(
        &doc,
        json!({"query": "copy_drawing_items", "drawing": "D1", "sheet": 0, "views": [1]}),
    );
    let cut = command(&mut doc, json!({"cmd": "add_cut_sheet"}));
    let cut = cut["drawing"].clone();
    let before = doc.to_json();
    let error = refused(
        &mut doc,
        json!({"cmd": "duplicate_drawing_sheet", "drawing": cut, "sheet": 0}),
    );
    assert!(error.contains("cut sheet"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "paste_drawing_items", "drawing": cut, "sheet": 0, "items": items}),
    );
    assert!(error.contains("cut sheet"), "{error}");
    let error = query_refused(
        &doc,
        json!({"query": "copy_drawing_items", "drawing": cut, "sheet": 0, "views": [1]}),
    );
    assert!(error.contains("cut sheet"), "{error}");
    assert_eq!(doc.to_json(), before);
}
