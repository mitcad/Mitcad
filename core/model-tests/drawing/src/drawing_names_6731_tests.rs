// SPDX-License-Identifier: MIT
//! What a drawing's texts and drawing sketches read of the design
//! (mitcad#6731), with the mock kernel: a component's drawing has a note
//! with a parameter's value, and a drawing sketch with one dimension on
//! another parameter and one on a table, which nothing else reads.
//!
//! - Copied into another design (Insert Component as a copy) they show and
//!   measure what they did, also where that design has others of the names;
//!   a copy within the design follows the copy's own dimension.
//! - The sketch's dimensions follow a rename of the parameter, the table
//!   and the column, each in its one undo step.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;
use mitcad_model_drawing::shared::SharedDrawing;

type Doc = Document<MockKernel>;

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn design() -> Doc {
    let doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    doc.kernel().lists_geometry.set(true);
    doc
}

fn add_parameter(doc: &mut Doc, name: &str, expression: &str) {
    run(
        doc,
        json!({"cmd": "add_parameter", "name": name, "expression": expression}),
    );
}

fn set_parameter(doc: &mut Doc, name: &str, expression: &str) {
    run(
        doc,
        json!({"cmd": "set_parameter", "name": name, "expression": expression}),
    );
}

/// Sets the table `name`: one column with these lengths (mm).
fn set_table(doc: &mut Doc, name: &str, column: &str, lengths: [f64; 2]) {
    run(
        doc,
        json!({"cmd": "set_table", "name": name, "table": {
            "columns": [{"name": column, "unit": "mm"}],
            "rows": [[lengths[0]], [lengths[1]]]}}),
    );
}

/// The design copied from: the parameters Span (120 mm) and reach (30 mm)
/// and the table Sizes (12 and 20 mm), which no feature reads, and the
/// component Unit, a box 40 mm long with a drawing of its own, a front view
/// on it. The Unit's occurrence.
fn unit() -> (Doc, OccurrenceUid) {
    let mut doc = design();
    add_parameter(&mut doc, "Span", "120 mm");
    add_parameter(&mut doc, "reach", "30 mm");
    set_table(&mut doc, "Sizes", "Long", [12.0, 20.0]);
    let (unit, placed) = doc
        .create_component(Some("Unit"), Transform::IDENTITY, true)
        .unwrap();
    run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {
            "type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
            "length": 40, "width": 25, "height": 10, "operation": "new_body"}}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    run(
        &mut doc,
        json!({"cmd": "add_drawing", "component": unit.to_string(), "size": "A3"}),
    );
    let drawing = last_drawing(&doc);
    run(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": drawing, "type": "base",
               "direction": "front", "at": [100, 120], "scale": "1:1"}),
    );
    (doc, placed)
}

/// The id of the drawing added last.
fn last_drawing(doc: &Doc) -> String {
    doc.drawings().last().expect("a drawing").uid.to_string()
}

/// Adds the note `text` to the drawing, and a drawing sketch in its view
/// with a line of its own for each of `lengths`, held to that length.
fn annotate(doc: &mut Doc, text: &str, lengths: [&str; 2]) {
    let drawing = last_drawing(doc);
    run(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": drawing, "type": "text",
               "at": [30, 60], "text": text}),
    );
    run(
        doc,
        json!({"cmd": "add_drawing_sketch", "drawing": drawing, "view": 1}),
    );
    for (i, value) in lengths.into_iter().enumerate() {
        let y = 200.0 + 20.0 * i as f64;
        let mut edit = |edit: Value| {
            run(
                doc,
                json!({"cmd": "edit_drawing_sketch", "drawing": drawing, "view": 1, "sketch": 1,
                       "edits": [edit]}),
            )
        };
        let made = edit(json!({"op": "line", "points": [[100.0, y], [110.0, y]]}));
        let line = made["entities"].as_array().unwrap().last().unwrap().clone();
        edit(
            json!({"op": "dimension", "dimension": {"type": "length", "line": line},
                    "value": value}),
        );
    }
}

/// The unit with the note and the two dimensions the ticket names.
fn source() -> (Doc, OccurrenceUid) {
    let (mut doc, placed) = unit();
    annotate(
        &mut doc,
        "SPAN {param:Span}",
        ["reach / 2", "INDEX(Sizes.Long; 2)"],
    );
    check_note(
        &doc,
        &last_drawing(&doc),
        "SPAN {param:Span}",
        "SPAN 120 mm",
    );
    check_lengths(&doc, &last_drawing(&doc), [15.0, 20.0]);
    (doc, placed)
}

