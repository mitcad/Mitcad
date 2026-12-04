// SPDX-License-Identifier: MIT
//! The pick list of a drawing's annotation tools (mitcad#3190, GitHub
//! mitcad/Mitcad#1099) on the mock kernel: `drawing_pick` with `choices`
//! lists every distinct reference within the click's reach that the type
//! or want takes, the click's own pick first, so that an edge or a corner
//! of a body lying on another body's in the view can be chosen; picks of
//! one body the view sees as one (a corner where its edges end, a front
//! and a back edge seen on one another) are listed once, another body's
//! never merge with them; a lower choice makes its dimension.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn edge_names(doc: &Document<MockKernel>, body: &str) -> Vec<String> {
    let body: BodyUid = body.parse().unwrap();
    doc.kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect()
}

fn line(start: [f64; 3], end: [f64; 3]) -> CurveGeometry {
    CurveGeometry::Line { start, end }
}

/// Two bodies whose lines lie on one another in a front view, as the
/// report's: a block F2.b0 whose edges are 0 the front top edge (0, 0, 20)
/// to (40, 0, 20), 1 the front left upright (0, 0, 0) to (0, 0, 20) and 2
/// the back top edge (0, 30, 20) to (40, 30, 20), seen on the front one;
/// and a second body F4.b0 in front of it (nearer the eye, y -5) whose
/// edges are 0 a line along the block's top edge and 1 a line up from the
/// block's top left corner. A drawing with the front view at 1:1 (view 1:
/// the model's x and z). Returns the two bodies' edge names.
fn overlapping() -> (Document<MockKernel>, Vec<String>, Vec<String>) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [50, 0], "width": 20, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    let block = edge_names(&doc, "F2.b0");
    let other = edge_names(&doc, "F4.b0");
    assert!(block.len() >= 3, "{block:?}");
    assert!(other.len() >= 2, "{other:?}");
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        curves.insert(block[0].clone(), line([0.0, 0.0, 20.0], [40.0, 0.0, 20.0]));
        curves.insert(block[1].clone(), line([0.0, 0.0, 0.0], [0.0, 0.0, 20.0]));
        curves.insert(
            block[2].clone(),
            line([0.0, 30.0, 20.0], [40.0, 30.0, 20.0]),
        );
        curves.insert(
            other[0].clone(),
            line([0.0, -5.0, 20.0], [40.0, -5.0, 20.0]),
        );
        curves.insert(other[1].clone(), line([0.0, -5.0, 20.0], [0.0, -5.0, 30.0]));
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [200, 150], "scale": "1:1"}),
    );
    (doc, block, other)
}

/// Where a point of the front view (the model's x and z) is on the sheet.
fn on_front(doc: &Document<MockKernel>, x: f64, z: f64) -> [f64; 2] {
    let view = sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == 1)
        .cloned()
        .expect("the front view");
    let place = point(&view["place"]);
    [place[0] + x, place[1] + z]
}

fn held(doc: &Document<MockKernel>, at: [f64; 2], extra: Value) -> Value {
    let mut asked = json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "at": at,
                           "choices": true});
    if let (Some(asked), Some(extra)) = (asked.as_object_mut(), extra.as_object()) {
        asked.extend(extra.clone());
    }
    query(doc, asked)
}

fn choices(answer: &Value) -> Vec<Value> {
    answer["choices"]
        .as_array()
        .unwrap_or_else(|| panic!("no choices: {answer}"))
        .clone()
}

