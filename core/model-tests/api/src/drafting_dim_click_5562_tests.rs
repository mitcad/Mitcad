// SPDX-License-Identifier: MIT
//! A Linear or Aligned dimension by clicking the line itself (mitcad#5562):
//! the first extension line origin's step takes an object too (its
//! prompt's `types` at a `point` step); `drafting_snap` names the `object`
//! a click away from a snap point takes, the command line takes it as a
//! `pick` at that step and asks for the dimension line's place at once,
//! and `drafting_preview` with the object as `handle` names what a click
//! picks (`picked`, a polyline's side alone in `picked_draw`).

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

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn input(doc: &mut Document<MockKernel>, input: Value) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": input}),
    )
}

fn typed(doc: &mut Document<MockKernel>, text: &str) -> Value {
    input(doc, json!({"input": "text", "text": text}))
}

fn snap_at(doc: &Document<MockKernel>, at: [f64; 2]) -> Value {
    query(
        doc,
        json!({"query": "drafting_snap", "drawing": "D1", "at": at, "aperture": 1.0}),
    )
}

/// A design with one drawing, D1, whose model space has a rectangle from
/// 0,0 to 40,20 drawn by the command line's Rectangle; its handle.
fn rectangle(doc: &mut Document<MockKernel>) -> Value {
    command(doc, json!({"cmd": "add_drawing", "size": "A3"}));
    typed(doc, "rec");
    typed(doc, "0,0");
    let r = typed(doc, "40,20");
    assert_eq!(r["ended"], "finished", "{r}");
    let r = query(
        doc,
        json!({"query": "drafting_pick", "drawing": "D1", "at": [20, 0], "tolerance": 0.5}),
    );
    assert_eq!(r["entity"]["type"], "LWPOLYLINE", "{r}");
    r["entity"]["handle"].clone()
}

#[test]
fn a_rectangles_side_clicked_makes_a_linear_dimension_of_it() {
    let mut doc = Document::new(MockKernel::default());
    let rect = rectangle(&mut doc);

    // Without a command no step takes an object: no object named.
    let r = snap_at(&doc, [40.0, 7.0]);
    assert!(r.get("object").is_none(), "{r}");

    let r = typed(&mut doc, "dli");
    assert_eq!(r["command"], "dim_linear", "{r}");
    assert_eq!(r["prompt"]["ask"], "point", "{r}");
    assert_eq!(
        r["prompt"]["prompt"], "First extension line origin or pick an object",
        "{r}"
    );
    assert_eq!(
        r["prompt"]["types"],
        json!(["LINE", "ARC", "LWPOLYLINE"]),
        "{r}"
    );

    // The side's middle part: the object, at the pointer, no snap.
    let r = snap_at(&doc, [40.0, 7.0]);
    assert_eq!(r["object"], rect, "{r}");
    assert_eq!(r["point"], json!([40.0, 7.0]), "{r}");
    assert!(r.get("snap").is_none(), "{r}");
    // Its corner: the endpoint snap, no object.
    let r = snap_at(&doc, [40.0, 0.3]);
    assert_eq!(r["snap"], "endpoint", "{r}");
    assert!(r.get("object").is_none(), "{r}");
    // Asked again: the same, nothing of the design changed.
    let revision = doc.revision();
    let r = snap_at(&doc, [40.0, 7.0]);
    assert_eq!(doc.revision(), revision, "the snap changes nothing");
    assert_eq!(r["object"], rect, "{r}");

    // The preview with the object under the pointer: the side picked,
    // drawn alone; nothing added before the dimension line's place.
    let r = query(
        &doc,
        json!({"query": "drafting_preview", "drawing": "D1", "at": [40, 7],
               "handle": rect, "window": [[-100, -100], [100, 100]], "pixel": 0.1}),
    );
    assert_eq!(r["previewed"], true, "{r}");
    assert!(r["added"].as_array().unwrap().is_empty(), "{r}");
    assert_eq!(r["picked"], rect, "{r}");
    let lines = r["picked_draw"]["lines"]
        .as_array()
        .expect("the side drawn");
    let xs: Vec<f64> = lines
        .iter()
        .flat_map(|l| {
            l.as_array()
                .unwrap()
                .chunks(2)
                .map(|p| p[0].as_f64().unwrap())
        })
        .collect();
    assert!(
        !xs.is_empty() && xs.iter().all(|x| (x - 40.0).abs() < 1e-9),
        "the right side alone: {r}"
    );
    // Without the object: nothing picked.
    let r = query(
        &doc,
        json!({"query": "drafting_preview", "drawing": "D1", "at": [40, 7],
               "window": [[-100, -100], [100, 100]], "pixel": 0.1}),
    );
    assert!(r.get("picked").is_none(), "{r}");

    // The click: the side taken, its place asked at once.
    let r = input(
        &mut doc,
        json!({"input": "pick", "handle": rect, "at": [40, 7]}),
    );
    assert!(r.get("message").is_none_or(Value::is_null), "{r}");
    assert_eq!(r["prompt"]["prompt"], "Dimension line location", "{r}");
    let r = typed(&mut doc, "50,10");
    assert_eq!(r["ended"], "finished", "{r}");
    let r = query(
        &doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-100, -100], [100, 100]], "types": ["DIMENSION"]}),
    );
    let dims = r["entities"].as_array().unwrap();
    assert_eq!(dims.len(), 1, "{r}");
    assert_eq!(dims[0]["measurement"], 20.0, "{r}");
    assert_eq!(dims[0]["links"][0]["entity"], rect, "{r}");
    assert_eq!(dims[0]["links"][1]["entity"], rect, "{r}");

    // A point clicked at that step stays a point.
    typed(&mut doc, "dal");
    let r = input(&mut doc, json!({"input": "point", "at": [0, 0]}));
    assert_eq!(r["prompt"]["prompt"], "Second extension line origin", "{r}");
}

#[test]
fn no_object_with_the_object_snaps_off_or_an_override_typed() {
    let mut doc = Document::new(MockKernel::default());
    rectangle(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "drafting_snap_settings", "drawing": "D1", "object_snaps": false}),
    );
    typed(&mut doc, "dli");
    let r = snap_at(&doc, [40.0, 7.0]);
    assert!(r.get("object").is_none(), "{r}");
    input(&mut doc, json!({"input": "cancel"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_snap_settings", "drawing": "D1", "object_snaps": true}),
    );
    typed(&mut doc, "dli");
    let r = snap_at(&doc, [40.0, 7.0]);
    assert!(r.get("object").is_some(), "{r}");
    // An override typed for the next point: the point it snaps to.
    let r = typed(&mut doc, "END");
    assert_eq!(r["prompt"]["snap"], "endpoint", "{r}");
    let r = snap_at(&doc, [40.0, 7.0]);
    assert!(r.get("object").is_none(), "{r}");
}
