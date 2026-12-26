// SPDX-License-Identifier: MIT
//! A parameter, a table and a column that only the dimensions of a drawing
//! sketch read (mitcad#6734), with the mock kernel: each delete is refused
//! with the drawing in words and changes nothing, the `parameters` and
//! `parameter_uses` queries name the drawing too, and once the dimensions
//! have plain values each is deleted.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

const USER: &str = "a sketch dimension of the drawing Drawing1";

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// Why the command is refused; the design is as it was.
#[track_caller]
fn refused(doc: &mut Doc, command: Value) -> String {
    let before = doc.to_json();
    let error = match doc.command(&command.to_string()) {
        Ok(answer) => panic!("{command} was not refused: {answer}"),
        Err(e) => e.to_string(),
    };
    assert_eq!(doc.to_json(), before, "{command} changed the design");
    error
}

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// The table Sizes with these columns of lengths, two rows.
fn sizes(columns: &[&str]) -> Value {
    let named: Vec<Value> = columns
        .iter()
        .map(|name| json!({"name": name, "unit": "mm"}))
        .collect();
    json!({"cmd": "set_table", "name": "Sizes", "table": {
        "columns": named,
        "rows": [vec![12.0; columns.len()], vec![20.0; columns.len()]]}})
}

fn delete_parameter() -> Value {
    json!({"cmd": "delete_parameter", "name": "reach"})
}

fn delete_table() -> Value {
    json!({"cmd": "delete_table", "name": "Sizes"})
}

/// A drawing of the component with a front view and a sketch in it: a line
/// of its own for each of `lengths`, held to that length. The drawing.
fn draw(doc: &mut Doc, component: Option<&str>, lengths: &[&str]) -> String {
    let mut add = json!({"cmd": "add_drawing", "size": "A3"});
    if let Some(component) = component {
        add["component"] = json!(component);
    }
    run(doc, add);
    let drawing = doc.drawings().last().expect("a drawing").uid.to_string();
    run(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": drawing, "type": "base",
               "direction": "front", "at": [100, 120], "scale": "1:1"}),
    );
    run(
        doc,
        json!({"cmd": "add_drawing_sketch", "drawing": drawing, "view": 1}),
    );
    for (i, value) in lengths.iter().enumerate() {
        let y = 200.0 + 20.0 * i as f64;
        let made = edit(
            doc,
            &drawing,
            json!({"op": "line", "points": [[100.0, y], [110.0, y]]}),
        );
        let line = made["entities"].as_array().unwrap().last().unwrap().clone();
        edit(
            doc,
            &drawing,
            json!({"op": "dimension", "dimension": {"type": "length", "line": line},
                   "value": value}),
        );
    }
    drawing
}

fn edit(doc: &mut Doc, drawing: &str, edit: Value) -> Value {
    run(
        doc,
        json!({"cmd": "edit_drawing_sketch", "drawing": drawing, "view": 1, "sketch": 1,
               "edits": [edit]}),
    )
}

/// Gives the sketch's dimension number `i` the value `value`.
fn set_value(doc: &mut Doc, drawing: &str, i: usize, value: &str) {
    let sketch = query(
        doc,
        json!({"query": "drawing_sketch", "drawing": drawing, "view": 1, "sketch": 1}),
    );
    let id = sketch["dimensions"][i]["id"].clone();
    assert!(id.is_string(), "{sketch}");
    edit(
        doc,
        drawing,
        json!({"op": "set_value", "dimension": id, "value": value}),
    );
}

/// A design with the parameter reach and the table Sizes, columns Long and
/// Wide, and a box to draw.
fn design() -> Doc {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    doc.kernel().lists_geometry.set(true);
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "reach", "expression": "30 mm"}),
    );
    run(&mut doc, sizes(&["Long", "Wide"]));
    add_box(&mut doc);
    doc
}

fn add_box(doc: &mut Doc) {
    run(
        doc,
        json!({"cmd": "add_feature", "def": {
            "type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
            "length": 40, "width": 25, "height": 10, "operation": "new_body"}}),
    );
}

#[test]
fn what_only_a_drawing_sketch_reads_is_deleted_once_it_does_not() {
    let mut doc = design();
    // A decimal comma reads the parameter as a point does.
    let drawing = draw(&mut doc, None, &["reach / 2,5", "INDEX(Sizes.Long; 2)"]);

    assert_eq!(
        refused(&mut doc, delete_parameter()),
        format!("parameter reach is used by {USER}")
    );
    assert_eq!(
        refused(&mut doc, delete_table()),
        format!("table Sizes is used by {USER}")
    );
    assert_eq!(
        refused(&mut doc, sizes(&["Wide"])),
        format!("column Sizes.Long is used by {USER}")
    );

    // The Parameters window's delete button and Where Used say so too.
    let used_by = |doc: &Doc| {
        let listed = query(doc, json!({"query": "parameters"}));
        listed
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "reach")
            .unwrap_or_else(|| panic!("{listed}"))["used_by"]
            .clone()
    };
    assert_eq!(used_by(&doc), json!([USER]));
    let uses = query(&doc, json!({"query": "parameter_uses", "name": "reach"}));
    assert_eq!(uses["uses"].as_array().unwrap().len(), 1, "{uses}");
    assert_eq!(uses["uses"][0]["kind"], "other", "{uses}");
    assert_eq!(uses["uses"][0]["text"], USER, "{uses}");

    // The column it does not read goes.
    run(&mut doc, sizes(&["Long"]));
    run(&mut doc, sizes(&["Long", "Wide"]));

    // The dimensions with plain values: each goes.
    set_value(&mut doc, &drawing, 0, "15 mm");
    assert_eq!(used_by(&doc), Value::Null);
    run(&mut doc, delete_parameter());
    assert!(refused(&mut doc, delete_table()).ends_with(USER));
    set_value(&mut doc, &drawing, 1, "20 mm");
    run(&mut doc, sizes(&["Wide"]));
    run(&mut doc, delete_table());
}

#[test]
fn drawings_of_the_same_name_are_told_apart_by_their_component() {
    let mut doc = design();
    draw(&mut doc, None, &["reach", "INDEX(Sizes.Long; 2)"]);
    let (bracket, _) = doc
        .create_component(Some("Bracket"), Transform::IDENTITY, true)
        .unwrap();
    add_box(&mut doc);
    // Two dimensions of one drawing name it once.
    draw(
        &mut doc,
        Some(&bracket.to_string()),
        &["reach / 2", "reach + INDEX(Sizes.Long; 1)"],
    );
    let users = format!("{USER}, {USER} in Bracket");
    assert_eq!(
        refused(&mut doc, delete_parameter()),
        format!("parameter reach is used by {users}")
    );
    assert_eq!(
        refused(&mut doc, delete_table()),
        format!("table Sizes is used by {users}")
    );
    assert_eq!(
        refused(&mut doc, sizes(&["Wide"])),
        format!("column Sizes.Long is used by {users}")
    );
}