#[test]
fn a_held_press_lists_both_bodies_lines_and_a_lower_one_makes_the_dimension() {
    let (mut doc, block, _) = overlapping();
    // On the top line, where both bodies' edges lie: the click takes the
    // body nearer the eye; the list has that first, then the block's edge
    // (its back edge, seen on its front one, not again).
    let on_line = on_front(&doc, 20.0, 20.0);
    let answer = held(&doc, on_line, json!({}));
    assert_eq!(answer["pick"]["body"], "F4.b0", "{answer}");
    let listed = choices(&answer);
    assert_eq!(listed.len(), 2, "{answer}");
    assert_eq!(listed[0]["pick"], answer["pick"], "{answer}");
    assert_eq!(
        listed[1]["pick"],
        json!({"body": "F2.b0", "edge": block[0]}),
        "{answer}"
    );
    for choice in &listed {
        assert_eq!(choice["seen"], "line", "{choice}");
        assert_eq!(choice["view"], 1, "{choice}");
        // As the click's answer: its marks, whether it makes a dimension
        // alone (a straight edge does), and the body's name for the row.
        assert!(!choice["items"].as_array().unwrap().is_empty(), "{choice}");
        assert_eq!(choice["alone"], true, "{choice}");
        assert!(
            choice["name"].as_str().is_some_and(|n| !n.is_empty()),
            "{choice}"
        );
    }
    assert_ne!(listed[0]["name"], listed[1]["name"], "{answer}");
    // The lower choice is the block's edge: its dimension is the block's
    // length, kept on that edge.
    let above = on_front(&doc, 20.0, 35.0);
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "dimension",
               "picks": [listed[1]["pick"]], "at": above}),
    );
    let entry = sheet(&doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == added["annotation"])
        .cloned()
        .expect("the dimension");
    assert_eq!(entry["broken"], false, "{entry}");
    assert_eq!(entry["type"], "linear", "{entry}");
    assert!(
        entry["value"].as_f64().is_some_and(|v| near(v, 40.0)),
        "{entry}"
    );
    // Without `choices`, the answer is the click's alone.
    let click = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "at": on_line}),
    );
    assert!(click.get("choices").is_none(), "{click}");
    assert_eq!(click["pick"], answer["pick"], "{click}");
}

#[test]
fn a_held_press_on_a_shared_corner_lists_each_bodys_corner_once_and_its_edges() {
    let (doc, block, other) = overlapping();
    let corner = on_front(&doc, 0.0, 20.0);
    let answer = held(&doc, corner, json!({}));
    let listed = choices(&answer);
    // The click's corner (the body nearer the eye) first.
    assert_eq!(answer["seen"], "point", "{answer}");
    assert_eq!(listed[0]["pick"], answer["pick"], "{answer}");
    assert_eq!(listed[0]["pick"]["body"], "F4.b0", "{answer}");
    // One corner of each body, though three of the block's edges end there
    // and two of the other's; and the four edges through it.
    let corners: Vec<&Value> = listed.iter().filter(|c| c["seen"] == "point").collect();
    assert_eq!(corners.len(), 2, "{answer}");
    assert_eq!(corners[1]["pick"]["body"], "F2.b0", "{answer}");
    let lines: Vec<Value> = listed
        .iter()
        .filter(|c| c["seen"] == "line")
        .map(|c| c["pick"].clone())
        .collect();
    assert_eq!(lines.len(), 4, "{answer}");
    for edge in [
        json!({"body": "F2.b0", "edge": block[0]}),
        json!({"body": "F2.b0", "edge": block[1]}),
        json!({"body": "F4.b0", "edge": other[0]}),
        json!({"body": "F4.b0", "edge": other[1]}),
    ] {
        assert!(lines.contains(&edge), "{edge} not listed: {answer}");
    }
    assert_eq!(listed.len(), 6, "{answer}");
    // A corner alone makes no dimension: it says what comes next.
    assert_eq!(corners[1]["alone"], false, "{answer}");
    // What the want takes, only: straight edges for a line.
    let straight = held(&doc, corner, json!({"want": "line"}));
    let listed = choices(&straight);
    assert_eq!(listed.len(), 4, "{straight}");
    assert!(listed.iter().all(|c| c["seen"] == "line"), "{straight}");
    // Nothing a radius takes there: no pick, no list.
    let round = held(&doc, corner, json!({"type": "radius"}));
    assert!(round["pick"].is_null(), "{round}");
    assert!(round.get("choices").is_none(), "{round}");
}
