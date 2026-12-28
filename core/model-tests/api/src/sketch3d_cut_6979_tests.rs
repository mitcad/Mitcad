// SPDX-License-Identifier: MIT
//! Trim, Extend, Break and Offset of a 3D sketch's curves through the JSON
//! api (`sketch3d.trim`, `.extend`, `.break`, `.offset`, mitcad#6979), with
//! the mock kernel: a spline trimmed where a line crosses it keeps its id
//! and a Loft through it stays good; a rail extended to a construction
//! plane follows it; a break keeps every piece, and the Pipe and Boundary
//! Surface that used the curve take them; an offset in the chain's plane,
//! and its refusal in no one plane; previews and refusals change nothing;
//! each edit a single undo step.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const TOL: f64 = 1e-5;

type Doc = Document<MockKernel>;

fn command(doc: &mut Doc, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn rejected(doc: &mut Doc, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|r| panic!("{command} must fail, got {r}"))
        .unwrap_err()
        .to_string()
}

fn query(doc: &Doc, query: Value) -> Value {
    serde_json::from_str(
        &doc.query(&query.to_string())
            .unwrap_or_else(|e| panic!("{query}: {e}")),
    )
    .unwrap()
}

fn sketch(doc: &Doc, uid: &str) -> Value {
    query(doc, json!({"query": "sketch3d", "uid": uid}))
}

/// A feature's definition, as the commands take it.
fn definition(doc: &Doc, uid: &str) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))["def"].clone()
}

fn assert_ok(doc: &Doc, uid: &str) {
    let feature = query(doc, json!({"query": "feature", "uid": uid}));
    assert_eq!(feature["status"], json!("ok"), "{feature}");
}

fn add(doc: &mut Doc, def: Value) -> String {
    let made = command(doc, json!({"cmd": "add_feature", "def": def}));
    let uid = made["uid"].as_str().unwrap().to_owned();
    assert_ok(doc, &uid);
    uid
}

fn made(result: &Value) -> String {
    result["made"][0].as_str().unwrap().to_owned()
}

fn line(doc: &mut Doc, uid: &str, start: Value, end: Value) -> String {
    made(&command(
        doc,
        json!({"cmd": "sketch3d.add_line", "sketch": uid, "start": start, "end": end}),
    ))
}

fn curve(doc: &Doc, uid: &str, id: &str) -> Value {
    sketch(doc, uid)["curves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == json!(id))
        .unwrap_or_else(|| panic!("no {id}"))
        .clone()
}

/// Where the sketch's point `id` is.
fn place(doc: &Doc, uid: &str, id: &Value) -> [f64; 3] {
    let sketch = sketch(doc, uid);
    let at = &sketch["points"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == *id)
        .unwrap_or_else(|| panic!("no {id}"))["at"];
    [0, 1, 2].map(|k| at[k].as_f64().unwrap())
}

/// A line's ends.
fn ends(doc: &Doc, uid: &str, id: &str) -> [[f64; 3]; 2] {
    let c = curve(doc, uid, id);
    ["start", "end"].map(|end| place(doc, uid, &c[end]))
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= TOL)
}

fn undo(doc: &Doc) -> Option<String> {
    doc.undo_label().map(str::to_owned)
}

