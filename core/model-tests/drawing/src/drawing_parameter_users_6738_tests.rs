// SPDX-License-Identifier: MIT
//! A parameter that a drawing reads (mitcad#6738), with the mock kernel:
//! one only a dimensional constraint of the drawing's drafting reads is not
//! deleted, and the refusal, the Parameters window and Where Used name the
//! drawing; a feature's parameter that a drawing sketch's dimension and a
//! dimensional constraint read stays as a user parameter when the feature
//! goes; and a radius made a diameter leaves what the drawing reads as it
//! was.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

const USER: &str = "a dimensional constraint of the drawing Drawing1";

#[track_caller]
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

#[track_caller]
fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// The design's parameters as the Parameters window lists them.
fn parameters(doc: &Doc) -> Vec<Value> {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .clone()
}

#[track_caller]
fn parameter(doc: &Doc, name: &str) -> Value {
    let all = parameters(doc);
    all.iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("no parameter {name}: {all:?}"))
        .clone()
}

#[track_caller]
fn assert_near(found: &Value, wanted: f64) {
    let value = found
        .as_f64()
        .unwrap_or_else(|| panic!("no number: {found}"));
    assert!((value - wanted).abs() < 1e-6, "{value}, not {wanted}");
}

fn new_design() -> Doc {
    let doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    doc.kernel().lists_geometry.set(true);
    doc
}

/// A box as long as `length`; its id.
fn add_box(doc: &mut Doc, corner: f64, length: f64) -> Value {
    run(
        doc,
        json!({"cmd": "add_feature", "def": {
            "type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [corner, 0],
            "length": length, "width": 25, "height": 10, "operation": "new_body"}}),
    )["uid"]
        .clone()
}

/// A line in the drawing D1's drafting, as long as `expression`: the
/// line's handle.
fn constrained_line(doc: &mut Doc, y: f64, expression: &str) -> Value {
    let made = run(
        doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, y], "end": [10, y]}]}),
    );
    let line = made["handles"][0].clone();
    run(
        doc,
        json!({"cmd": "drafting_add_constraint", "drawing": "D1", "kind": "aligned",
               "refs": [{"entity": line}], "expression": expression}),
    );
    line
}

fn edit_constraint(doc: &mut Doc, constraint: &str, changes: Value) {
    let mut command = json!({"cmd": "drafting_edit_constraint", "drawing": "D1",
                             "constraint": constraint});
    for (key, value) in changes.as_object().unwrap() {
        command[key] = value.clone();
    }
    run(doc, command);
}

/// The length of the drafting's line `handle`.
#[track_caller]
fn line_length(doc: &Doc, handle: &Value) -> Value {
    let found = query(
        doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-1000, -1000], [1000, 1000]], "crossing": true}),
    );
    let line = found["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["handle"] == *handle)
        .unwrap_or_else(|| panic!("no {handle}: {found}"));
    let at = |end: &str, i: usize| line[end][i].as_f64().unwrap();
    json!((at("end", 0) - at("start", 0)).hypot(at("end", 1) - at("start", 1)))
}

/// A front view in the drawing D1 and a sketch in it, with a line held to
/// the length `value`.
fn draw_sketch(doc: &mut Doc, value: &str) {
    run(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "direction": "front", "at": [100, 120], "scale": "1:1"}),
    );
    run(
        doc,
        json!({"cmd": "add_drawing_sketch", "drawing": "D1", "view": 1}),
    );
    let made = edit_sketch(
        doc,
        json!({"op": "line", "points": [[100, 200], [110, 200]]}),
    );
    let line = made["entities"].as_array().unwrap().last().unwrap().clone();
    edit_sketch(
        doc,
        json!({"op": "dimension", "dimension": {"type": "length", "line": line},
               "value": value}),
    );
}

fn edit_sketch(doc: &mut Doc, edit: Value) -> Value {
    run(
        doc,
        json!({"cmd": "edit_drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1,
               "edits": [edit]}),
    )
}

