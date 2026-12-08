// SPDX-License-Identifier: MIT
//! Base views out of date with what they stand for (mitcad#3649, GitHub
//! mitcad/Mitcad#1244) on the mock kernel: a view placed with the whole
//! design records what else the design held and what was taken out of it
//! on purpose, so that the drawing query reports the placements added
//! since (`missing`) and the recorded ones gone (`gone`), each view's
//! sheet summarises them for its tab, Update from Model clears them and
//! undo brings them back; an export marks them only when asked to.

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

/// A body of `width` x 30 x 5 in the active component: its id.
fn body(doc: &mut Document<MockKernel>, width: f64) -> String {
    let sketch = command(doc, json!({"cmd": "sketch.create"}))["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0],
               "width": width, "height": 30}),
    );
    let feature = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": R}],
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}),
    )["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    format!("{feature}.b0")
}

/// A new component in the active one, active now: its occurrence.
fn component(doc: &mut Document<MockKernel>, name: &str) -> String {
    command(doc, json!({"cmd": "create_component", "name": name}))["occurrence"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn activate_root(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "activate_component", "component": "C0"}));
}

/// Frame and Mattress, each a component with one body placed once in the
/// root: the document and the two occurrences.
fn bed() -> (Document<MockKernel>, String, String) {
    let mut doc = Document::new(MockKernel::default());
    let frame = component(&mut doc, "Frame");
    body(&mut doc, 200.0);
    activate_root(&mut doc);
    let mattress = component(&mut doc, "Mattress");
    body(&mut doc, 180.0);
    activate_root(&mut doc);
    (doc, frame, mattress)
}

/// The hardware the reporter added: two desk hinges (each a Hinge with a
/// nested Leaf component's body and a pin of its own), a leg hinge of two
/// bodies and two spacers: eight placements, the leaf's and the pin's
/// repeated in two hinges. The occurrences of the two desk hinges.
fn add_hardware(doc: &mut Document<MockKernel>) -> (String, String) {
    let hinge = component(doc, "Desk Hinge");
    component(doc, "Leaf");
    body(doc, 20.0);
    command(
        doc,
        json!({"cmd": "activate_component", "component": "Desk Hinge"}),
    );
    body(doc, 4.0);
    activate_root(doc);
    let second = command(
        doc,
        json!({"cmd": "copy_occurrence", "occurrence": hinge,
               "transform": {"translation": [0, 300, 0]}}),
    )["occurrence"]
        .as_str()
        .unwrap()
        .to_owned();
    component(doc, "Leg Hinge");
    body(doc, 25.0);
    body(doc, 6.0);
    activate_root(doc);
    let spacer = component(doc, "Spacer");
    body(doc, 10.0);
    activate_root(doc);
    command(
        doc,
        json!({"cmd": "copy_occurrence", "occurrence": spacer,
               "transform": {"translation": [50, 0, 0]}}),
    );
    (hinge, second)
}

fn drawing(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))
}

/// A view of a sheet of D1 in the `drawing` query.
fn view(doc: &Document<MockKernel>, sheet: usize, id: u64) -> Value {
    drawing(doc)["sheets"][sheet]["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id} on sheet {sheet}"))
}

fn missing(view: &Value) -> usize {
    view["missing"].as_array().map_or(0, Vec::len)
}

/// Each sheet's views marked out of date, for its tab.
fn marked(doc: &Document<MockKernel>) -> Vec<Value> {
    drawing(doc)["sheets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["out_of_date_views"].clone())
        .collect()
}

/// The reporter's drawing: Sheet1 a front view of the whole design (1)
/// with its projected view (2), Sheet2 an isometric view (3), Sheet3 a
/// top view (4), each base view of the whole design.
fn three_sheets(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [150, 150], "scale": "1:1"}),
    );
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "right"}),
    );
    for (sheet, direction) in [(1, "iso"), (2, "top")] {
        command(doc, json!({"cmd": "add_drawing_sheet", "drawing": "D1"}));
        command(
            doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "sheet": sheet, "type": "base",
                   "direction": direction, "at": [150, 150], "scale": "1:1"}),
        );
    }
}