#[test]
fn a_spline_trimmed_at_a_lines_crossing_keeps_its_id_and_its_loft() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch3d.create"}));
    let base = line(&mut doc, "F1", json!([0, 0, 0]), json!([45, 5, 0]));
    let spline = made(&command(
        &mut doc,
        json!({"cmd": "sketch3d.add_spline", "sketch": "F1",
               "points": [[0, 0, 40], [15, 12, 44], [30, -6, 52], [45, 5, 60]]}),
    ));
    // Through the spline's third fit point, square to nothing.
    line(&mut doc, "F1", json!([30, -6, 42]), json!([30, -6, 62]));
    let loft = add(
        &mut doc,
        json!({"type": "loft", "surface": true, "operation": "new_body", "sections": [
            {"type": "curves", "sketch": "F1", "curves": [base]},
            {"type": "curves", "sketch": "F1", "curves": [spline]}]}),
    );
    let before = (sketch(&doc, "F1"), undo(&doc));

    let piece = command(
        &mut doc,
        json!({"cmd": "sketch3d.trim", "sketch": "F1", "curve": spline, "at": [44, 4, 59],
               "preview": true}),
    );
    let path = piece["paths"][0].as_array().unwrap();
    let end = |p: &Value| [0, 1, 2].map(|k| p[k].as_f64().unwrap());
    let (from, to) = (end(&path[0]), end(path.last().unwrap()));
    assert!(
        near(from, [30.0, -6.0, 52.0]) && near(to, [45.0, 5.0, 60.0]),
        "{from:?} {to:?}"
    );
    assert_eq!((sketch(&doc, "F1"), undo(&doc)), before);

    let trimmed = command(
        &mut doc,
        json!({"cmd": "sketch3d.trim", "sketch": "F1", "curve": spline, "at": [44, 4, 59]}),
    );
    assert_eq!(trimmed["trimmed"][0]["pieces"], json!([spline]));
    assert_eq!(undo(&doc).as_deref(), Some("Trim in 3DSketch1"));
    assert_ok(&doc, "F1");
    assert_ok(&doc, &loft);
    assert_eq!(
        definition(&doc, &loft)["sections"][1]["curves"],
        json!([spline])
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!((sketch(&doc, "F1"), undo(&doc)), before);
}

#[test]
fn a_rail_extended_to_a_construction_plane_follows_it() {
    let mut doc = Document::new(MockKernel::default());
    let plane = |distance: f64| {
        json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": distance}})
    };
    add(&mut doc, plane(30.0));
    command(&mut doc, json!({"cmd": "sketch3d.create"}));
    let rail = line(&mut doc, "F2", json!([0, 0, 0]), json!([5, 0, 20]));
    let other = line(&mut doc, "F2", json!([40, 0, 0]), json!([40, 0, 20]));
    let surface = add(
        &mut doc,
        json!({"type": "boundary_surface", "u": [
            {"sketch": "F2", "curves": [rail]}, {"sketch": "F2", "curves": [other]}]}),
    );
    let before = (sketch(&doc, "F2"), undo(&doc));
    let extend = json!({"cmd": "sketch3d.extend", "sketch": "F2", "curve": rail, "at": [5, 0, 20],
                        "to": {"construction": "F1"}});
    let mut preview = extend.clone();
    preview["preview"] = json!(true);
    let added = command(&mut doc, preview);
    assert_eq!(added["paths"].as_array().unwrap().len(), 1, "{added}");
    assert_eq!((sketch(&doc, "F2"), undo(&doc)), before);

    let extended = command(&mut doc, extend);
    assert_eq!(extended["extended"], json!(rail));
    assert_eq!(undo(&doc).as_deref(), Some("Extend in 3DSketch1"));
    let [start, end] = ends(&doc, "F2", &rail);
    assert!(
        near(start, [0.0; 3]) && near(end, [7.5, 0.0, 30.0]),
        "{start:?} {end:?}"
    );
    assert_ok(&doc, &surface);
    // The end lies on the plane and goes with it.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": plane(45.0)}),
    );
    let [_, end] = ends(&doc, "F2", &rail);
    assert!((end[2] - 45.0).abs() <= TOL, "{end:?}");
    assert_ok(&doc, "F2");
    assert_ok(&doc, &surface);
}

