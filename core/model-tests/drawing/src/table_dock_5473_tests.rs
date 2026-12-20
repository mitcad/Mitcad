// SPDX-License-Identifier: MIT
//! Drawing tables docked to the frame and the title block (mitcad#5473):
//! on the mock kernel, a bill of materials dragged near the frame's upper
//! right corner on an ISO and an ANSI sheet lands with its box's upper
//! right corner on it, one dragged near the title block's top on the top
//! of the revision table's room; the `drawing_snap` answer names the dock,
//! the drop keeps it, and the docked tables stay flush as a column and a
//! component are added (the one on the title block growing upward). A
//! free drag and a drag off every snap leave them undocked; a hole table
//! and a bend table dock the same way; a sheet without a frame or a title
//! block snaps nothing; undone, saved and read again, and a design without
//! the key read as before.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// Rounding of the layout's sums.
const EPS: f64 = 1e-6;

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

fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// A table's box on the sheet (its entry's `table_box`): its lower left
/// and upper right corners.
fn table_box(doc: &Document<MockKernel>, id: u64) -> ([f64; 2], [f64; 2]) {
    let entry = annotation(doc, id);
    let b = &entry["table_box"];
    assert!(b.is_array(), "{entry}");
    (point(&b[0]), point(&b[1]))
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < EPS && (a[1] - b[1]).abs() < EPS
}

/// The `drawing_snap` answer for a table's drag by `delta`.
fn snap(doc: &Document<MockKernel>, id: u64, delta: [f64; 2], free: bool) -> Value {
    query(
        doc,
        json!({"query": "drawing_snap", "free": free,
               "command": {"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
                           "move": delta}}),
    )
}

/// A table's drag by `delta` dropped as the application drops it: the
/// snap's `move`, with its `dock` when it gives one.
fn drop(doc: &mut Document<MockKernel>, id: u64, delta: [f64; 2]) -> Value {
    let answer = snap(doc, id, delta, false);
    let mut edit = json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
                          "move": answer["move"]});
    if answer.get("dock").is_some() {
        edit["table"] = json!({"dock": answer["dock"]});
    }
    command(doc, edit);
    answer
}

/// The drag that takes a table's box's upper right corner to `to`.
fn upper_right_to(doc: &Document<MockKernel>, id: u64, to: [f64; 2]) -> [f64; 2] {
    let (_, max) = table_box(doc, id);
    [to[0] - max[0], to[1] - max[1]]
}

/// The drag that takes a table's box's lower left corner to `to`.
fn lower_left_to(doc: &Document<MockKernel>, id: u64, to: [f64; 2]) -> [f64; 2] {
    let (min, _) = table_box(doc, id);
    [to[0] - min[0], to[1] - min[1]]
}

/// A component of one block at `corner` of the top view, placed in the
/// design.
fn add_component(doc: &mut Document<MockKernel>, name: &str, corner: [f64; 2]) {
    command(doc, json!({"cmd": "create_component", "name": name}));
    let sketch = command(doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    command(
        doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": corner, "width": 10,
               "height": 10}),
    );
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": R}],
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}),
    );
    command(doc, json!({"cmd": "activate_component", "component": "C0"}));
}

/// A Plate and a Pin on a drawing of `template` (its own sheet size; A3
/// for ISO) with two bills of materials on its top view, (150, 200) and
/// (60, 200) their upper left corners.
fn boms(template: &str) -> (Document<MockKernel>, u64, u64) {
    let mut doc = Document::new(MockKernel::default());
    add_component(&mut doc, "Plate", [0.0, 0.0]);
    add_component(&mut doc, "Pin", [0.0, 40.0]);
    let drawing = if template == "iso" {
        json!({"cmd": "add_drawing", "size": "A3", "template": "iso"})
    } else {
        json!({"cmd": "add_drawing", "template": template})
    };
    command(&mut doc, drawing);
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [120, 150], "scale": "1:1"}),
    );
    let mut list = |at: [f64; 2]| {
        command(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                   "type": "parts_list", "at": at,
                   "table": {"columns": ["item", "quantity", "name"]}}),
        )["annotation"]
            .as_u64()
            .unwrap()
    };
    let (a, b) = (list([150.0, 200.0]), list([60.0, 200.0]));
    (doc, a, b)
}

