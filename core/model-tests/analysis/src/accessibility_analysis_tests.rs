// SPDX-License-Identifier: MIT
//! Accessibility Analysis kept in the document (mitcad#2638), with the mock
//! kernel: its definition with the defaults and `Accessibility<n>` names,
//! one shown at a time with the other analyses, undo and redo, refused
//! fields, the direction from an axis or a flip and the plane method's
//! plane, obstacles that are gone said in words, saved and read back, and
//! the `accessibility_analysis` query on two of the mock kernel's box
//! meshes side by side: the other block in the way of the face it faces,
//! out of the way when hidden or left out of the obstacles, a tool radius
//! wider than the gap between them, and the plane method. The geometry of
//! pockets and holes is tested on meshes of their own
//! (`core/model-leaves/src/accessibility_tests.rs`).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
const TOL: f64 = 1e-6;
/// The mock kernel's box sides, each a face of its own (its faces in turn:
/// -Z, +Z, -Y, +Y, -X, +X).
const MINUS_X: usize = 4;
const PLUS_X: usize = 5;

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

fn query_error(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn analyses(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "analyses"}))
        .as_array()
        .unwrap()
        .clone()
}

fn shown(doc: &Document<MockKernel>) -> Vec<bool> {
    analyses(doc)
        .iter()
        .map(|a| a["visible"].as_bool().unwrap())
        .collect()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn close(value: &Value, expected: f64) -> bool {
    value
        .as_f64()
        .is_some_and(|actual| (actual - expected).abs() <= TOL)
}

/// A 20 mm cube with its corner at `corner` on XY, a body of its own.
fn block(doc: &mut Document<MockKernel>, corner: [f64; 2]) {
    let sketch = command(doc, json!({"cmd": "sketch.create"}));
    let sketch = sketch["uid"].as_str().unwrap().to_owned();
    command(
        doc,
        json!([
            {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": corner,
             "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude",
              "profiles": [{"sketch": sketch, "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
}

/// Block A (F2.b0) at the origin and block B (F4.b0) 0.2 mm beside it
/// along +X.
fn blocks() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    block(&mut doc, [0.0, 0.0]);
    block(&mut doc, [20.2, 0.0]);
    let uids: Vec<String> = doc.bodies().iter().map(|b| b.uid.to_string()).collect();
    assert_eq!(uids, ["F2.b0", "F4.b0"]);
    doc
}

/// The class of face `index` of the answer's first body.
fn class(answer: &Value, index: usize) -> String {
    let faces = answer["bodies"][0]["faces"].as_array().expect("faces");
    let face = faces
        .iter()
        .find(|f| f["index"] == index)
        .unwrap_or_else(|| panic!("no face {index}: {answer}"));
    face["class"].as_str().unwrap().to_owned()
}

#[test]
fn an_accessibility_analysis_takes_the_defaults_and_its_names() {
    let mut doc = blocks();
    let added = command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "accessibility", "bodies": ["F2.b0"]}}),
    );
    assert_eq!(added["name"], "Accessibility1");
    assert_eq!(added["recomputed"], 0, "an analysis changes no geometry");
    assert_eq!(undo_label(&doc), "Add Accessibility1");
    let first = &analyses(&doc)[0];
    assert_eq!(first["type"], "accessibility");
    assert_eq!(first["visible"], true);
    assert_eq!(first["bodies"], json!(["F2.b0"]));
    // The defaults are left out of the file form.
    for field in [
        "method",
        "direction",
        "plane",
        "flip",
        "tool_radius",
        "obstacles",
    ] {
        assert!(first.get(field).is_none(), "{field}: {first}");
    }
    // Without a direction: the design's +Z.
    assert_eq!(first["approach"], json!({"direction": [0.0, 0.0, 1.0]}));
    assert!(first.get("error").is_none(), "{first}");

    // An axis flipped, a tool radius and obstacles; one shown at a time.
    let added = command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "accessibility", "bodies": ["F2.b0"],
               "direction": "x", "flip": true, "tool_radius": 1.5,
               "obstacles": [{"body": "F4.b0"}]}}),
    );
    assert_eq!(added["name"], "Accessibility2");
    let second = &analyses(&doc)[1];
    assert_eq!(second["approach"], json!({"direction": [-1.0, 0.0, 0.0]}));
    assert_eq!(second["tool_radius"], 1.5);
    assert_eq!(second["obstacles"], json!([{"body": "F4.b0"}]));
    assert_eq!(shown(&doc), [false, true]);
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "section", "plane": "xy"}}),
    );
    assert_eq!(shown(&doc), [false, false, true]);

    // The plane method: the plane's origin and normal at the marker.
    command(
        &mut doc,
        json!({"cmd": "edit_analysis", "name": "Accessibility1", "def": {"type": "accessibility",
               "bodies": ["F2.b0"], "method": "plane", "plane": "yz"}, "visible": true}),
    );
    assert_eq!(undo_label(&doc), "Edit Accessibility1");
    let edited = &analyses(&doc)[0];
    assert_eq!(edited["method"], "plane");
    assert_eq!(
        edited["approach"],
        json!({"plane": {"origin": [0.0, 0.0, 0.0], "normal": [1.0, 0.0, 0.0]}})
    );
    assert_eq!(shown(&doc), [true, false, false]);

    // Undo and redo the edit, rename and delete.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(analyses(&doc)[0].get("method").is_none());
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(analyses(&doc)[0]["method"], "plane");
    command(
        &mut doc,
        json!({"cmd": "rename_analysis", "name": "Accessibility1", "new_name": "Nozzle reach"}),
    );
    command(
        &mut doc,
        json!({"cmd": "delete_analysis", "name": "Accessibility2"}),
    );
    let names: Vec<Value> = analyses(&doc).iter().map(|a| a["name"].clone()).collect();
    assert_eq!(names, ["Nozzle reach", "Section1"]);
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    let names: Vec<Value> = analyses(&doc).iter().map(|a| a["name"].clone()).collect();
    assert_eq!(names, ["Accessibility1", "Accessibility2", "Section1"]);
}

