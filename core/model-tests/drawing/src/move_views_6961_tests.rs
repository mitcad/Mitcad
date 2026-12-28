// SPDX-License-Identifier: MIT
//! Drawing views moved to another sheet, and views whose parent is on
//! another sheet (mitcad#6961): a base view with its dimension, its line and
//! its view sketch moves whole, in one undo step; a section and a detail
//! moved keep their letters, follow the model and leave their cutting line
//! and circle on the parent's sheet, each naming the other's sheet, in the
//! PDF too; deleting the parent or its sheet takes them away; the design
//! read again has the links; a copy without its parent is refused as before
//! where the view it was copied from is beside its parent.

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

/// D1's sheets as the design file keeps them.
fn kept(doc: &Document<MockKernel>) -> Vec<Value> {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["drawings"][0]["sheets"].as_array().unwrap().clone()
}

/// D1's sheet as the drawing query draws it.
fn drawn(doc: &Document<MockKernel>, sheet: usize) -> Value {
    query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": sheet}),
    )["sheets"][sheet]
        .clone()
}

fn ids(sheet: &Value) -> Vec<u64> {
    sheet["views"]
        .as_array()
        .map(|views| views.iter().map(|v| v["id"].as_u64().unwrap()).collect())
        .unwrap_or_default()
}

/// The view of this id in a list of views (`views` or `callouts`).
fn view(sheet: &Value, list: &str, id: u64) -> Value {
    sheet[list]
        .as_array()
        .and_then(|views| views.iter().find(|v| v["id"] == id))
        .cloned()
        .unwrap_or_else(|| panic!("no view {id} in {list}: {sheet}"))
}

/// The texts a drawn sheet's groups of this class write.
fn texts(sheet: &Value, class: &str) -> Vec<String> {
    sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == class)
        .flat_map(|g| g["items"].as_array().unwrap())
        .filter_map(|i| i["text"].as_str().map(str::to_owned))
        .collect()
}

fn size(view: &Value) -> [f64; 2] {
    let at = |i: usize, k: usize| view["box"][i][k].as_f64().unwrap();
    [at(1, 0) - at(0, 0), at(1, 1) - at(0, 1)]
}

fn move_views(doc: &mut Document<MockKernel>, views: &[u64], sheet: usize) -> Value {
    command(
        doc,
        json!({"cmd": "move_drawing_views", "drawing": "D1", "views": views, "sheet": sheet}),
    )
}

/// A 40 x 30 x 20 block and a drawing of two sheets. Sheet1: its front view
/// (1) at 1:1 about (100, 120) with a dimension, a line drawn in it and a
/// view sketch; a view projected above it (2); a section A-A (3) and a
/// detail B (4) of it. Sheet2 is empty.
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
    for (edge, x) in edges.iter().zip([0.0, 40.0]) {
        doc.kernel().edge_curves.borrow_mut().insert(
            edge.clone(),
            CurveGeometry::Line {
                start: [x, 0.0, 0.0],
                end: [x, 0.0, 20.0],
            },
        );
    }
    let pick = |edge: &String| json!({"body": "F2.b0", "edge": edge});
    for step in [
        json!({"cmd": "add_drawing", "size": "A3"}),
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "above"}),
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[90, 105], [90, 135]]}),
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 1,
               "center": [82, 115], "radius": 6, "at": [300, 200]}),
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "along": "horizontal", "picks": [pick(&edges[0]), pick(&edges[1])],
               "at": [100, 100]}),
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
               "points": [[85, 115], [95, 115]]}),
        json!({"cmd": "add_drawing_sketch", "drawing": "D1", "view": 1}),
        json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
    ] {
        command(&mut doc, step);
    }
    assert_eq!(ids(&kept(&doc)[0]), [1, 2, 3, 4]);
    doc
}