/// Asserts the drawing's one note as written and as the sheet shows it.
#[track_caller]
fn check_note(doc: &Doc, drawing: &str, written: &str, shown: &str) {
    let sheet = query(doc, json!({"query": "drawing", "drawing": drawing}))["sheets"][0].clone();
    let notes: Vec<&Value> = sheet["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["type"] == "text")
        .collect();
    assert_eq!(notes.len(), 1, "{}", sheet["annotations"]);
    assert_eq!(notes[0]["text"], written, "{}", notes[0]);
    assert_eq!(notes[0]["label"], shown, "{}", notes[0]);
}

/// The drawing sketch of a drawing.
fn sketch(doc: &Doc, drawing: &str) -> Value {
    query(
        doc,
        json!({"query": "drawing_sketch", "drawing": drawing, "view": 1, "sketch": 1}),
    )
}

/// The driving values of its dimensions as written.
fn written(doc: &Doc, drawing: &str) -> [String; 2] {
    let sketch = sketch(doc, drawing);
    [0, 1].map(|i| {
        sketch["dimensions"][i]["value"]
            .as_str()
            .unwrap_or_else(|| panic!("{sketch}"))
            .to_owned()
    })
}

/// Asserts what its dimensions measure, solved (mm).
#[track_caller]
fn check_lengths(doc: &Doc, drawing: &str, wanted: [f64; 2]) {
    let sketch = sketch(doc, drawing);
    assert_eq!(sketch["solved"], true, "{sketch}");
    for (i, wanted) in wanted.into_iter().enumerate() {
        let measured = sketch["dimensions"][i]["measured"].as_f64().unwrap();
        assert!((measured - wanted).abs() < 1e-6, "{measured}, not {wanted}");
    }
}

/// Inserts the source into `other` as a copy, from a file; the copied
/// drawing.
fn insert(other: &mut Doc, source: &Doc, folder: &str) -> String {
    let dir = mitcad_model::testing::unique_temp_dir(folder);
    let path = dir.join("unit.mitcad");
    std::fs::write(&path, source.to_json()).unwrap();
    run(
        other,
        json!({"cmd": "insert_component", "path": path.to_string_lossy(), "link": false}),
    );
    std::fs::remove_dir_all(&dir).ok();
    last_drawing(other)
}

#[test]
fn an_empty_design_gets_what_the_note_and_the_drawing_sketch_read() {
    let (source, _) = source();
    let mut other = design();
    let copy = insert(&mut other, &source, "6731-empty");
    check_note(&other, &copy, "SPAN {param:Span}", "SPAN 120 mm");
    assert_eq!(
        written(&other, &copy),
        ["reach / 2", "INDEX(Sizes.Long; 2)"]
    );
    check_lengths(&other, &copy, [15.0, 20.0]);

    // They follow the design's own now.
    set_parameter(&mut other, "Span", "80 mm");
    set_parameter(&mut other, "reach", "50 mm");
    set_table(&mut other, "Sizes", "Long", [12.0, 26.0]);
    check_note(&other, &copy, "SPAN {param:Span}", "SPAN 80 mm");
    check_lengths(&other, &copy, [25.0, 26.0]);
}

#[test]
fn others_of_the_same_names_there_are_not_what_the_copy_reads() {
    let (source, _) = source();
    let mut other = design();
    add_parameter(&mut other, "Span", "7 mm");
    add_parameter(&mut other, "reach", "100 mm");
    set_table(&mut other, "Sizes", "Long", [1.0, 2.0]);
    let copy = insert(&mut other, &source, "6731-taken");
    check_note(&other, &copy, "SPAN {param:Span_1}", "SPAN 120 mm");
    assert_eq!(
        written(&other, &copy),
        ["reach_1 / 2", "INDEX(Sizes_1.Long; 2)"]
    );
    check_lengths(&other, &copy, [15.0, 20.0]);

    // The design's own change nothing in the copy; those that came do.
    set_parameter(&mut other, "Span", "9 mm");
    set_parameter(&mut other, "reach", "200 mm");
    set_table(&mut other, "Sizes", "Long", [3.0, 4.0]);
    check_note(&other, &copy, "SPAN {param:Span_1}", "SPAN 120 mm");
    check_lengths(&other, &copy, [15.0, 20.0]);
    set_parameter(&mut other, "Span_1", "80 mm");
    set_parameter(&mut other, "reach_1", "50 mm");
    set_table(&mut other, "Sizes_1", "Long", [12.0, 26.0]);
    check_note(&other, &copy, "SPAN {param:Span_1}", "SPAN 80 mm");
    check_lengths(&other, &copy, [25.0, 26.0]);
}

/// The name of the length of a box 40 mm long other than `except`, the
/// parameter its feature holds.
fn box_length(doc: &Doc, except: Option<&str>) -> String {
    let listed = query(doc, json!({"query": "parameters"}));
    let named: Vec<&str> = listed
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["value"] == json!(40.0))
        .filter_map(|p| p["name"].as_str())
        .filter(|name| Some(*name) != except)
        .collect();
    assert_eq!(named.len(), 1, "{listed}");
    named[0].to_owned()
}