#[test]
fn the_reporters_stale_views_report_every_new_placement() {
    let (mut doc, _frame, mattress) = bed();
    three_sheets(&mut doc);
    let front = view(&doc, 0, 1);
    assert_eq!(front["scope"], "component", "{front}");
    assert_eq!(front["out_of_date"], false, "{front}");
    assert_eq!(front["warn_out_of_date"], true, "{front}");
    assert_eq!(marked(&doc), [json!([]), json!([]), json!([])]);

    let (hinge, second) = add_hardware(&mut doc);
    // Every base view keeps what it showed and reports the eight
    // placements added; the projected view is traced to its base view.
    for (sheet, id) in [(0, 1), (1, 3), (2, 4)] {
        let v = view(&doc, sheet, id);
        assert_eq!(v["out_of_date"], true, "{v}");
        assert_eq!(missing(&v), 8, "{v}");
        assert_eq!(v["gone"], json!([]), "{v}");
    }
    let projected = view(&doc, 0, 2);
    assert_eq!(projected["out_of_date_from"], 1, "{projected}");
    assert!(projected.get("missing").is_none(), "{projected}");
    assert_eq!(marked(&doc), [json!([1]), json!([3]), json!([4])]);
    // The leaf's body placed in both desk hinges counts twice, each at its
    // nested occurrence.
    let front = view(&doc, 0, 1);
    let leaves: Vec<&Value> = front["missing"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| {
            m["occurrence"].as_str().is_some_and(|o| {
                o.contains('/') && (o.starts_with(&hinge) || o.starts_with(&second))
            })
        })
        .collect();
    assert_eq!(leaves.len(), 2, "{front}");
    assert_eq!(leaves[0]["body"], leaves[1]["body"], "{front}");
    assert_ne!(leaves[0]["occurrence"], leaves[1]["occurrence"], "{front}");

    // The lightweight `drawings` query marks the rows and the tabs too.
    let listed = query(&doc, json!({"query": "drawings"}));
    let sheets = listed[0]["sheets"].as_array().unwrap();
    assert_eq!(sheets[0]["out_of_date_views"], json!([1]));
    assert_eq!(sheets[1]["out_of_date_views"], json!([3]));
    let rows = sheets[0]["contents"].as_array().unwrap();
    assert_eq!(rows[0]["out_of_date"], true, "{rows:?}");
    assert_eq!(missing(&rows[0]), 8, "{rows:?}");
    assert_eq!(rows[1]["out_of_date_from"], 1, "{rows:?}");

    // Update from Model on the top view: it shows all, the others stay.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 4,
               "subject": {"type": "design"}}),
    );
    assert_eq!(undo_label(&doc), "Update view 4 of Drawing1");
    let top = view(&doc, 2, 4);
    assert_eq!(top["out_of_date"], false, "{top}");
    assert_eq!(missing(&top), 0, "{top}");
    assert_eq!(top["subject"]["bodies"].as_array().map(Vec::len), Some(10));
    assert_eq!(marked(&doc), [json!([1]), json!([3]), json!([])]);
    // Undo: its membership and warning as they were; redo clears again.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(missing(&view(&doc, 2, 4)), 8);
    assert_eq!(
        view(&doc, 2, 4)["subject"]["bodies"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(missing(&view(&doc, 2, 4)), 0);

    // Exports carry no mark unless asked for a review copy.
    let dir = mitcad_model::testing::unique_temp_dir("stale-views");
    let svg = dir.join("bed.svg").to_string_lossy().into_owned();
    let plain = command(
        &mut doc,
        json!({"cmd": "export_drawing", "path": svg, "drawing": "D1"}),
    );
    assert!(plain.get("view_warnings").is_none(), "{plain}");
    let first = std::fs::read_to_string(&svg).unwrap();
    assert!(!first.contains("view-warning"));
    assert!(!first.contains("Out of date"));
    let review = command(
        &mut doc,
        json!({"cmd": "export_drawing", "path": svg, "drawing": "D1",
               "include_view_warnings": true}),
    );
    assert_eq!(review["view_warnings"], 2, "{review}");
    let first = std::fs::read_to_string(&svg).unwrap();
    assert!(
        first.contains(r#"<g class="view-warning" id="W1">"#),
        "{first}"
    );
    assert!(
        first.contains(">Out of date: 8 bodies not shown<"),
        "{first}"
    );
    // The refreshed sheet has none.
    let third = std::fs::read_to_string(dir.join("bed-3.svg")).unwrap();
    assert!(!third.contains("view-warning"));
    let dxf = dir.join("bed.dxf").to_string_lossy().into_owned();
    command(
        &mut doc,
        json!({"cmd": "export_drawing", "path": dxf, "drawing": "D1", "sheet": 0}),
    );
    assert!(
        !std::fs::read_to_string(&dxf)
            .unwrap()
            .contains("Out of date")
    );
    command(
        &mut doc,
        json!({"cmd": "export_drawing", "path": dxf, "drawing": "D1", "sheet": 0,
               "include_view_warnings": true}),
    );
    let text = std::fs::read_to_string(&dxf).unwrap();
    assert!(text.contains("Out of date: 8 bodies not shown"));
    assert!(text.contains("VIEW_WARNING_RED"));
    let pdf = dir.join("bed.pdf").to_string_lossy().into_owned();
    let review = command(
        &mut doc,
        json!({"cmd": "export_drawing", "path": pdf, "drawing": "D1",
               "include_view_warnings": true}),
    );
    assert_eq!(review["view_warnings"], 2, "{review}");
    let error = refused(
        &mut doc,
        json!({"cmd": "export_drawing", "path": pdf, "drawing": "D1",
               "include_view_warnings": "yes"}),
    );
    assert!(error.contains("must be true or false"), "{error}");

    // Warn When View Is Out of Date cleared on the isometric view: no
    // mark, no tab; the query still reports it. Not a projected view's.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 3,
               "warn_out_of_date": false}),
    );
    let iso = view(&doc, 1, 3);
    assert_eq!(iso["warn_out_of_date"], false, "{iso}");
    assert_eq!(iso["out_of_date"], true, "{iso}");
    assert_eq!(missing(&iso), 8);
    assert_eq!(marked(&doc), [json!([1]), json!([]), json!([])]);
    let review = command(
        &mut doc,
        json!({"cmd": "export_drawing", "path": pdf, "drawing": "D1",
               "include_view_warnings": true}),
    );
    assert_eq!(review["view_warnings"], 1, "{review}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 2,
               "warn_out_of_date": false}),
    );
    assert!(
        error.contains("only a base view placed with the whole"),
        "{error}"
    );
    std::fs::remove_dir_all(&dir).ok();

    // Saved and opened again: the same state.
    let mut again = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    command(&mut again, json!({"cmd": "recompute"}));
    assert_eq!(missing(&view(&again, 0, 1)), 8);
    assert_eq!(view(&again, 1, 3)["warn_out_of_date"], false);
    assert_eq!(missing(&view(&again, 2, 4)), 0);
    assert_eq!(marked(&again), [json!([1]), json!([]), json!([])]);

    // A recorded occurrence deleted: gone, by what, beside the warning
    // the view had before.
    command(
        &mut doc,
        json!({"cmd": "delete_occurrence", "occurrence": mattress}),
    );
    let front = view(&doc, 0, 1);
    let gone = front["gone"].as_array().unwrap();
    assert_eq!(gone.len(), 1, "{front}");
    assert_eq!(gone[0]["what"], "occurrence", "{front}");
    assert_eq!(gone[0]["occurrence"], mattress.as_str(), "{front}");
    assert_eq!(
        front["warnings"].as_array().map(Vec::len),
        Some(1),
        "{front}"
    );
    // The refreshed view reports it gone too.
    assert_eq!(view(&doc, 2, 4)["out_of_date"], true);
}

