// SPDX-License-Identifier: MIT
//! The modify commands of the geometry group through
//! `drafting_command_line` (mitcad#4742): Offset, Trim and Fillet typed by
//! their aliases, objects picked with `{"input": "pick"}`, each command
//! one undo step; a polyline with an arc and widths offset and trimmed in
//! a sheet's paper space; the fillet radius kept in the drawing.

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

/// A design with one drawing, D1.
fn drawing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

/// Gives one input to the command line of D1 (`sheet`'s paper space for
/// a command started now); refused inputs fail the test.
fn give(doc: &mut Document<MockKernel>, sheet: Option<usize>, input: Value) -> Value {
    let mut c = json!({"cmd": "drafting_command_line", "drawing": "D1", "input": input});
    if let Some(si) = sheet {
        c["sheet"] = json!(si);
    }
    let r = command(doc, c);
    assert!(r.get("message").is_none(), "{input}: {r}");
    r
}

fn typed(doc: &mut Document<MockKernel>, sheet: Option<usize>, text: &str) -> Value {
    give(doc, sheet, json!({"input": "text", "text": text}))
}

fn pick(doc: &mut Document<MockKernel>, handle: &Value, at: [f64; 2]) -> Value {
    give(
        doc,
        None,
        json!({"input": "pick", "handle": handle, "at": at}),
    )
}

fn add(doc: &mut Document<MockKernel>, sheet: Option<usize>, entities: Value) -> Vec<Value> {
    let mut c = json!({"cmd": "drafting_add", "drawing": "D1", "entities": entities});
    if let Some(si) = sheet {
        c["sheet"] = json!(si);
    }
    command(doc, c)["handles"].as_array().unwrap().clone()
}

/// The entities of a space in draw order.
fn entities(doc: &Document<MockKernel>, sheet: Option<usize>) -> Vec<Value> {
    let mut q = json!({"query": "drafting_query", "drawing": "D1",
                       "window": [[-1000, -1000], [1000, 1000]]});
    if let Some(si) = sheet {
        q["sheet"] = json!(si);
    }
    query(doc, q)["entities"].as_array().unwrap().clone()
}

fn near(v: &Value, p: [f64; 2]) -> bool {
    let (x, y) = (v[0].as_f64().unwrap(), v[1].as_f64().unwrap());
    (x - p[0]).hypot(y - p[1]) < 1e-6
}

/// Offset, Trim and Fillet on lines of the model space, each one undo
/// step named after the command; the fillet radius kept in the drawing.
#[test]
fn offset_trim_and_fillet_are_one_undo_step_each() {
    let mut doc = drawing();
    let h = add(
        &mut doc,
        None,
        json!([
            {"type": "LINE", "start": [0, 0], "end": [100, 0]},
            {"type": "LINE", "start": [80, -20], "end": [80, 50]}
        ]),
    );

    let r = typed(&mut doc, None, "o");
    assert_eq!(r["command"], "offset", "{r}");
    typed(&mut doc, None, "10");
    let r = pick(&mut doc, &h[0], [50.0, 0.0]);
    assert_eq!(r["prompt"]["prompt"], "Side to offset to", "{r}");
    typed(&mut doc, None, "50,30");
    let r = give(&mut doc, None, json!({"input": "enter"}));
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(r["undo"], "Offset in the model space of Drawing1", "{r}");
    let all = entities(&doc, None);
    assert_eq!(all.len(), 3);
    assert!(near(&all[2]["start"], [0.0, 10.0]) && near(&all[2]["end"], [100.0, 10.0]));

    // Trim the first line's end beyond the vertical one; Enter for every
    // edge.
    typed(&mut doc, None, "tr");
    let r = give(&mut doc, None, json!({"input": "enter"}));
    assert_eq!(r["prompt"]["ask"], "entity", "{r}");
    pick(&mut doc, &h[0], [90.0, 0.0]);
    let r = give(&mut doc, None, json!({"input": "enter"}));
    assert_eq!(r["undo"], "Trim in the model space of Drawing1", "{r}");
    let first = &entities(&doc, None)[0];
    assert!(near(&first["end"], [80.0, 0.0]), "{first}");

    // Fillet the corner with a radius of 5.
    typed(&mut doc, None, "f");
    typed(&mut doc, None, "r");
    typed(&mut doc, None, "5");
    pick(&mut doc, &h[0], [40.0, 0.0]);
    let r = pick(&mut doc, &h[1], [80.0, 30.0]);
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(r["undo"], "Fillet in the model space of Drawing1", "{r}");
    let arcs: Vec<Value> = entities(&doc, None)
        .into_iter()
        .filter(|e| e["type"] == "ARC")
        .collect();
    assert_eq!(arcs.len(), 1);
    assert!(near(&arcs[0]["center"], [75.0, 5.0]), "{}", arcs[0]);
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(
        entities(&doc, None).iter().all(|e| e["type"] != "ARC"),
        "one undo takes the fillet back"
    );
}