#[test]
fn an_accessibility_analysis_refuses_what_it_cannot_keep() {
    let mut doc = blocks();
    let add = |def: Value| json!({"cmd": "add_analysis", "def": def});
    let cases = [
        (
            json!({"type": "accessibility", "bodies": []}),
            "needs a body",
        ),
        (
            json!({"type": "accessibility", "bodies": ["F2.b0"], "tool_radius": -1}),
            "tool radius",
        ),
        (
            json!({"type": "accessibility", "bodies": ["F2.b0"], "method": "plane"}),
            "needs a plane",
        ),
        (
            json!({"type": "accessibility", "bodies": ["F2.b0"], "plane": "xy"}),
            "not a plane",
        ),
        (
            json!({"type": "accessibility", "bodies": ["F2.b0"], "method": "plane",
                   "plane": "xy", "flip": true}),
            "no flip",
        ),
        (
            json!({"type": "accessibility", "bodies": ["F2.b0"],
                   "obstacles": [{"body": "F4.b0", "face": "F4:end"}]}),
            "not a face",
        ),
        (
            json!({"type": "accessibility", "bodies": ["F9.b0"]}),
            "does not exist",
        ),
        (
            json!({"type": "accessibility", "bodies": ["F2.b0"],
                   "obstacles": [{"body": "F9.b0"}]}),
            "does not exist",
        ),
        (
            json!({"type": "accessibility", "bodies": ["F2.b0"], "direction": "origin"}),
            "neither a plane nor a line",
        ),
        (
            json!({"type": "accessibility", "bodies": ["F2.b0"], "radius": 1}),
            "radius",
        ),
    ];
    for (def, expected) in cases {
        let error = refused(&mut doc, add(def.clone()));
        assert!(error.contains(expected), "{def}: {error}");
    }
    assert!(analyses(&doc).is_empty());
}

