// SPDX-License-Identifier: MIT
//! A model space view's name (mitcad#5591): the application names a view
//! from what the model says of it, and a model space view (a `base` view
//! whose subject is the drawing's 2D model space) is "Model Space View N"
//! everywhere, never "Base View N". The `drawings` query marks its row
//! under the sheet's `contents` with `model_space` (a base view of the 3D
//! model has none), also when the user gave it a label of their own, which
//! is kept; `linked_drawing_views` marks it among a linked design's views,
//! and a linked view of it says `source_model_space`.
//!
//! N counts the drawing's model space views alone (mitcad#6105): the first
//! one is 1 whatever base views the drawing has. `model_space_number` gives
//! it in all three, and in the `drawing` query's view; commands and queries
//! take the view's id as before. Through the application:
//! `tools/ui-scripts/drafting-plot-to-sheet-5584.mitcad-ui` (the Drawings
//! card's row and tooltip and the view's panel name it the same) and
//! `tools/ui-scripts/linked-drawing-view.mitcad-ui` (Insert Drawing View…
//! and a linked view's Source).
//!
//! The undo steps of a model space view's edits name it so too
//! (mitcad#6224); those of the other views keep the id.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::Document;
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

fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.lists_geometry.set(true);
    kernel
}

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// A 40 x 30 x 20 block with a drawing Plan (D1) of one A3 sheet: a front
/// view of the block (view 1) and a model space view (view 2) of a 200 x
/// 100 rectangle drawn in the drawing's model space, at 1:10 about
/// (300, 200).
fn plan() -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing", "name": "Plan", "size": "A3"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [120, 150], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [200, 0]},
            {"type": "LINE", "start": [200, 0], "end": [200, 100]},
            {"type": "LINE", "start": [200, 100], "end": [0, 100]},
            {"type": "LINE", "start": [0, 100], "end": [0, 0]}
        ]}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[0, 0], [200, 100]], "place": [300, 200], "scale": 0.1}),
    );
    assert_eq!(added["view"], 2, "{added}");
    doc
}

/// The rows of D1's first sheet in the `drawings` query, by view id.
fn rows(doc: &Document<MockKernel>) -> Vec<Value> {
    let drawings = query(doc, json!({"query": "drawings"}));
    let drawing = drawings
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["drawing"] == "D1")
        .cloned()
        .unwrap_or_else(|| panic!("no D1: {drawings}"));
    drawing["sheets"][0]["contents"]
        .as_array()
        .unwrap_or_else(|| panic!("no contents: {drawing}"))
        .clone()
}

fn row(rows: &[Value], id: u64) -> &Value {
    rows.iter()
        .find(|r| r["view"] == id)
        .unwrap_or_else(|| panic!("no view {id}: {rows:?}"))
}

#[test]
fn the_drawings_query_tells_a_model_space_view_from_a_base_view() {
    let mut doc = plan();
    let listed = rows(&doc);
    // Both are `base` views; only the model space one is marked, and the
    // Drawings card names it Model Space View 1 (its panel's title),
    // though its id is 2 (mitcad#6105).
    let front = row(&listed, 1);
    assert_eq!(front["type"], "base", "{front}");
    assert_eq!(front.get("model_space"), None, "{front}");
    assert_eq!(front.get("model_space_number"), None, "{front}");
    let viewport = row(&listed, 2);
    assert_eq!(viewport["type"], "base", "{viewport}");
    assert_eq!(viewport["model_space"], true, "{viewport}");
    assert_eq!(viewport["model_space_number"], 1, "{viewport}");
    assert_eq!(viewport["label"], Value::Null, "{viewport}");
    // Its panel's title: the drawing query's view says the same.
    let views = query(&doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["views"]
        .as_array()
        .unwrap()
        .clone();
    let numbers: Vec<Option<&Value>> = views.iter().map(|v| v.get("model_space_number")).collect();
    assert_eq!(numbers, [None, Some(&json!(1))], "{views:?}");

    // A label of the user's is kept as typed; the view stays a model space
    // view, whose default name alone is Model Space View.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 2, "label": "FLOOR PLAN"}),
    );
    let listed = rows(&doc);
    let viewport = row(&listed, 2);
    assert_eq!(viewport["label"], "FLOOR PLAN", "{viewport}");
    assert_eq!(viewport["model_space"], true, "{viewport}");
    assert_eq!(viewport["model_space_number"], 1, "{viewport}");
    assert_eq!(row(&listed, 1).get("model_space"), None);

    // Saved and opened again: still marked.
    let text = doc.to_json();
    let mut opened = Document::from_json(&text, kernel()).unwrap();
    opened.recompute();
    let listed = rows(&opened);
    assert_eq!(row(&listed, 2)["model_space"], true);
    assert_eq!(row(&listed, 2)["label"], "FLOOR PLAN");
    assert_eq!(row(&listed, 1).get("model_space"), None);
}