/// A polyline with an arc and widths in a sheet's paper space: offset to
/// its outside keeps the arc and the widths; trimmed across, the piece
/// keeps them where it is cut.
#[test]
fn a_wide_polyline_with_an_arc_is_offset_and_trimmed_in_paper_space() {
    let mut doc = drawing();
    let h = add(
        &mut doc,
        Some(0),
        json!([
            {"type": "LWPOLYLINE", "vertices": [
                {"at": [100, 100], "start_width": 2, "end_width": 2},
                {"at": [140, 100], "bulge": 1},
                {"at": [140, 140]},
                {"at": [100, 140]}
            ]},
            {"type": "LINE", "start": [120, 80], "end": [120, 160]}
        ]),
    );
    let paper = |input: Value| json!({"cmd": "drafting_command_line", "drawing": "D1", "sheet": 0, "input": input});
    let run = |doc: &mut Document<MockKernel>, input: Value| {
        let r = command(doc, paper(input.clone()));
        assert!(r.get("message").is_none(), "{input}: {r}");
        r
    };
    run(&mut doc, json!({"input": "text", "text": "o"}));
    run(&mut doc, json!({"input": "text", "text": "5"}));
    run(
        &mut doc,
        json!({"input": "pick", "handle": h[0], "at": [110, 100]}),
    );
    run(&mut doc, json!({"input": "text", "text": "110,90"}));
    let r = run(&mut doc, json!({"input": "enter"}));
    assert_eq!(
        r["undo"], "Offset in the paper space of Sheet1 of Drawing1",
        "{r}"
    );
    let copy = entities(&doc, Some(0))
        .into_iter()
        .find(|e| e["type"] == "LWPOLYLINE" && e["handle"] != h[0])
        .expect("the offset copy");
    let v = copy["vertices"].as_array().unwrap();
    assert_eq!(v.len(), 4, "{copy}");
    assert!(near(&v[0]["at"], [100.0, 95.0]), "{copy}");
    assert_eq!(v[0]["start_width"], 2.0);
    assert!(
        (v[1]["bulge"].as_f64().unwrap() - 1.0).abs() < 1e-9,
        "{copy}"
    );

    run(&mut doc, json!({"input": "text", "text": "tr"}));
    run(&mut doc, json!({"input": "selection", "handles": [h[1]]}));
    run(
        &mut doc,
        json!({"input": "pick", "handle": h[0], "at": [110, 100]}),
    );
    run(&mut doc, json!({"input": "enter"}));
    let trimmed = entities(&doc, Some(0))
        .into_iter()
        .find(|e| e["handle"] == h[0])
        .unwrap();
    let v = trimmed["vertices"].as_array().unwrap();
    assert!(near(&v[0]["at"], [120.0, 100.0]), "{trimmed}");
    assert_eq!(v[0]["start_width"], 2.0);
    assert!((v[1]["bulge"].as_f64().unwrap() - 1.0).abs() < 1e-9);
}