#[test]
fn a_break_keeps_every_piece_and_later_features_take_them() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch3d.create"}));
    let long = line(&mut doc, "F1", json!([0, 0, 7]), json!([40, 0, 7]));
    line(&mut doc, "F1", json!([10, -5, 7]), json!([10, 5, 7]));
    line(&mut doc, "F1", json!([30, 0, 0]), json!([30, 0, 14]));
    let other = line(&mut doc, "F1", json!([0, 30, 0]), json!([40, 30, 0]));
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"spatial_sketch": "F1", "curves": [long]},
               "size": 2, "operation": "new_body"}),
    );
    let surface = add(
        &mut doc,
        json!({"type": "boundary_surface", "u": [
            {"sketch": "F1", "curves": [long]}, {"sketch": "F1", "curves": [other]}]}),
    );
    let places = command(
        &mut doc,
        json!({"cmd": "sketch3d.break", "sketch": "F1", "curve": long, "at": [20, 0, 7],
               "preview": true}),
    );
    assert_eq!(places["places"].as_array().unwrap().len(), 2, "{places}");

    let broken = command(
        &mut doc,
        json!({"cmd": "sketch3d.break", "sketch": "F1", "curve": long, "at": [20, 0, 7]}),
    );
    assert_eq!(undo(&doc).as_deref(), Some("Break in 3DSketch1"));
    let pieces = broken["pieces"].as_array().unwrap();
    assert_eq!(pieces.len(), 3, "{broken}");
    assert_eq!(pieces[0], json!(long));
    for (piece, x) in pieces.iter().zip([[0.0, 10.0], [10.0, 30.0], [30.0, 40.0]]) {
        let [a, b] = ends(&doc, "F1", piece.as_str().unwrap());
        assert!(
            near(a, [x[0], 0.0, 7.0]) && near(b, [x[1], 0.0, 7.0]),
            "{piece}: {a:?} {b:?}"
        );
    }
    assert_ok(&doc, "F1");
    assert_ok(&doc, &pipe);
    assert_ok(&doc, &surface);
    assert_eq!(
        definition(&doc, &pipe)["path"]["curves"],
        broken["pieces"],
        "the pipe runs along every piece"
    );
    assert_eq!(
        definition(&doc, &surface)["u"][0]["curves"],
        broken["pieces"]
    );
    // One step takes the sketch and the features back.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(definition(&doc, &pipe)["path"]["curves"], json!([long]));
}

#[test]
fn a_chain_is_offset_in_its_plane_and_refused_in_none() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch3d.create"}));
    let a = line(&mut doc, "F1", json!([0, 0, 5]), json!([30, 0, 5]));
    let joint = curve(&doc, "F1", &a)["end"].clone();
    let b = line(&mut doc, "F1", joint, json!([30, 20, 5]));
    let corner = curve(&doc, "F1", &b)["end"].clone();
    let c = line(&mut doc, "F1", corner, json!([30, 20, 25]));

    // The side of the place given, whichever way the chain runs.
    let offset = command(
        &mut doc,
        json!({"cmd": "sketch3d.offset", "sketch": "F1", "curves": [a, b], "distance": 4,
               "toward": [10, 6, 5]}),
    );
    assert_eq!(undo(&doc).as_deref(), Some("Offset in 3DSketch1"));
    let copies = offset["made"].as_array().unwrap();
    assert_eq!(copies.len(), 2, "{offset}");
    let along = copies
        .iter()
        .map(|c| ends(&doc, "F1", c.as_str().unwrap()))
        .find(|[p, q]| (p[1] - q[1]).abs() <= TOL)
        .expect("the copy of the line along X");
    assert!(
        near(along[0], [0.0, 4.0, 5.0]) && near(along[1], [26.0, 4.0, 5.0]),
        "{along:?}"
    );

    let before = (sketch(&doc, "F1"), undo(&doc));
    let refused = rejected(
        &mut doc,
        json!({"cmd": "sketch3d.offset", "sketch": "F1", "curves": [a, b, c], "distance": 4}),
    );
    assert!(
        refused.contains("do not lie in one plane") && refused.contains("Offset Curve"),
        "{refused}"
    );
    // Nor is a curve the sketch does not have broken.
    rejected(
        &mut doc,
        json!({"cmd": "sketch3d.break", "sketch": "F1", "curve": "c99", "at": [0, 0, 0]}),
    );
    assert_eq!((sketch(&doc, "F1"), undo(&doc)), before);
}