#[test]
fn a_base_view_moves_with_everything_on_it_in_one_undo_step() {
    let mut doc = designed();
    let before = doc.to_json();
    let source = view(&kept(&doc)[0], "views", 1);
    for list in ["annotations", "sketch", "sketches"] {
        assert_eq!(source[list].as_array().map(Vec::len), Some(1), "{list}");
    }

    let answer = move_views(&mut doc, &[1], 1);
    assert_eq!(answer["drawing"], "D1");
    assert_eq!(answer["sheet"], 1);
    assert_eq!(answer["views"], json!([1]));
    assert_eq!(answer["links_removed"], 0);
    assert_eq!(undo_label(&doc), "Move view 1 to Sheet2 of Drawing1");
    let sheets = kept(&doc);
    assert_eq!(ids(&sheets[0]), [2, 3, 4], "its children stay");
    assert_eq!(ids(&sheets[1]), [1]);
    // The same view at the same place, which is free there.
    assert_eq!(view(&sheets[1], "views", 1), source);
    // The Drawings card's list has it under its new sheet, the views it
    // left with their parent's sheet.
    let listed = &query(&doc, json!({"query": "drawings"}))[0]["sheets"];
    assert_eq!(listed[1]["contents"][0]["view"], 1);
    assert_eq!(listed[1]["contents"][0]["parent_sheet"], Value::Null);
    assert_eq!(listed[0]["contents"][0]["view"], 2);
    assert_eq!(listed[0]["contents"][0]["parent_sheet"], 1);

    let after = doc.to_json();
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(doc.to_json(), after);
    // On the sheet already: no step.
    let label = undo_label(&doc);
    assert_eq!(move_views(&mut doc, &[1], 1)["views"], json!([]));
    assert_eq!(undo_label(&doc), label);
    assert_eq!(doc.to_json(), after);
}

#[test]
fn a_section_and_a_detail_moved_keep_their_letters_and_their_marks_on_the_parent() {
    let mut doc = designed();
    move_views(&mut doc, &[3, 4], 1);
    assert_eq!(undo_label(&doc), "Move 2 views to Sheet2 of Drawing1");
    let (parents, children) = (drawn(&doc, 0), drawn(&doc, 1));
    assert_eq!(ids(&children), [3, 4]);
    assert_eq!(
        texts(&children, "view-label"),
        ["SECTION A-A (SHEET 1)", "DETAIL B (2:1) (SHEET 1)"]
    );
    assert_eq!(
        texts(&parents, "section-line"),
        ["A", "(SHEET 2)", "A", "(SHEET 2)"]
    );
    assert_eq!(texts(&parents, "detail-circle"), ["B", "(SHEET 2)"]);
    assert!(texts(&children, "section-line").is_empty(), "{children}");
    // The parent's sheet lists what it draws of them, to be edited there.
    let section = view(&parents, "callouts", 3);
    assert_eq!(section["sheet"], 1);
    assert_eq!(section["letter"], "A");
    assert_eq!(section["cut_line"]["kind"], "straight");
    assert_eq!(view(&parents, "callouts", 4)["letter"], "B");
    assert_eq!(view(&children, "views", 3)["parent_sheet"], 0);
    assert_eq!(view(&children, "views", 3)["aligned"], Value::Null);

    // The other standard's words.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "standard": "asme"}),
    );
    assert_eq!(
        texts(&drawn(&doc, 1), "view-label")[0],
        "SECTION A-A SEE SHEET 1"
    );
    command(&mut doc, json!({"cmd": "undo"}));

    // The parent moved on its sheet takes only what is there along; its
    // scale is theirs.
    let place = view(&children, "views", 3)["place"].clone();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": [10, 0]}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "scale": "1:2"}),
    );
    let children = drawn(&doc, 1);
    assert_eq!(view(&children, "views", 3)["place"], place);
    assert_eq!(view(&children, "views", 3)["scale"], 0.5);
    assert_eq!(view(&children, "views", 4)["scale"], 1.0);

    // Both sheets in the PDF, the marks on the first, the views on the
    // second.
    let dir = mitcad_model::testing::unique_temp_dir("move-views-6961");
    let pdf = dir.join("sheets.pdf");
    let result = command(
        &mut doc,
        json!({"cmd": "export_drawing", "path": pdf.to_string_lossy(), "drawing": "D1"}),
    );
    assert_eq!(result["pages"], 2);
    let bytes = String::from_utf8_lossy(&std::fs::read(&pdf).unwrap()).into_owned();
    std::fs::remove_dir_all(&dir).ok();
    let at = |text: &str| {
        bytes
            .find(text)
            .unwrap_or_else(|| panic!("{text} is not in the PDF"))
    };
    assert!(at("\\(SHEET 2\\)") < at("SECTION A-A \\(SHEET 1\\)"));
    assert!(at("SECTION A-A") < at("DETAIL B"));
}

#[test]
fn a_view_apart_follows_the_model_as_one_beside_its_parent_does() {
    let mut doc = designed();
    let mut beside = designed();
    move_views(&mut doc, &[3], 1);
    let old = size(&view(&drawn(&doc, 1), "views", 3));
    for doc in [&mut doc, &mut beside] {
        command(
            doc,
            json!({"cmd": "edit_feature", "uid": "F2",
                   "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
                           "extent": {"type": "distance", "distance": 35},
                           "operation": "new_body"}}),
        );
    }
    let new = size(&view(&drawn(&doc, 1), "views", 3));
    assert_eq!(new, size(&view(&drawn(&beside, 0), "views", 3)));
    assert_ne!(new, old, "the section follows the block's new height");
}

