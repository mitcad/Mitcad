// SPDX-License-Identifier: MIT
//! Edit Polyline of 2D drafting (mitcad#5221): `drafting_edit_polyline`
//! as JSON, each edit one undo step (close, a vertex inserted and
//! widened, a spline fit and Decurve giving the frame back, a break, two
//! lines joined with a fuzz distance), its refusals in words, and the
//! command line's Edit Polyline through `drafting_command_line` (one undo
//! step, Edit vertex's mark).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .expect_err("refused")
        .to_string()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn line_input(doc: &mut Document<MockKernel>, input: Value) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": input}),
    )
}

fn typed(doc: &mut Document<MockKernel>, text: &str) -> Value {
    line_input(doc, json!({"input": "text", "text": text}))
}

/// The model space's entity of a handle.
fn entity(doc: &Document<MockKernel>, handle: &Value) -> Value {
    let all = query(
        doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-1000, -1000], [1000, 1000]], "crossing": true}),
    );
    all["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| &e["handle"] == handle)
        .cloned()
        .unwrap_or(Value::Null)
}

/// A polyline's vertices' points.
fn points(e: &Value) -> Vec<[f64; 2]> {
    e["vertices"]
        .as_array()
        .unwrap_or_else(|| panic!("no vertices: {e}"))
        .iter()
        .map(|v| [v["at"][0].as_f64().unwrap(), v["at"][1].as_f64().unwrap()])
        .collect()
}

fn same(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(p, q)| (p[0] - q[0]).abs() < 1e-9 && (p[1] - q[1]).abs() < 1e-9)
}

/// A drawing with an open polyline 0,0 10,0 10,10; its handle.
fn design() -> (Document<MockKernel>, Value) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LWPOLYLINE", "vertices": [{"at": [0, 0]}, {"at": [10, 0]}, {"at": [10, 10]}]}
        ]}),
    );
    let p = r["handles"][0].clone();
    (doc, p)
}

fn edit(doc: &mut Document<MockKernel>, fields: Value) -> Value {
    let mut c = json!({"cmd": "drafting_edit_polyline", "drawing": "D1"});
    for (k, v) in fields.as_object().unwrap() {
        c[k] = v.clone();
    }
    command(doc, c)
}

#[test]
fn each_edit_is_one_undo_step() {
    let (mut doc, p) = design();
    let r = edit(&mut doc, json!({"handles": [p], "operation": "close"}));
    assert_eq!(r["polylines"], json!([p]), "{r}");
    assert_eq!(r["drawing"], "D1");
    assert_eq!(entity(&doc, &p)["closed"], true);
    assert_eq!(
        undo_label(&doc),
        "Edit Polyline (Close) in the model space of Drawing1"
    );

    edit(
        &mut doc,
        json!({"handles": [p], "operation": "insert_vertex", "vertex": 0, "at": [5, -2]}),
    );
    assert!(same(
        &points(&entity(&doc, &p)),
        &[[0.0, 0.0], [5.0, -2.0], [10.0, 0.0], [10.0, 10.0]]
    ));
    edit(
        &mut doc,
        json!({"handles": [p], "operation": "vertex_width", "vertex": 1,
               "start_width": 1, "end_width": 2}),
    );
    let v = &entity(&doc, &p)["vertices"][1];
    assert_eq!(
        (v["start_width"].as_f64(), v["end_width"].as_f64()),
        (Some(1.0), Some(2.0))
    );

    // A quadratic spline fit, 4 points to a frame segment; kept as the
    // drawing's spline type and segments.
    edit(
        &mut doc,
        json!({"handles": [p], "operation": "spline", "spline_type": "quadratic", "segments": 4}),
    );
    let e = entity(&doc, &p);
    assert_eq!(e["curve"]["fit"], "quadratic", "{e}");
    assert_eq!(e["curve"]["frame"].as_array().unwrap().len(), 4);
    assert_eq!(points(&e).len(), 16, "4 points to each of 4 frame segments");
    // Decurve gives the frame back.
    edit(&mut doc, json!({"handles": [p], "operation": "decurve"}));
    let e = entity(&doc, &p);
    assert!(e.get("curve").is_none_or(Value::is_null), "{e}");
    assert!(same(
        &points(&e),
        &[[0.0, 0.0], [5.0, -2.0], [10.0, 0.0], [10.0, 10.0]]
    ));
    // Undo takes the decurve back alone.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(entity(&doc, &p)["curve"]["fit"], "quadratic");
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(entity(&doc, &p).get("curve").is_none_or(Value::is_null));

    // Break at the third vertex of the closed polyline from the first: the
    // rest open, from the third round to the first.
    let r = edit(
        &mut doc,
        json!({"handles": [p], "operation": "break", "vertex": 0, "to_vertex": 2}),
    );
    assert_eq!(r["polylines"], json!([p]), "{r}");
    let e = entity(&doc, &p);
    assert!(e.get("closed").is_none_or(|c| c == false), "{e}");
    assert!(same(&points(&e), &[[10.0, 0.0], [10.0, 10.0], [0.0, 0.0]]));
}