#[test]
fn a_linked_designs_model_space_view_is_marked_as_one() {
    let dir = mitcad_model::testing::unique_temp_dir("model-space-view-name");
    std::fs::write(dir.join("plan.mitcad"), plan().to_json()).unwrap();
    let mut main = Document::new(kernel());
    command(
        &mut main,
        json!({"cmd": "insert_component", "path": "plan.mitcad", "base": base(&dir)}),
    );
    command(
        &mut main,
        json!({"cmd": "add_drawing", "name": "Assembly", "size": "A3"}),
    );

    // Insert Drawing View… offers both views, the model space one marked.
    let offered = query(
        &main,
        json!({"query": "linked_drawing_views", "base": base(&dir)}),
    );
    let views = offered["sources"][0]["drawings"][0]["views"]
        .as_array()
        .unwrap_or_else(|| panic!("no views: {offered}"))
        .clone();
    let marks: Vec<(u64, &str, bool, Option<u64>)> = views
        .iter()
        .map(|v| {
            (
                v["view"].as_u64().unwrap(),
                v["type"].as_str().unwrap(),
                v["model_space"].as_bool().unwrap_or(false),
                v["model_space_number"].as_u64(),
            )
        })
        .collect();
    assert_eq!(
        marks,
        [(1, "base", false, None), (2, "base", true, Some(1))],
        "{offered}"
    );

    // A linked view of it: its Source line names it Model Space View.
    let added = command(
        &mut main,
        json!({"cmd": "add_linked_drawing_view", "drawing": "D1", "source": "plan.mitcad",
               "source_drawing": "D1", "source_view": 2, "at": [150, 150],
               "base": base(&dir)}),
    );
    let id = added["view"].as_u64().unwrap_or_else(|| panic!("{added}"));
    let sheet = query(&main, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone();
    let view = sheet["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}: {sheet}"));
    assert_eq!(view["type"], "linked", "{view}");
    assert_eq!(view["source_kind"], "base", "{view}");
    assert_eq!(view["source_model_space"], true, "{view}");
    assert_eq!(view["source_model_space_number"], 1, "{view}");
    assert_eq!(view["source_view"], 2, "{view}");
    mitcad_model::testing::remove_temp(&dir);
}

/// Adds a model space view to a sheet of D1; its id.
fn add_view(doc: &mut Document<MockKernel>, sheet: usize, place: [f64; 2]) -> u64 {
    let added = command(
        doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": sheet,
               "window": [[0, 0], [200, 100]], "place": place, "scale": 0.1}),
    );
    added["view"].as_u64().unwrap_or_else(|| panic!("{added}"))
}

/// D1's model space views in every sheet: each one's id and number.
fn numbers(doc: &Document<MockKernel>) -> Vec<(u64, u64)> {
    let drawings = query(doc, json!({"query": "drawings"}));
    let mut out: Vec<(u64, u64)> = drawings[0]["sheets"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["contents"].as_array().unwrap())
        .filter(|v| v["model_space"] == true)
        .map(|v| {
            (
                v["view"].as_u64().unwrap(),
                v["model_space_number"]
                    .as_u64()
                    .unwrap_or_else(|| panic!("no number: {v}")),
            )
        })
        .collect();
    out.sort_unstable();
    out
}

/// The plan with a second sheet: model space views 2 and 4 on the first
/// sheet, 3 on the second, beside the base view 1.
fn three_views() -> Document<MockKernel> {
    let mut doc = plan();
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
    );
    assert_eq!(add_view(&mut doc, 1, [100.0, 100.0]), 3);
    assert_eq!(add_view(&mut doc, 0, [300.0, 100.0]), 4);
    doc
}

#[test]
fn a_model_space_view_s_number_stays_while_other_views_come_and_go() {
    let mut doc = three_views();
    let all = [(2, 1), (3, 2), (4, 3)];
    assert_eq!(numbers(&doc), all);

    // Another view hidden, and another base view: nothing renumbered.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 2, "hidden": true}),
    );
    assert_eq!(numbers(&doc), all);
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [60, 60], "scale": "1:1"}),
    );
    assert_eq!(numbers(&doc), all);

    // The base view, then the first model space view deleted: the others
    // keep theirs, also saved and opened again; a new one counts on.
    for view in [1, 2] {
        command(
            &mut doc,
            json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": view}),
        );
    }
    assert_eq!(numbers(&doc), [(3, 2), (4, 3)]);
    let opened = Document::from_json(&doc.to_json(), kernel()).unwrap();
    assert_eq!(numbers(&opened), [(3, 2), (4, 3)]);
    let added = add_view(&mut doc, 0, [200.0, 200.0]);
    assert_eq!(numbers(&doc), [(3, 2), (4, 3), (added, 4)]);

    // Undo gives the deleted one its number back, redo takes it away.
    doc.undo().expect("the new view undone");
    doc.undo().expect("the deletion undone");
    assert_eq!(numbers(&doc), all);
    doc.redo().expect("deleted again");
    assert_eq!(numbers(&doc), [(3, 2), (4, 3)]);
}

