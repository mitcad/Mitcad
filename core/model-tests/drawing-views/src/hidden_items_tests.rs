// SPDX-License-Identifier: MIT
//! Views and annotations hidden on a sheet (mitcad#2620): kept with their
//! links, not drawn, picked, exported or printed; shown again as they
//! were, by Undo too; read back hidden after saving; listed under their
//! sheet by the `drawings` query for the Drawings card's rows.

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

/// The first sheet as the `drawing` query draws it.
fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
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

/// The ids of the groups the sheet draws.
fn group_ids(doc: &Document<MockKernel>) -> Vec<String> {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|g| g["id"].as_str().map(str::to_owned))
        .collect()
}

fn has_class(doc: &Document<MockKernel>, class: &str) -> bool {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .any(|g| g["class"] == class)
}

/// The drawing written as SVG.
fn svg(doc: &mut Document<MockKernel>, name: &str) -> String {
    let dir = mitcad_model::testing::unique_temp_dir("hidden-items");
    let path = dir
        .join(format!("{name}.svg"))
        .to_string_lossy()
        .into_owned();
    command(
        doc,
        json!({"cmd": "export_drawing", "path": path, "drawing": "D1"}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    text
}

/// A block 40 x 30 x 20 and a drawing with its front view at 1:1 at
/// [100, 120] (the block's sides at the sheet's x 80 and 120), a section
/// on it along an upright line (view 2), and a linear dimension between
/// the front's sides (annotation 1).
fn drawing() -> Document<MockKernel> {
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
    // The mock kernel lists the front's left and right upright sides as
    // the dimension's picks (as drawing_annotation_tests' `annotated`).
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
        for (name, x) in [(&names[0], 0.0), (&names[1], 40.0)] {
            curves.insert(
                name.clone(),
                CurveGeometry::Line {
                    start: [x, 0.0, 0.0],
                    end: [x, 0.0, 20.0],
                },
            );
        }
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    let section = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[95, 105], [95, 135]], "at": [250, 120]}),
    );
    assert_eq!(section["view"], 2);
    let dimension = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "picks": [{"body": "F2.b0", "edge": names[0]}, {"body": "F2.b0", "edge": names[1]}],
               "at": [100, 100]}),
    );
    assert_eq!(dimension["annotation"], 1);
    doc
}