#[test]
fn lines_are_joined_with_a_fuzz_distance_and_refusals_say_why() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [10, 0]},
            {"type": "LINE", "start": [10.5, 0.5], "end": [10.5, 10]}
        ]}),
    );
    let (a, b) = (r["handles"][0].clone(), r["handles"][1].clone());
    let message = refused(
        &mut doc,
        json!({"cmd": "drafting_edit_polyline", "drawing": "D1", "handles": [a, b],
               "operation": "join", "fuzz": 0.5}),
    );
    assert!(message.contains("fuzz distance"), "{message}");
    let r = edit(
        &mut doc,
        json!({"handles": [a, b], "operation": "join", "fuzz": 1}),
    );
    assert_eq!(r["converted"], json!([a, b]), "{r}");
    assert_eq!(r["erased"], json!([b]));
    assert_eq!(r["polylines"], json!([a]));
    let e = entity(&doc, &a);
    assert_eq!(e["type"], "LWPOLYLINE");
    assert!(same(&points(&e), &[[0.0, 0.0], [10.5, 0.0], [10.5, 10.0]]));
    assert!(entity(&doc, &b).is_null());

    let message = refused(
        &mut doc,
        json!({"cmd": "drafting_edit_polyline", "drawing": "D1", "handles": [a],
               "operation": "move_vertex", "at": [1, 1]}),
    );
    assert!(
        message.contains("The operation needs a vertex."),
        "{message}"
    );
    let message = refused(
        &mut doc,
        json!({"cmd": "drafting_edit_polyline", "drawing": "D1", "handles": [a],
               "operation": "remove_vertex", "vertex": 9}),
    );
    assert!(message.contains("no such vertex"), "{message}");
    let message = refused(
        &mut doc,
        json!({"cmd": "drafting_edit_polyline", "drawing": "D1", "handles": [a],
               "operation": "width", "width": -1}),
    );
    assert!(message.contains("zero or more"), "{message}");
}

#[test]
fn the_command_line_edit_polyline_is_one_undo_step_and_marks_the_vertex() {
    let (mut doc, p) = design();
    let r = typed(&mut doc, "pe");
    assert_eq!(r["prompt"]["prompt"], "Select a polyline", "{r}");
    let r = line_input(
        &mut doc,
        json!({"input": "pick", "handle": p, "at": [5, 0]}),
    );
    assert_eq!(r["prompt"]["prompt"], "Enter an option", "{r}");
    typed(&mut doc, "c");
    let r = typed(&mut doc, "e");
    assert_eq!(r["prompt"]["mark"], json!([0.0, 0.0]), "{r}");
    let r = line_input(&mut doc, json!({"input": "enter"}));
    assert_eq!(r["prompt"]["mark"], json!([10.0, 0.0]), "{r}");
    typed(&mut doc, "i");
    typed(&mut doc, "15,5");
    typed(&mut doc, "x");
    let r = line_input(&mut doc, json!({"input": "enter"}));
    assert_eq!(r["ended"], "finished", "{r}");
    let e = entity(&doc, &p);
    assert_eq!(e["closed"], true);
    assert!(same(
        &points(&e),
        &[[0.0, 0.0], [10.0, 0.0], [15.0, 5.0], [10.0, 10.0]]
    ));
    let label = undo_label(&doc);
    assert!(
        label
            .as_str()
            .is_some_and(|l| l.starts_with("Edit Polyline")),
        "{label}"
    );
    // One undo step takes the whole command back.
    command(&mut doc, json!({"cmd": "undo"}));
    let e = entity(&doc, &p);
    assert!(e.get("closed").is_none_or(|c| c == false), "{e}");
    assert_eq!(points(&e).len(), 3);
}