/// The frame's upper right corner and the title block's left side and
/// the top of its revision room (4 rows and the header, 5 mm each) on
/// each template's sheet.
fn outlines(template: &str) -> ([f64; 2], f64, f64) {
    match template {
        // A3, margins 20, 10, 10, 10; a 180 x 36 mm block.
        "iso" => ([410.0, 287.0], 230.0, 10.0 + 36.0 + 25.0),
        // ANSI B (431.8 x 279.4), margins 12.7; a 178 x 40 mm block.
        _ => ([419.1, 266.7], 419.1 - 178.0, 12.7 + 40.0 + 25.0),
    }
}

fn docks_and_stays_flush(template: &str) {
    let (mut doc, corner_list, top_list) = boms(template);
    let saved_before = doc.to_json();
    assert!(!saved_before.contains("\"dock\""), "{saved_before}");
    let (frame, block_left, room_top) = outlines(template);

    // Near the frame's upper right corner (1.5 and 1 mm off): flush on it,
    // the answer naming the dock.
    let delta = upper_right_to(&doc, corner_list, [frame[0] - 1.5, frame[1] - 1.0]);
    let answer = snap(&doc, corner_list, delta, false);
    assert_eq!(answer["snapped"], true, "{answer}");
    assert_eq!(
        answer["dock"],
        json!({"outline": "frame", "at": "upper_right"}),
        "{answer}"
    );
    // Free (Shift or Alt): as dragged.
    let free = snap(&doc, corner_list, delta, true);
    assert_eq!(free["snapped"], false, "{free}");
    assert!(free.get("dock").is_none(), "{free}");
    drop(&mut doc, corner_list, delta);
    let (_, max) = table_box(&doc, corner_list);
    assert!(near(max, frame), "{max:?} {frame:?}");
    let entry = annotation(&doc, corner_list);
    assert_eq!(
        entry["table"]["dock"],
        json!({"outline": "frame", "at": "upper_right"}),
        "{entry}"
    );
    let undo = query(&doc, json!({"query": "document"}))["undo"].clone();
    assert!(undo.as_str().unwrap().starts_with("Move"), "{undo}");

    // Near the title block's top, 2 mm over its revision room, 10 mm right
    // of its left side: its bottom on the room's top.
    let delta = lower_left_to(&doc, top_list, [block_left + 10.0, room_top + 2.0]);
    let answer = drop(&mut doc, top_list, delta);
    assert_eq!(
        answer["dock"],
        json!({"outline": "title_block", "at": "top"}),
        "{answer}"
    );
    let (min, _) = table_box(&doc, top_list);
    assert!(near(min, [block_left + 10.0, room_top]), "{min:?}");

    // A column more and a component added (the view updated from the
    // model): the first still on the frame's corner, wider and taller;
    // the second still on the block's top, grown upward.
    let (corner_min, _) = table_box(&doc, corner_list);
    let (_, top_max) = table_box(&doc, top_list);
    for id in [corner_list, top_list] {
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
                   "table": {"columns": ["item", "quantity", "name", "description"]}}),
        );
    }
    add_component(&mut doc, "Washer", [0.0, 60.0]);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "subject": {"type": "design"}}),
    );
    assert_eq!(
        annotation(&doc, corner_list)["rows"],
        3,
        "{}",
        annotation(&doc, corner_list)
    );
    let (min, max) = table_box(&doc, corner_list);
    assert!(near(max, frame), "{max:?} {frame:?}");
    assert!(
        min[0] < corner_min[0] - 1.0 && min[1] < corner_min[1] - 1.0,
        "{min:?} {corner_min:?}"
    );
    // Its place given where the sheet draws it.
    let entry = annotation(&doc, corner_list);
    assert!(
        (entry["table"]["place"][0].as_f64().unwrap() - min[0]).abs() < EPS,
        "{entry}"
    );
    let (min, max) = table_box(&doc, top_list);
    assert!((min[1] - room_top).abs() < EPS, "{min:?}");
    assert!(max[1] > top_max[1] + 1.0, "{max:?} {top_max:?}");

    // Saved with the dock and read again as it is.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let kept = &file["drawings"][0]["sheets"][0]["views"][0]["annotations"];
    let docks: Vec<&Value> = kept
        .as_array()
        .unwrap()
        .iter()
        .map(|a| &a["table"]["dock"])
        .collect();
    assert!(
        docks.contains(&&json!({"outline": "frame", "at": "upper_right"})),
        "{kept}"
    );
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);

    // Dragged off every snap: free again, moved from where it was drawn.
    let (before_min, before_max) = table_box(&doc, corner_list);
    let answer = drop(&mut doc, corner_list, [-60.0, -40.0]);
    assert_eq!(answer["snapped"], false, "{answer}");
    let entry = annotation(&doc, corner_list);
    assert!(entry["table"]["dock"].is_null(), "{entry}");
    let (min, max) = table_box(&doc, corner_list);
    assert!(
        near(min, [before_min[0] - 60.0, before_min[1] - 40.0]),
        "{min:?}"
    );
    assert!(
        near(max, [before_max[0] - 60.0, before_max[1] - 40.0]),
        "{max:?}"
    );
    // Undone: docked on the corner again.
    command(&mut doc, json!({"cmd": "undo"}));
    let (_, max) = table_box(&doc, corner_list);
    assert!(near(max, frame), "{max:?}");
    assert_eq!(
        annotation(&doc, corner_list)["table"]["dock"]["at"],
        "upper_right"
    );

    // Free (Shift or Alt) within reach: placed as dropped, undocked.
    let delta = upper_right_to(&doc, top_list, [frame[0] - 1.0, frame[1] - 40.0]);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": top_list,
               "move": delta}),
    );
    let (_, max) = table_box(&doc, top_list);
    assert!(near(max, [frame[0] - 1.0, frame[1] - 40.0]), "{max:?}");
    assert!(annotation(&doc, top_list)["table"]["dock"].is_null());
}