#[test]
fn a_copy_within_the_design_reads_its_own_dimension() {
    let (mut doc, placed) = unit();
    let length = box_length(&doc, None);
    annotate(
        &mut doc,
        &format!("L {{param:{length}}}"),
        [&format!("{length} / 2"), "reach"],
    );
    let original = last_drawing(&doc);
    doc.paste_new(placed, None).unwrap();
    let copy = last_drawing(&doc);
    assert_ne!(copy, original);
    let copied = box_length(&doc, Some(&length));
    // The box's length is the copy's own; the user parameter is shared.
    assert_eq!(
        written(&doc, &copy),
        [format!("{copied} / 2"), "reach".to_owned()]
    );
    set_parameter(&mut doc, &copied, "60 mm");
    let (own, theirs) = (
        format!("L {{param:{copied}}}"),
        format!("L {{param:{length}}}"),
    );
    check_note(&doc, &copy, &own, "L 60 mm");
    check_lengths(&doc, &copy, [30.0, 30.0]);
    check_note(&doc, &original, &theirs, "L 40 mm");
    check_lengths(&doc, &original, [20.0, 30.0]);
}

#[test]
fn a_drawing_sketch_s_dimensions_follow_renames_in_one_undo_step() {
    let (mut doc, _) = source();
    let drawing = last_drawing(&doc);
    let depth = doc.undo_depth();
    let renames = [
        json!({"cmd": "rename_parameter", "name": "reach", "new_name": "arm"}),
        json!({"cmd": "rename_table", "name": "Sizes", "new_name": "Lengths"}),
        json!({"cmd": "rename_table_column", "table": "Lengths", "name": "Long",
               "new_name": "Far"}),
    ];
    let after = [
        ["reach / 2", "INDEX(Sizes.Long; 2)"],
        ["arm / 2", "INDEX(Sizes.Long; 2)"],
        ["arm / 2", "INDEX(Lengths.Long; 2)"],
        ["arm / 2", "INDEX(Lengths.Far; 2)"],
    ];
    for (i, rename) in renames.into_iter().enumerate() {
        run(&mut doc, rename);
        assert_eq!(doc.undo_depth(), depth + i + 1);
        assert_eq!(written(&doc, &drawing), after[i + 1]);
        check_lengths(&doc, &drawing, [15.0, 20.0]);
    }

    // Both changed under their new names: the sketch has the new sizes.
    set_parameter(&mut doc, "arm", "50 mm");
    set_table(&mut doc, "Lengths", "Far", [12.0, 26.0]);
    check_lengths(&doc, &drawing, [25.0, 26.0]);
    doc.undo().unwrap();
    doc.undo().unwrap();

    // Undo brings the old names back, one rename at a time.
    for wanted in after.iter().rev().skip(1) {
        doc.undo().unwrap();
        assert_eq!(written(&doc, &drawing), *wanted);
        check_lengths(&doc, &drawing, [15.0, 20.0]);
    }

    // A rename of what it does not read leaves the drawing as it was.
    add_parameter(&mut doc, "other", "1 mm");
    set_table(&mut doc, "Others", "Long", [1.0, 2.0]);
    let before = doc.drawings()[0].clone();
    run(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "other", "new_name": "another"}),
    );
    run(
        &mut doc,
        json!({"cmd": "rename_table", "name": "Others", "new_name": "Rest"}),
    );
    assert!(SharedDrawing::ptr_eq(&doc.drawings()[0], &before));
}