#[test]
fn the_parent_or_its_sheet_deleted_takes_the_views_on_other_sheets_along() {
    let mut doc = designed();
    move_views(&mut doc, &[3, 4], 1);
    // Read again, the links are there.
    let mut loaded = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(kept(&loaded), kept(&doc));
    let saved = loaded.to_json();
    let listed = &query(&loaded, json!({"query": "drawings"}))[0]["sheets"][1]["contents"];
    assert_eq!(listed[0]["parent"], 1);
    assert_eq!(listed[0]["parent_sheet"], 0);

    let gone = command(
        &mut loaded,
        json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": 1}),
    );
    assert_eq!(gone["deleted"], json!([1, 2, 3, 4]));
    let sheets = kept(&loaded);
    assert!(ids(&sheets[0]).is_empty() && ids(&sheets[1]).is_empty());
    command(&mut loaded, json!({"cmd": "undo"}));
    assert_eq!(loaded.to_json(), saved);

    let gone = command(
        &mut loaded,
        json!({"cmd": "delete_drawing_sheet", "drawing": "D1", "sheet": 0}),
    );
    assert_eq!(gone["deleted"], json!([3, 4]));
    let sheets = kept(&loaded);
    assert_eq!(sheets.len(), 1);
    assert!(ids(&sheets[0]).is_empty(), "{sheets:?}");
    command(&mut loaded, json!({"cmd": "undo"}));
    assert_eq!(loaded.to_json(), saved);

    // Their own sheet deleted: the parent stays, without their marks.
    let gone = command(
        &mut loaded,
        json!({"cmd": "delete_drawing_sheet", "drawing": "D1", "sheet": 1}),
    );
    assert!(gone.get("deleted").is_none(), "{gone}");
    let parents = drawn(&loaded, 0);
    assert_eq!(ids(&parents), [1, 2]);
    assert!(texts(&parents, "section-line").is_empty(), "{parents}");
}

#[test]
fn copies_keep_a_parent_on_another_sheet_and_need_one_on_their_own() {
    let mut doc = designed();
    let copy = |doc: &Document<MockKernel>, sheet: usize| {
        query(
            doc,
            json!({"query": "copy_drawing_items", "drawing": "D1", "sheet": sheet, "views": [4]}),
        )["items"]
            .clone()
    };
    let paste = |items: Value| {
        json!({"cmd": "paste_drawing_items", "drawing": "D1", "sheet": 1, "items": items,
               "offset": [0, 0]})
    };
    // Copy and Paste of the detail alone onto the other sheet: refused as
    // before.
    let items = copy(&doc, 0);
    let error = refused(&mut doc, paste(items));
    assert!(error.contains("needs its parent view"), "{error}");

    move_views(&mut doc, &[4], 1);
    let made = command(
        &mut doc,
        json!({"cmd": "duplicate_drawing_sheet", "drawing": "D1", "sheet": 1}),
    );
    assert_eq!(made["sheet"], 2);
    let copied = kept(&doc)[2]["views"][0].clone();
    assert_eq!(copied["kind"]["parent"], 1, "{copied}");
    assert_eq!(copied["kind"]["letter"], "C", "{copied}");
    // Its circle is drawn on the parent's sheet too.
    assert_eq!(
        texts(&drawn(&doc, 0), "detail-circle"),
        ["B", "(SHEET 2)", "C", "(SHEET 3)"]
    );
    let items = copy(&doc, 1);
    command(&mut doc, paste(items));
    assert_eq!(kept(&doc)[1]["views"][1]["kind"]["parent"], 1);
}

