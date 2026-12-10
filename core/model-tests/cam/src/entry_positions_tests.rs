// SPDX-License-Identifier: MIT
//! A Contour's Entry Positions, lead kinds and Lead-Out (LK5a): kept in the
//! operation, sent to the engine in the work plane, and old operations
//! read and written as before.

use serde_json::{Value, json};

use mitcad_model::Document;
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

/// A 40 x 30 block, a router with a 6 mm end mill, one setup and an
/// outside Contour of the block's profile with an arc lead.
fn part() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {
                "id": "router",
                "machine": {"name": "Bench router", "controller": "grbl",
                    "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
                    "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                                "nose_diameter": 50, "nose_length": 80},
                    "max_feed": 5000, "rapid_feed": 6000, "tool_changer": {"kind": "manual"}},
                "tools": {"tools": [
                    {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
                     "flute_length": 18, "length": 25,
                     "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}}]}}},
            {"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 1}}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "contour", "side": "outside"}, "tool": 1,
                "inputs": [{"kind": "region", "sketch": "F1", "region": R}],
                "depths": {"bottom": -11}, "lead": {"radius": 2}}},
        ]),
    );
    doc
}

/// The model point `p` in the work coordinates (XY).
fn work(doc: &Document<MockKernel>, p: [f64; 2]) -> [f64; 2] {
    let w = &query(doc, json!({"query": "cam_setups"}))["setups"][0]["work"];
    let o = &w["origin"];
    [p[0] - o[0].as_f64().unwrap(), p[1] - o[1].as_f64().unwrap()]
}

fn moves(doc: &mut Document<MockKernel>) -> Vec<Value> {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let op = &generated["setups"][0]["operations"][0];
    assert_eq!(op["state"], "up_to_date", "{generated}");
    query(doc, json!({"query": "cam_toolpaths", "setup": 1}))["operations"][0]["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .clone()
}

fn xy(m: &Value) -> [f64; 2] {
    [m["to"][0].as_f64().unwrap(), m["to"][1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6
}

/// Where the tool first goes down below the top: the lead in's start.
fn first_plunge(moves: &[Value]) -> [f64; 2] {
    xy(moves
        .iter()
        .find(|m| m["kind"] == "line" && m["to"][2].as_f64().unwrap() < -0.5)
        .unwrap())
}

fn edit(doc: &mut Document<MockKernel>, changes: Value) {
    command(
        doc,
        json!({"cmd": "cam_operation_edit", "operation": 2, "changes": changes}),
    );
}

#[test]
fn the_contour_starts_by_its_entry_position_with_the_lead_kind_asked() {
    let mut doc = part();
    let start = work(&doc, [20.0, -3.0]);
    let arcs_end_at_start = |moves: &[Value]| {
        moves
            .iter()
            .any(|m| m["kind"] == "arc" && near(xy(m), start))
    };
    assert!(!arcs_end_at_start(&moves(&mut doc)));
    // A point below the long side's middle: the arc lead ends there.
    edit(
        &mut doc,
        json!({"entry_positions": [{"kind": "point", "at": {"point": [20, -10, 0]}}]}),
    );
    assert!(arcs_end_at_start(&moves(&mut doc)));
    // A perpendicular lead in of 5, its own arc lead out.
    edit(
        &mut doc,
        json!({"lead": {"radius": 2, "linear": 5, "kind": "perpendicular"},
               "lead_out": {"radius": 2}}),
    );
    let m = moves(&mut doc);
    assert!(
        near(first_plunge(&m), work(&doc, [20.0, -8.0])),
        "{:?}",
        first_plunge(&m)
    );
    assert!(m.iter().any(|m| m["kind"] == "arc"), "the lead out's arc");
    // Kept in the operation as asked.
    let op = &query(&doc, json!({"query": "cam_setups"}))["setups"][0]["operations"][0];
    assert_eq!(op["lead"]["kind"], "perpendicular");
    assert_eq!(op["lead_out"], json!({"radius": 2.0}));
    assert_eq!(op["entry_positions"].as_array().unwrap().len(), 1);
    // Back to Same as Lead-In and no points: as before.
    edit(
        &mut doc,
        json!({"lead": {"radius": 2}, "lead_out": null, "entry_positions": []}),
    );
    let op = &query(&doc, json!({"query": "cam_setups"}))["setups"][0]["operations"][0];
    assert_eq!(op["lead"], json!({"radius": 2.0}));
    assert!(
        op.get("lead_out").is_none() && op.get("entry_positions").is_none(),
        "{op}"
    );
}

#[test]
fn an_entry_position_must_be_a_point() {
    let mut doc = part();
    edit(
        &mut doc,
        json!({"entry_positions": [{"kind": "region", "sketch": "F1", "region": R}]}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let op = &generated["setups"][0]["operations"][0];
    assert_eq!(op["state"], "failed");
    assert!(
        op["error"]
            .as_str()
            .unwrap()
            .contains("entry position is a point"),
        "{op}"
    );
}