#[test]
fn a_bill_of_materials_docks_on_an_iso_sheet() {
    docks_and_stays_flush("iso");
}

#[test]
fn a_bill_of_materials_docks_on_an_ansi_sheet() {
    docks_and_stays_flush("ansi");
}

#[test]
fn a_dock_the_title_block_has_no_side_of_is_refused_in_words() {
    let (mut doc, list, _) = boms("iso");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": list,
               "table": {"dock": {"outline": "title_block", "at": "bottom"}}}),
    );
    assert!(
        error.contains("docks to the title block's top, its left side or their corners"),
        "{error}"
    );
    // Docked by the edit alone: flush on the frame's upper left corner;
    // `null` sets it free where it is drawn.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": list,
               "table": {"dock": {"outline": "frame", "at": "upper_left"}}}),
    );
    let (min, max) = table_box(&doc, list);
    assert!((min[0] - 20.0).abs() < EPS && (max[1] - 287.0).abs() < EPS);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": list,
               "table": {"dock": null}}),
    );
    assert!(annotation(&doc, list)["table"]["dock"].is_null());
    let (free_min, free_max) = table_box(&doc, list);
    assert!(near(free_min, min) && near(free_max, max), "{free_min:?}");
}

#[test]
fn a_sheet_without_frame_or_title_block_snaps_nothing() {
    let mut doc = Document::new(MockKernel::default());
    add_component(&mut doc, "Plate", [0.0, 0.0]);
    command(
        &mut doc,
        json!({"cmd": "add_drawing", "size": "A3", "template": "blank"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [120, 150], "scale": "1:1"}),
    );
    let list = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
               "type": "parts_list", "at": [150, 200]}),
    )["annotation"]
        .as_u64()
        .unwrap();
    // Where the ISO frame's corner would be: as dragged.
    let delta = upper_right_to(&doc, list, [408.5, 286.0]);
    let answer = snap(&doc, list, delta, false);
    assert_eq!(answer["snapped"], false, "{answer}");
    assert!(answer.get("dock").is_none(), "{answer}");
}