#[test]
fn an_accessibility_analysis_is_saved_and_read_back() {
    let mut doc = blocks();
    let def = json!({"type": "accessibility", "bodies": ["F2.b0"], "direction": "y",
                     "tool_radius": 2, "obstacles": [{"body": "F4.b0"}, {"occurrence": ""}]});
    command(&mut doc, json!({"cmd": "add_analysis", "def": def}));
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["analyses"],
        json!([{"name": "Accessibility1", "type": "accessibility", "bodies": ["F2.b0"],
                "direction": "y", "tool_radius": 2.0,
                "obstacles": [{"body": "F4.b0"}, {"occurrence": ""}]}])
    );
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(analyses(&loaded), analyses(&doc));
    assert_eq!(
        analyses(&loaded)[0]["approach"],
        json!({"direction": [0.0, 1.0, 0.0]})
    );
    // Unknown fields are refused in files too.
    let unknown = saved.replace("\"tool_radius\": 2.0", "\"radius\": 2.0");
    assert_ne!(unknown, saved);
    let Err(error) = Document::from_json(&unknown, MockKernel::default()) else {
        panic!("an unknown field was read");
    };
    assert!(error.to_string().contains("analyses[0]"), "{error}");
}

#[test]
fn the_other_block_is_in_the_way_of_the_face_it_faces() {
    let mut doc = blocks();
    // Along +X, block B is 0.2 mm in front of A's +X side; the other sides
    // are square to the direction or turned away from it.
    let along = query(
        &doc,
        json!({"query": "accessibility_analysis", "bodies": ["F2.b0"], "direction": "x"}),
    );
    assert_eq!(along["direction"], json!([1.0, 0.0, 0.0]));
    assert_eq!(along["method"], "direction");
    assert_eq!(along["obstacles"], 1, "{along}");
    assert_eq!(class(&along, PLUS_X), "inaccessible");
    assert!(close(&along["accessible_area"], 0.0), "{along}");
    assert!(close(&along["inaccessible_area"], 2400.0), "{along}");
    assert!(close(&along["area"], 2400.0));
    let body = &along["bodies"][0];
    assert_eq!(body["body"], "F2.b0");
    assert_eq!(body["faces"].as_array().unwrap().len(), 6);
    assert_eq!(
        body["triangles"]["inaccessible"].as_array().unwrap().len(),
        12
    );

    // Left out of the obstacles, B is not in the way: the +X side is
    // accessible, a sixth of the area.
    let alone = query(
        &doc,
        json!({"query": "accessibility_analysis", "bodies": ["F2.b0"], "direction": "x",
               "obstacles": [], "triangles": false}),
    );
    assert_eq!(alone["obstacles"], 0);
    assert_eq!(class(&alone, PLUS_X), "accessible");
    assert!(close(&alone["accessible_area"], 400.0), "{alone}");
    assert!(close(&alone["accessible_share"], 1.0 / 6.0), "{alone}");
    assert!(close(&alone["reached_area"], 400.0), "{alone}");
    assert!(alone["bodies"][0].get("triangles").is_none());
    // Named as an obstacle, it is.
    let named = query(
        &doc,
        json!({"query": "accessibility_analysis", "bodies": ["F2.b0"], "direction": "x",
               "obstacles": [{"body": "F4.b0"}]}),
    );
    assert_eq!(class(&named, PLUS_X), "inaccessible");
    // Flipped: the -X side, with nothing in front of it.
    let flipped = query(
        &doc,
        json!({"query": "accessibility_analysis", "bodies": ["F2.b0"], "direction": "x",
               "flip": true}),
    );
    assert_eq!(flipped["direction"], json!([-1.0, 0.0, 0.0]));
    assert_eq!(class(&flipped, MINUS_X), "accessible");
    assert_eq!(class(&flipped, PLUS_X), "inaccessible");

    // Hidden, B is no obstacle of the shown bodies.
    command(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": "F4.b0", "visible": false}),
    );
    let hidden = query(
        &doc,
        json!({"query": "accessibility_analysis", "bodies": ["F2.b0"], "direction": "x"}),
    );
    assert_eq!(hidden["obstacles"], 0);
    assert_eq!(class(&hidden, PLUS_X), "accessible");
}