#[test]
fn a_component_cleared_in_shows_is_neither_new_nor_brought_back() {
    let (mut doc, frame, mattress) = bed();
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [150, 150], "scale": "1:1"}),
    );
    let recorded = view(&doc, 0, 1)["subject"].clone();
    let frame_body = recorded["bodies"][0].clone();
    assert_eq!(frame_body["occurrence"], frame.as_str());
    // A view without the mattress: cleared in its Shows.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "subject": {"type": "bodies", "bodies": [frame_body]}}),
    );
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert_eq!(
        file["drawings"][0]["sheets"][0]["views"][0]["scope"],
        json!({"type": "component", "excluded_occurrences": [mattress]})
    );
    // A pillow added to the mattress is not new; a spacer is.
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "Mattress"}),
    );
    body(&mut doc, 40.0);
    activate_root(&mut doc);
    assert_eq!(view(&doc, 0, 1)["out_of_date"], false);
    component(&mut doc, "Spacer");
    let spacer = body(&mut doc, 10.0);
    activate_root(&mut doc);
    let front = view(&doc, 0, 1);
    assert_eq!(missing(&front), 1, "{front}");
    assert_eq!(front["missing"][0]["body"], spacer.as_str());
    // Update from Model brings the spacer, not the mattress.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "subject": {"type": "design"}}),
    );
    let front = view(&doc, 0, 1);
    assert_eq!(front["out_of_date"], false, "{front}");
    let shown: Vec<String> = front["subject"]["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["occurrence"].as_str().unwrap_or_default().to_owned())
        .collect();
    assert_eq!(shown.len(), 2, "{front}");
    assert!(!shown.contains(&mattress), "{front}");
    // Undo: without the spacer, which is new again.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(missing(&view(&doc, 0, 1)), 1);
}