#[test]
fn a_copied_model_space_view_has_a_number_of_its_own() {
    let mut doc = three_views();
    command(
        &mut doc,
        json!({"cmd": "duplicate_drawing_sheet", "drawing": "D1", "sheet": 0}),
    );
    // The first sheet's views 1, 2 and 4 copied as 5, 6 and 7.
    assert_eq!(numbers(&doc), [(2, 1), (3, 2), (4, 3), (6, 4), (7, 5)]);
}

/// Takes the numbers out of a design file's text: a design saved before
/// mitcad#6105.
fn without_numbers(value: &mut Value) -> usize {
    match value {
        Value::Object(fields) => {
            let own = usize::from(fields.remove("model_space_number").is_some());
            own + fields.values_mut().map(without_numbers).sum::<usize>()
        }
        Value::Array(items) => items.iter_mut().map(without_numbers).sum(),
        _ => 0,
    }
}

#[test]
fn a_design_of_before_opens_numbered_in_the_order_of_the_ids() {
    let mut doc = three_views();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 4, "label": "DETAIL PLAN"}),
    );
    let mut text: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert_eq!(without_numbers(&mut text), 3);
    let opened = Document::from_json(&text.to_string(), kernel()).unwrap();
    // By id over both sheets (4 is on the first sheet, 3 on the second).
    assert_eq!(numbers(&opened), [(2, 1), (3, 2), (4, 3)]);
    assert_eq!(row(&rows(&opened), 4)["label"], "DETAIL PLAN");
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

#[test]
fn the_undo_steps_name_a_model_space_view_by_its_number() {
    // Beside Base View 1 the first model space view has the id 2.
    let mut doc = plan();
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Walls"}),
    );
    let edit = |fields: Value| {
        let mut command = json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 2});
        for (key, value) in fields.as_object().unwrap() {
            command[key.as_str()] = value.clone();
        }
        command
    };
    let steps = [
        (
            json!({"cmd": "drafting_viewport_layers", "drawing": "D1", "view": 2,
                   "freeze": ["Walls"]}),
            "Change the layers of Model Space View 1 of Plan",
        ),
        (
            edit(json!({"hidden": true})),
            "Hide Model Space View 1 of Plan",
        ),
        (
            edit(json!({"hidden": false})),
            "Show Model Space View 1 of Plan",
        ),
        (
            edit(json!({"move": [5, 0]})),
            "Move Model Space View 1 of Plan",
        ),
        (
            edit(json!({"label": "FLOOR PLAN"})),
            "Edit Model Space View 1 of Plan",
        ),
        (
            edit(json!({"label_move": [0, -5]})),
            "Move the label of Model Space View 1 of Plan",
        ),
        (
            json!({"cmd": "add_drawing_sketch", "drawing": "D1", "view": 2}),
            "Add Sketch1 to Model Space View 1 of Plan",
        ),
        (
            json!({"cmd": "edit_drawing_sketch", "drawing": "D1", "view": 2, "sketch": 1,
                   "shown": false}),
            "Edit Sketch1 in Model Space View 1 of Plan",
        ),
        (
            json!({"cmd": "delete_drawing_sketch", "drawing": "D1", "view": 2, "sketch": 1}),
            "Delete Sketch1 from Model Space View 1 of Plan",
        ),
        // A new one: the number it is given, not its id (3).
        (
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "at": [300, 100],
                   "subject": {"type": "model_space",
                               "window": {"min": [0, 0], "max": [200, 100]}, "scale": 0.1}}),
            "Add Model Space View 2 to Plan",
        ),
        // The base view keeps its id as its number.
        (
            json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "hidden": true}),
            "Hide view 1 of Plan",
        ),
        (
            json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": 2}),
            "Delete Model Space View 1 of Plan",
        ),
        // The second one's number stays when the first is gone.
        (
            json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": 3}),
            "Delete Model Space View 2 of Plan",
        ),
        (
            json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": 1}),
            "Delete view 1 of Plan",
        ),
    ];
    for (step, label) in steps {
        command(&mut doc, step.clone());
        assert_eq!(undo_label(&doc), label, "{step}");
    }
}