#[test]
fn a_tool_radius_wider_than_the_gap_does_not_reach_between_the_blocks() {
    let doc = blocks();
    // From above, a 0.5 mm ball touching A's +X side has its centre inside
    // B: not reached; the top is, and so is the -X side (the ball slides
    // along it).
    let ball = query(
        &doc,
        json!({"query": "accessibility_analysis", "bodies": ["F2.b0"], "tool_radius": 0.5}),
    );
    assert_eq!(ball["tool_radius"], 0.5);
    assert_eq!(class(&ball, 1), "accessible"); // +Z
    assert_eq!(class(&ball, MINUS_X), "accessible");
    assert_eq!(class(&ball, PLUS_X), "inaccessible");
    assert_eq!(class(&ball, 0), "inaccessible"); // -Z, turned away
    // A ray does not reach a side square to it.
    let ray = query(
        &doc,
        json!({"query": "accessibility_analysis", "bodies": ["F2.b0"]}),
    );
    assert_eq!(class(&ray, 1), "accessible");
    assert_eq!(class(&ray, MINUS_X), "inaccessible");
    // Without B, the ball reaches A's +X side too.
    let alone = query(
        &doc,
        json!({"query": "accessibility_analysis", "bodies": ["F2.b0"], "tool_radius": 0.5,
               "obstacles": []}),
    );
    assert_eq!(class(&alone, PLUS_X), "accessible");
}

#[test]
fn the_plane_method_reaches_each_face_towards_the_plane() {
    let doc = blocks();
    // The YZ plane through A's -X side: that side is on the plane; B's -X
    // side faces the plane with A in the way, unless A is left out.
    let on = query(
        &doc,
        json!({"query": "accessibility_analysis", "bodies": ["F2.b0"], "method": "plane",
               "plane": "yz"}),
    );
    assert_eq!(on["method"], "plane");
    assert_eq!(on["plane"]["normal"], json!([1.0, 0.0, 0.0]));
    assert_eq!(class(&on, MINUS_X), "accessible");
    assert_eq!(class(&on, PLUS_X), "inaccessible"); // turned away from it
    let blocked = query(
        &doc,
        json!({"query": "accessibility_analysis", "bodies": ["F4.b0"], "method": "plane",
               "plane": "yz"}),
    );
    assert_eq!(class(&blocked, MINUS_X), "inaccessible");
    let open = query(
        &doc,
        json!({"query": "accessibility_analysis", "bodies": ["F4.b0"], "method": "plane",
               "plane": "yz", "obstacles": []}),
    );
    assert_eq!(class(&open, MINUS_X), "accessible");
}

#[test]
fn the_query_refuses_what_it_cannot_answer() {
    let doc = blocks();
    let error = query_error(
        &doc,
        json!({"query": "accessibility_analysis", "tool_radius": -2}),
    );
    assert!(error.contains("tool radius"), "{error}");
    let error = query_error(
        &doc,
        json!({"query": "accessibility_analysis", "deviation": 0}),
    );
    assert!(error.contains("deviation"), "{error}");
    let error = query_error(&doc, json!({"query": "accessibility_analysis", "angle": 1}));
    assert!(error.contains("angle"), "{error}");
    let error = query_error(
        &doc,
        json!({"query": "accessibility_analysis", "method": "plane"}),
    );
    assert!(error.contains("needs a plane"), "{error}");
    // A body or an obstacle that is gone is said in words.
    let gone = query(
        &doc,
        json!({"query": "accessibility_analysis", "bodies": ["F9.b0"]}),
    );
    assert!(
        gone["error"].as_str().unwrap().contains("does not exist"),
        "{gone}"
    );
    let gone = query(
        &doc,
        json!({"query": "accessibility_analysis", "obstacles": [{"occurrence": "O7"}]}),
    );
    assert!(gone["error"].is_string(), "{gone}");
}