#[test]
fn a_hidden_view_keeps_its_items_and_links_and_is_not_drawn() {
    let mut doc = drawing();
    let group = view(&doc, 1)["group"].as_str().unwrap().to_owned();
    assert!(group_ids(&doc).contains(&group));
    assert!(group_ids(&doc).contains(&"A1".to_owned()));
    assert!(has_class(&doc, "section-line"));
    assert_eq!(view(&doc, 1)["hidden"], false);
    let before = svg(&mut doc, "before");
    assert!(before.contains(r#"id="A1""#), "the dimension in the SVG");
    assert!(
        before.contains(r#"class="section-line""#),
        "the section's line in the SVG"
    );

    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "hidden": true}),
    );
    assert_eq!(undo_label(&doc), "Hide view 1 of Drawing1");
    // Listed, without a box: nothing of it is drawn or picked.
    let hidden = view(&doc, 1);
    assert_eq!(hidden["hidden"], true, "{hidden}");
    assert!(hidden["box"].is_null(), "{hidden}");
    let ids = group_ids(&doc);
    assert!(!ids.contains(&group), "{ids:?}");
    // What it carries goes with it: its dimension and the section's line
    // drawn on it; the section stays drawn.
    assert!(!ids.contains(&"A1".to_owned()), "{ids:?}");
    assert!(!has_class(&doc, "section-line"));
    let section = view(&doc, 2);
    assert!(!section["box"].is_null(), "{section}");
    assert_eq!(section["parent"], 1);
    // The dimension is kept as it was: listed, not shown, not hidden itself.
    let dimension = annotation(&doc, 1);
    assert_eq!(dimension["shown"], false, "{dimension}");
    assert_eq!(dimension["hidden"], false, "{dimension}");
    assert_eq!(dimension["broken"], false, "{dimension}");
    assert!(dimension["box"].is_null(), "{dimension}");
    // A click there picks nothing of it.
    let pick = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "at": [80, 120], "type": "linear"}),
    );
    assert!(pick["pick"].is_null(), "{pick}");
    // The export and the print (its SVG) leave it out.
    let exported = svg(&mut doc, "hidden");
    assert!(!exported.contains(r#"id="A1""#));
    assert!(!exported.contains(r#"class="section-line""#));

    // Saved and opened again: still hidden, with its dimension.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let stored = &file["drawings"][0]["sheets"][0]["views"][0];
    assert_eq!(stored["hidden"], true, "{stored}");
    assert_eq!(stored["annotations"][0]["id"], 1, "{stored}");
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(view(&loaded, 1)["hidden"], true);
    assert!(!group_ids(&loaded).contains(&"A1".to_owned()));

    // Undo shows it again, with its dimension and the section's line.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(view(&doc, 1)["hidden"], false);
    assert!(!view(&doc, 1)["box"].is_null());
    assert!(group_ids(&doc).contains(&"A1".to_owned()));
    assert!(has_class(&doc, "section-line"));
    // Hidden and shown again by commands: as it was.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "hidden": true}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "hidden": false}),
    );
    assert_eq!(undo_label(&doc), "Show view 1 of Drawing1");
    assert_eq!(annotation(&doc, 1)["shown"], true);
    let shown = svg(&mut doc, "shown");
    assert!(shown.contains(r#"id="A1""#));
    assert!(shown.contains(r#"class="section-line""#));
    // The file writes no field for a shown view.
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert!(
        !file["drawings"].to_string().contains("\"hidden\""),
        "{}",
        file["drawings"]
    );
}

#[test]
fn a_hidden_section_takes_its_line_off_its_parent() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 2, "hidden": true}),
    );
    assert_eq!(undo_label(&doc), "Hide view 2 of Drawing1");
    assert!(view(&doc, 2)["box"].is_null());
    assert!(!has_class(&doc, "section-line"));
    // Its parent and the parent's dimension stay drawn.
    assert!(!view(&doc, 1)["box"].is_null());
    assert!(group_ids(&doc).contains(&"A1".to_owned()));
    // Hidden with another change: one edit of the view.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 2, "hidden": false,
               "label": "CUT"}),
    );
    assert_eq!(undo_label(&doc), "Edit view 2 of Drawing1");
    assert!(has_class(&doc, "section-line"));
    assert_eq!(view(&doc, 2)["label"], "CUT");
}

#[test]
fn a_hidden_dimension_is_kept_and_shown_again() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1, "hidden": true}),
    );
    assert_eq!(undo_label(&doc), "Hide dimension 1 of Drawing1");
    let hidden = annotation(&doc, 1);
    assert_eq!(hidden["hidden"], true, "{hidden}");
    assert_eq!(hidden["shown"], false, "{hidden}");
    assert!(hidden["box"].is_null(), "{hidden}");
    // Its picks are kept.
    assert_eq!(hidden["picks"].as_array().unwrap().len(), 2, "{hidden}");
    assert!(!group_ids(&doc).contains(&"A1".to_owned()));
    // Its view stays drawn.
    assert!(!view(&doc, 1)["box"].is_null());
    assert!(!svg(&mut doc, "hidden-dimension").contains(r#"id="A1""#));
    // Saved: hidden.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let stored = &file["drawings"][0]["sheets"][0]["views"][0]["annotations"][0];
    assert_eq!(stored["hidden"], true, "{stored}");
    // Undo and Redo.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(annotation(&doc, 1)["shown"], true);
    assert!(group_ids(&doc).contains(&"A1".to_owned()));
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(annotation(&doc, 1)["hidden"], true);
    // Shown again.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1, "hidden": false}),
    );
    assert_eq!(undo_label(&doc), "Show dimension 1 of Drawing1");
    let shown = annotation(&doc, 1);
    assert_eq!(shown["hidden"], false, "{shown}");
    assert_eq!(shown["label"], "40", "{shown}");
    assert!(group_ids(&doc).contains(&"A1".to_owned()));

    // A text note on the sheet and a line drawn on it are not hidden.
    let note = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "text", "at": [20, 30],
               "text": "Break sharp edges"}),
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1",
               "annotation": note["annotation"], "hidden": true}),
    );
    assert!(error.contains("a text note has"), "{error}");
    let line = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "line",
               "points": [[10, 10], [60, 10]]}),
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1",
               "annotation": line["annotation"], "hidden": true}),
    );
    assert!(error.contains("only an annotation on a view"), "{error}");
}