/// The dimension of the drawing sketch: its value and the size it has.
fn sketch_dimension(doc: &Doc) -> Value {
    query(
        doc,
        json!({"query": "drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1}),
    )["dimensions"][0]
        .clone()
}

#[test]
fn a_parameter_only_a_dimensional_constraint_reads_is_deleted_once_it_does_not() {
    let mut doc = new_design();
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "reach", "expression": "30 mm"}),
    );
    run(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let line = constrained_line(&mut doc, 0.0, "reach / 2");
    constrained_line(&mut doc, 20.0, "25");
    assert_near(&line_length(&doc, &line), 15.0);

    let delete = json!({"cmd": "delete_parameter", "name": "reach"});
    assert_eq!(
        refused(&mut doc, delete.clone()),
        format!("parameter reach is used by {USER}")
    );
    // The Parameters window's delete button and Where Used say so too.
    assert_eq!(parameter(&doc, "reach")["used_by"], json!([USER]));
    let uses = query(&doc, json!({"query": "parameter_uses", "name": "reach"}));
    assert_eq!(uses["uses"].as_array().unwrap().len(), 1, "{uses}");
    assert_eq!(uses["uses"][0]["kind"], "other", "{uses}");
    assert_eq!(uses["uses"][0]["text"], USER, "{uses}");

    // The drawing's own constraint of that name is what its expressions
    // mean by it: the design's parameter is not used.
    edit_constraint(&mut doc, "d2", json!({"name": "reach"}));
    assert_eq!(parameter(&doc, "reach")["used_by"], Value::Null);
    run(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(parameter(&doc, "reach")["used_by"], json!([USER]));

    // With a plain value it goes, and the drawing keeps its size.
    edit_constraint(&mut doc, "d1", json!({"expression": "15"}));
    assert_eq!(parameter(&doc, "reach")["used_by"], Value::Null);
    run(&mut doc, delete);
    assert_eq!(parameters(&doc), Vec::<Value>::new());
    assert_near(&line_length(&doc, &line), 15.0);
}

#[test]
fn a_deleted_features_parameter_that_a_drawing_reads_stays() {
    let mut doc = new_design();
    add_box(&mut doc, 0.0, 40.0);
    let kept: Vec<Value> = parameters(&doc).iter().map(|p| p["name"].clone()).collect();
    let second = add_box(&mut doc, 100.0, 64.0);
    // The second box's length and width, each read in one place.
    let named = |doc: &mut Doc, value: f64, name: &str| {
        let found = parameters(doc)
            .into_iter()
            .find(|p| p["value"] == value && !kept.contains(&p["name"]))
            .unwrap_or_else(|| panic!("no parameter of {value}"));
        run(
            doc,
            json!({"cmd": "rename_parameter", "name": found["name"], "new_name": name}),
        );
    };
    named(&mut doc, 64.0, "span");
    named(&mut doc, 25.0, "depth");
    run(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    draw_sketch(&mut doc, "span / 2");
    let line = constrained_line(&mut doc, 0.0, "depth * 2");
    assert_near(&sketch_dimension(&doc)["measured"], 32.0);
    assert_near(&line_length(&doc, &line), 50.0);

    run(&mut doc, json!({"cmd": "delete_feature", "uid": second}));
    let left: Vec<Value> = parameters(&doc)
        .iter()
        .filter(|p| !kept.contains(&p["name"]))
        .map(|p| json!([p["name"], p["kind"]]))
        .collect();
    // The height, which nothing reads, went with the box.
    assert_eq!(json!(left), json!([["span", "user"], ["depth", "user"]]));
    assert_eq!(sketch_dimension(&doc)["value"], "span / 2");
    assert_near(&sketch_dimension(&doc)["measured"], 32.0);
    assert_near(&line_length(&doc, &line), 50.0);

    // They still drive the drawing.
    for (name, value) in [("span", "80 mm"), ("depth", "30 mm")] {
        run(
            &mut doc,
            json!({"cmd": "set_parameter", "name": name, "expression": value}),
        );
    }
    assert_near(&sketch_dimension(&doc)["measured"], 40.0);
    assert_near(&line_length(&doc, &line), 60.0);
}

#[test]
fn a_radius_made_a_diameter_leaves_the_drawings_sizes() {
    // Read by the drawing sketch's dimension alone, and by a dimensional
    // constraint alone.
    for by_sketch in [true, false] {
        let mut doc = new_design();
        run(&mut doc, json!({"cmd": "sketch.create"}));
        let made = run(
            &mut doc,
            json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center",
                   "center": [0, 0], "radius": 10}),
        );
        let circle = made["entities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e.as_str().is_some_and(|id| id.starts_with('c')))
            .unwrap_or_else(|| panic!("no circle: {made}"))
            .clone();
        let made = run(
            &mut doc,
            json!({"cmd": "sketch.add_dimension", "sketch": "F1",
                   "dimension": {"type": "radius", "curve": circle}, "text": [14, 9],
                   "value": "10 mm"}),
        );
        let radius = made["dimensions"][0].clone();
        run(
            &mut doc,
            json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": radius,
                   "value": "bore = 10 mm"}),
        );
        add_box(&mut doc, 100.0, 40.0);
        run(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
        let line = if by_sketch {
            draw_sketch(&mut doc, "bore * 2");
            None
        } else {
            Some(constrained_line(&mut doc, 0.0, "bore * 2"))
        };
        let size = |doc: &Doc| match &line {
            Some(line) => line_length(doc, line),
            None => sketch_dimension(doc)["measured"].clone(),
        };
        assert_near(&size(&doc), 20.0);

        // The sketch's dimension reads 20 mm now, the parameter still 10.
        let switch = |doc: &mut Doc, diameter: bool| {
            run(
                doc,
                json!({"cmd": "sketch.set_diameter", "sketch": "F1", "dimension": radius,
                       "diameter": diameter}),
            );
        };
        let value = |doc: &Doc| {
            let sketch = query(doc, json!({"query": "sketch", "uid": "F1"}));
            sketch["dimensions"][0]["measured"].clone()
        };
        switch(&mut doc, true);
        assert_near(&value(&doc), 20.0);
        assert_near(&parameter(&doc, "bore")["value"], 10.0);
        assert_near(&size(&doc), 20.0);

        // The circle made larger: the drawing follows at its own scale.
        run(
            &mut doc,
            json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": radius,
                   "value": "24 mm"}),
        );
        assert_near(&parameter(&doc, "bore")["value"], 12.0);
        assert_near(&size(&doc), 24.0);

        // And a radius again.
        switch(&mut doc, false);
        assert_near(&value(&doc), 12.0);
        assert_near(&parameter(&doc, "bore")["value"], 12.0);
        assert_near(&size(&doc), 24.0);
    }
}