#[test]
fn a_view_goes_clear_of_the_views_there_and_leaves_its_links() {
    let mut doc = designed();
    // Another front view on each sheet: 5 beside view 1, 6 at its place on
    // the other sheet.
    for (sheet, at) in [(0, [200, 60]), (1, [100, 120])] {
        command(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "sheet": sheet, "type": "base",
                   "direction": "front", "at": at, "scale": "1:1"}),
        );
    }
    let body: BodyUid = "F2.b0".parse().unwrap();
    let edge = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .find_map(|e| e.name)
        .unwrap();
    let end = |view: u32| json!({"view": view, "pick": {"body": "F2.b0", "edge": edge}});
    for second in [end(5), json!({"at": [40, 200]})] {
        command(
            &mut doc,
            json!({"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "leader",
                   "first": end(1), "second": second}),
        );
    }
    let answer = move_views(&mut doc, &[1], 1);
    assert_eq!(answer["links_removed"], 1);
    let sheets = kept(&doc);
    assert!(sheets[0].get("links").is_none(), "{}", sheets[0]);
    assert_eq!(sheets[1]["links"].as_array().map(Vec::len), Some(1));
    let there = drawn(&doc, 1);
    let edge_of =
        |id: u64, i: usize, k: usize| view(&there, "views", id)["box"][i][k].as_f64().unwrap();
    assert!(
        edge_of(1, 0, 0) > edge_of(6, 1, 0) || edge_of(1, 1, 0) < edge_of(6, 0, 0),
        "beside the view there: {there}"
    );
    assert_eq!(edge_of(1, 0, 1), edge_of(6, 0, 1), "at its height");
}

#[test]
fn a_model_space_view_moves_with_its_frame() {
    let mut doc = Document::new(MockKernel::default());
    for step in [
        json!({"cmd": "add_drawing", "size": "A3"}),
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [200, 100]}]}),
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Frames"}),
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[0, 0], [200, 100]], "place": [100, 180], "scale": 0.1,
               "layer": "Frames"}),
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[0, 0], [50, 50]], "place": [300, 200], "scale": 1}),
        json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
    ] {
        command(&mut doc, step);
    }
    // Each sheet's frames: the layer's name and the middle on the sheet.
    let frames = |doc: &Document<MockKernel>, si: usize| -> Vec<(String, [f64; 2])> {
        let drawing = doc.find_drawing("D1").unwrap();
        let layers = &drawing.drafting.get().unwrap().tables.layers;
        drawing
            .plain_frames(si)
            .into_iter()
            .map(|handle| {
                let entity = drawing.paper(si).unwrap().get(handle).unwrap();
                let mitcad_model::drafting::EntityKind::Viewport(vp) = &entity.kind else {
                    panic!("no frame: {entity:?}");
                };
                let layer = layers.get(entity.common.layer).unwrap().name.clone();
                (layer, vp.center)
            })
            .collect()
    };
    let before = frames(&doc, 0);
    assert_eq!(before.len(), 2);
    assert_eq!(before[0], ("Frames".to_owned(), [100.0, 180.0]));
    move_views(&mut doc, &[1], 1);
    assert_eq!(
        undo_label(&doc),
        "Move Model Space View 1 to Sheet2 of Drawing1"
    );
    assert_eq!(frames(&doc, 0), before[1..]);
    assert_eq!(frames(&doc, 1), before[..1]);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(frames(&doc, 0), before);
}

/// Where Undo leaves a sheet whose views are linked to another sheet's: such
/// a sheet changes with the order of the sheets too.
#[test]
fn undo_leaves_linked_sheets_where_they_are_told_to_be() {
    let mut doc = designed();
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
    );
    let after_undo = |doc: &Document<MockKernel>| -> Vec<Value> {
        (0..3)
            .map(|sheet| {
                query(
                    doc,
                    json!({"query": "drawing_sheet_after", "drawing": "D1", "sheet": sheet,
                           "step": "undo"}),
                )["sheet"]
                    .clone()
            })
            .collect()
    };
    let names = |doc: &Document<MockKernel>| -> Vec<Value> {
        kept(doc).iter().map(|s| s["name"].clone()).collect()
    };
    move_views(&mut doc, &[3, 4], 1);
    assert_eq!(after_undo(&doc), [0, 1, 2]);
    // Every view of a sheet moved to an empty one: the sheets stay.
    move_views(&mut doc, &[3, 4], 2);
    assert_eq!(after_undo(&doc), [0, 1, 2]);
    // The last sheet moved to the front, the others a place on.
    command(
        &mut doc,
        json!({"cmd": "move_drawing_sheet", "drawing": "D1", "sheet": 2, "to": 0}),
    );
    assert_eq!(names(&doc), ["Sheet3", "Sheet1", "Sheet2"]);
    assert_eq!(after_undo(&doc), [2, 0, 1]);
    // Renamed at their places, to each other's names.
    command(
        &mut doc,
        json!({"cmd": "renumber_drawing_sheets", "drawing": "D1"}),
    );
    assert_eq!(names(&doc), ["Sheet1", "Sheet2", "Sheet3"]);
    assert_eq!(after_undo(&doc), [0, 1, 2]);
}