#[test]
fn chosen_bodies_occurrences_and_older_files_keep_their_behavior() {
    let (mut doc, _frame, mattress) = bed();
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    // A view of chosen bodies, one of an occurrence, one of the design.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [150, 150], "scale": "1:1"}),
    );
    let chosen = json!({"type": "bodies", "bodies": [view(&doc, 0, 1)["subject"]["bodies"][0]]});
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [100, 60], "scale": "1:1", "subject": chosen}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "right",
               "at": [300, 60], "scale": "1:1",
               "subject": {"type": "occurrence", "occurrence": mattress}}),
    );
    assert_eq!(view(&doc, 0, 2)["scope"], "chosen");
    let own = view(&doc, 0, 3);
    assert!(own.get("out_of_date").is_none(), "{own}");
    // The older file: the design view's scope taken out, as a design file
    // written before it has it.
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["drawings"][0]["sheets"][0]["views"][0]
        .as_object_mut()
        .unwrap()
        .remove("scope");
    let mut older = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    command(&mut older, json!({"cmd": "recompute"}));
    assert_eq!(view(&older, 0, 1)["scope"], Value::Null);
    for doc in [&mut doc, &mut older] {
        command(
            doc,
            json!({"cmd": "activate_component", "component": "Mattress"}),
        );
        body(doc, 40.0);
        activate_root(doc);
    }
    // The design's view says so; the chosen one keeps its bodies quietly;
    // the occurrence's draws the new body and has nothing to say.
    assert_eq!(missing(&view(&doc, 0, 1)), 1);
    assert_eq!(view(&doc, 0, 2)["out_of_date"], false);
    assert_eq!(marked(&doc)[0], json!([1]));
    // The older view guesses nothing: not out of date until its Shows are
    // reviewed; after that, what is added next is.
    assert_eq!(view(&older, 0, 1)["out_of_date"], false);
    let kept = view(&older, 0, 1)["subject"].clone();
    command(
        &mut older,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "subject": kept}),
    );
    assert_eq!(view(&older, 0, 1)["scope"], "component");
    assert_eq!(view(&older, 0, 1)["out_of_date"], false);
    component(&mut older, "Spacer");
    body(&mut older, 10.0);
    activate_root(&mut older);
    assert_eq!(missing(&view(&older, 0, 1)), 1);
    assert_eq!(view(&older, 0, 2)["out_of_date"], false);
    // A chosen view's warning cannot be turned off: it has none.
    let error = refused(
        &mut older,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 2,
               "warn_out_of_date": false}),
    );
    assert!(error.contains("only a base view placed"), "{error}");
}

#[test]
fn a_file_written_before_views_recorded_bodies_is_pinned_with_its_scope() {
    let (mut doc, _frame, mattress) = bed();
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_visible", "occurrence": mattress, "visible": false}),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [150, 150], "scale": "1:1"}),
    );
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let stored = file["drawings"][0]["sheets"][0]["views"][0]
        .as_object_mut()
        .unwrap();
    stored.remove("subject");
    stored.remove("scope");
    let mut old = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    command(&mut old, json!({"cmd": "recompute"}));
    let pinned = view(&old, 0, 1);
    assert_eq!(pinned["scope"], "component", "{pinned}");
    // The hidden mattress is known: shown later, not new.
    command(
        &mut old,
        json!({"cmd": "set_occurrence_visible", "occurrence": mattress, "visible": true}),
    );
    assert_eq!(view(&old, 0, 1)["out_of_date"], false);
    component(&mut old, "Spacer");
    body(&mut old, 10.0);
    activate_root(&mut old);
    assert_eq!(missing(&view(&old, 0, 1)), 1);
}