#[test]
fn a_hole_table_docks_and_stays_flush_as_its_columns_change() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_holes.set(Some(6.6));
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "add_drawing", "size": "A3", "template": "iso"},
            {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
             "at": [100, 150], "scale": "1:1"},
        ]),
    );
    let table = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "hole_table",
               "at": [200, 220]}),
    )["annotation"]
        .as_u64()
        .unwrap();
    assert_eq!(annotation(&doc, table)["rows"], 1);
    // Its box is its title and grid, not its tags at the holes.
    let (min, _) = table_box(&doc, table);
    assert!(min[0] > 199.0, "{min:?}");
    let delta = upper_right_to(&doc, table, [408.0, 285.0]);
    let answer = drop(&mut doc, table, delta);
    assert_eq!(answer["dock"]["at"], "upper_right", "{answer}");
    let (wide, max) = table_box(&doc, table);
    assert!(near(max, [410.0, 287.0]), "{max:?}");
    // Three columns of six: narrower, its upper right corner kept.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": table,
               "table": {"columns": ["tag", "x", "y"]}}),
    );
    let (narrow, max) = table_box(&doc, table);
    assert!(near(max, [410.0, 287.0]), "{max:?}");
    assert!(narrow[0] > wide[0] + 1.0, "{narrow:?} {wide:?}");
}

#[test]
fn a_bend_table_docks_on_the_title_block_and_stays_flush() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "sheet_rules", "thickness": 1, "bend_radius": 2,
              "allowance": {"type": "k_factor", "k": 0.4}, "reference_side": "front",
              "bend_relief": {"type": "round", "width": 1, "depth": 3},
              "corner_relief": {"type": "rectangular", "width": 1, "depth": 3}}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 40, "height": 20},
            {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1",
              "profiles": [{"sketch": "F2", "region": R}]}},
            {"cmd": "add_drawing", "size": "A3", "template": "iso"},
        ]),
    );
    let view = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "subject": {"type": "flat_pattern", "body": "F3.b0"}, "at": [150, 150],
               "scale": "1:1"}),
    )["view"]
        .clone();
    let table = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": view,
               "type": "bend_table", "at": [100, 120]}),
    )["annotation"]
        .as_u64()
        .unwrap();
    assert_eq!(annotation(&doc, table)["broken"], false);
    // On the corner where the block's top meets the frame's right side.
    let (min, max) = table_box(&doc, table);
    let delta = [410.0 - 2.0 - max[0], 71.0 + 1.0 - min[1]];
    let answer = drop(&mut doc, table, delta);
    assert_eq!(
        answer["dock"],
        json!({"outline": "title_block", "at": "upper_right"}),
        "{answer}"
    );
    let (min, max) = table_box(&doc, table);
    assert!((max[0] - 410.0).abs() < EPS && (min[1] - 71.0).abs() < EPS);
    // Two columns of four: narrower, its lower right corner kept.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": table,
               "table": {"columns": ["order", "angle"]}}),
    );
    let (narrow, max) = table_box(&doc, table);
    assert!((max[0] - 410.0).abs() < EPS && (narrow[1] - 71.0).abs() < EPS);
    assert!(narrow[0] > min[0] + 1.0, "{narrow:?} {min:?}");
}