/// Show Zone in Label (mitcad#6959) of a detail moved from its parent's
/// sheet: the label names the parent's sheet once, with the zone there
/// (mitcad#7114) and not one of its own sheet's; beside its parent again it
/// names the zone as before.
#[test]
fn a_view_apart_names_its_parents_sheet_once_with_the_zone_there() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "add_drawing", "template": "iso"},
            {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
             "at": [100, 120], "scale": "1:1"},
            {"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 1,
             "center": [115, 125], "radius": 6, "at": [200, 220]},
            {"cmd": "edit_drawing_view", "drawing": "D1", "view": 2, "show_zone": true},
        ]),
    );
    let block = drawn(&doc, 0)["title_block_layout"].clone();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_title_block", "drawing": "D1", "title_block": block, "zones": true}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
    );
    let beside = "DETAIL A (2:1) (SHEET 1 D3)";
    assert_eq!(texts(&drawn(&doc, 0), "view-label"), [beside]);

    move_views(&mut doc, &[2], 1);
    let apart = drawn(&doc, 1);
    assert_eq!(texts(&apart, "view-label"), [beside]);
    let detail = view(&apart, "views", 2);
    assert_eq!(detail["show_zone"], true);
    assert_eq!(detail["zone"], "D3");
    assert_eq!(
        texts(&drawn(&doc, 0), "detail-circle"),
        ["A", "(SHEET 2)"],
        "the parent's sheet names the detail's"
    );

    move_views(&mut doc, &[2], 0);
    assert_eq!(texts(&drawn(&doc, 0), "view-label"), [beside]);
}

/// A view's inspection balloons and fiducials (mitcad#6963) go with it.
#[test]
fn inspection_balloons_and_fiducials_move_with_their_view() {
    let mut doc = designed();
    let dimension = view(&kept(&doc)[0], "views", 1)["annotations"][0]["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "add_inspection_balloons", "drawing": "D1", "annotations": [dimension]}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_fiducial", "drawing": "D1", "item": 1, "at": [110, 130], "view": 1}),
    );
    move_views(&mut doc, &[1], 1);
    let sheets = kept(&doc);
    assert_eq!(sheets[0]["inspection"], Value::Null);
    for list in ["balloons", "fiducials"] {
        assert_eq!(
            sheets[1]["inspection"][list].as_array().map(Vec::len),
            Some(1),
            "{list}"
        );
    }
    // The balloon's dimension is on its sheet: Renumber takes nothing away.
    let renumbered = command(
        &mut doc,
        json!({"cmd": "renumber_inspection_balloons", "drawing": "D1"}),
    );
    assert_eq!(renumbered["removed"], json!([]));
}

/// A view at the sheet's scale (mitcad#6965) takes that of the sheet it goes
/// to, and a view made from it on another sheet follows it; one left as the
/// first base view of its sheet keeps the scale it had.
#[test]
fn a_view_at_the_sheets_scale_takes_that_of_the_sheet_it_goes_to() {
    let mut doc = designed();
    for step in [
        json!({"cmd": "add_drawing_view", "drawing": "D1", "sheet": 0, "type": "base",
               "direction": "top", "at": [250, 80], "scale": "sheet"}),
        json!({"cmd": "add_drawing_view", "drawing": "D1", "sheet": 0, "type": "projected",
               "parent": 5, "side": "right"}),
        json!({"cmd": "add_drawing_view", "drawing": "D1", "sheet": 1, "type": "base",
               "direction": "front", "at": [100, 120], "scale": "1:5"}),
    ] {
        command(&mut doc, step);
    }
    let scale = |doc: &Document<MockKernel>, sheet: usize, id: u64| {
        let v = view(&drawn(doc, sheet), "views", id);
        (v["scale"].as_f64().unwrap(), v["sheet_scale"] == true)
    };
    move_views(&mut doc, &[6], 1);
    assert_eq!(scale(&doc, 1, 6), (1.0, false), "its parent's");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "scale": "1:2"}),
    );
    assert_eq!(scale(&doc, 0, 5), (0.5, true));
    assert_eq!(scale(&doc, 1, 6), (0.5, false));

    move_views(&mut doc, &[5], 1);
    assert_eq!(scale(&doc, 1, 5), (0.2, true), "Sheet2's");
    assert_eq!(scale(&doc, 1, 6), (0.2, false));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(scale(&doc, 0, 5), (0.5, true));

    // The first base view leaves: the one at its scale keeps it as its own.
    move_views(&mut doc, &[1], 1);
    assert_eq!(scale(&doc, 0, 5), (0.5, false));
    assert_eq!(scale(&doc, 1, 6), (0.5, false));
}