#[test]
fn the_drawings_query_lists_each_sheets_contents() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1, "hidden": true}),
    );
    let drawings = query(&doc, json!({"query": "drawings"}));
    let sheet = &drawings[0]["sheets"][0];
    assert_eq!(sheet["views"], 2, "{sheet}");
    // The simple title block: a frame and a block.
    assert_eq!(sheet["frame"], true, "{sheet}");
    assert_eq!(sheet["title_block"], true, "{sheet}");
    let contents = sheet["contents"].as_array().unwrap();
    assert_eq!(contents.len(), 2, "{sheet}");
    assert_eq!(contents[0]["view"], 1);
    assert_eq!(contents[0]["type"], "base");
    assert!(contents[0]["parent"].is_null());
    assert_eq!(contents[0]["hidden"], false);
    assert_eq!(
        contents[0]["annotations"],
        json!([{"annotation": 1, "type": "linear", "hidden": true}])
    );
    assert_eq!(contents[1]["view"], 2);
    assert_eq!(contents[1]["type"], "section");
    assert_eq!(contents[1]["parent"], 1);
    assert_eq!(contents[1]["letter"], "A");
    assert_eq!(contents[1]["label"], "SECTION A-A");
    // A template without a frame says so.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "template": "blank"}),
    );
    let sheet = &query(&doc, json!({"query": "drawings"}))[0]["sheets"][0];
    assert_eq!(sheet["frame"], false, "{sheet}");
    assert_eq!(sheet["title_block"], false, "{sheet}");
}

/// A sheet's own items, on no view, and what is drawn in a view
/// (mitcad#7451): in the order they were made, a rectangle one item while
/// it has its four sides.
#[test]
fn the_drawings_query_lists_each_sheets_own_items() {
    let mut doc = drawing();
    let mut add = |fields: Value| -> u64 {
        let mut c = json!({"cmd": "add_drawing_annotation", "drawing": "D1"});
        for (key, value) in fields.as_object().unwrap() {
            c[key] = value.clone();
        }
        command(&mut doc, c)["annotation"].as_u64().unwrap()
    };
    let line = add(json!({"type": "line", "points": [[10, 10], [60, 10]]}));
    let text = add(json!({"type": "text", "at": [20, 30], "text": "Break sharp edges"}));
    let rectangle = add(json!({"type": "rectangle", "points": [[10, 40], [60, 60]]}));
    let circle = add(json!({"type": "arc", "points": [[90, 20], [95, 20], [95, 20]]}));
    let length = add(json!({"type": "dimension", "picks": [{"item": line}], "at": [35, 5]}));
    let finish = add(json!({"type": "finish", "at": [30, 250],
                            "finish": {"process": "removal", "text": "Ra 6.3"}}));
    let table = add(json!({"type": "custom_table", "at": [250, 100]}));
    // Drawn in the front view; a hatch goes nowhere else.
    let in_view = add(json!({"view": 1, "type": "line", "points": [[90, 115], [110, 115]]}));
    let hatch = add(json!({"view": 1, "type": "hatch", "at": [100, 120]}));
    let items = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "drawings"}))[0]["sheets"][0]["items"].clone()
    };
    let sides: Vec<u64> = (rectangle..rectangle + 4).collect();
    assert_eq!(
        items(&doc),
        json!([
            {"annotation": line, "type": "line"},
            {"annotation": text, "type": "text"},
            {"annotation": rectangle, "type": "rectangle", "sides": sides},
            {"annotation": circle, "type": "arc", "circle": true},
            {"annotation": length, "type": "linear"},
            {"annotation": finish, "type": "finish"},
            {"annotation": table, "type": "custom_table"},
        ])
    );
    let drawings = query(&doc, json!({"query": "drawings"}));
    assert_eq!(
        drawings[0]["sheets"][0]["contents"][0]["items"],
        json!([
            {"annotation": in_view, "type": "line"},
            {"annotation": hatch, "type": "hatch"},
        ])
    );
    // A side deleted: three lines.
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_annotation", "drawing": "D1", "annotation": sides[1]}),
    );
    let left = items(&doc);
    let lines: Vec<&Value> = left
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["type"] == "line")
        .map(|i| &i["annotation"])
        .collect();
    assert_eq!(json!(lines), json!([line, sides[0], sides[2], sides[3]]));
}
