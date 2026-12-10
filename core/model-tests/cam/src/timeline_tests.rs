// SPDX-License-Identifier: MIT
//! `cam_timeline` (docs/cam.md "Simulation timeline"): a milling setup's
//! moves with their times, equal per operation to `cam_generate`'s
//! durations, the tool changes and spin-ups between the operations, a
//! selection of operations, and machine coordinates from the setup's work
//! zero machine position. On the mock kernel's box (40 x 30 x 10).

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
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A mill (rapids 6000 mm/min, 2 s spin-up, the controller's changer)
/// with a 10 mm (1) and a 6 mm (3) end mill; Facing 1 and 2 with T1,
/// Facing 3 with T3.
fn part() -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {
                "id": "mill",
                "machine": {"name": "Mill", "controller": "linuxcnc",
                    "travel": {"min": [0, 0, -300], "max": [600, 400, 0]},
                    "spindle": {"min_rpm": 100, "max_rpm": 10000, "spin_up_seconds": 2,
                                "nose_diameter": 60, "nose_length": 80},
                    "max_feed": 6000, "rapid_feed": 6000,
                    "tool_changer": {"kind": "controller"}},
                "tools": {"tools": [
                    {"number": 1, "name": "10 mm end mill", "shape": {"kind": "flat"}, "diameter": 10,
                     "flute_length": 25, "length": 40,
                     "cutting": {"spindle_rpm": 8000, "feed": 1000, "plunge_feed": 300}},
                    {"number": 3, "name": "6 mm end mill", "shape": {"kind": "flat"}, "diameter": 6,
                     "flute_length": 15, "length": 30,
                     "cutting": {"spindle_rpm": 9000, "feed": 800, "plunge_feed": 200}}
                ]}}},
            {"cmd": "cam_setup_add", "setup": {"machine": "mill"}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "facing"}, "tool": 1, "depths": {"bottom": -1}}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "facing"}, "tool": 1, "depths": {"bottom": -2}}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "facing"}, "tool": 3, "depths": {"bottom": -2.5}}},
        ]),
    );
    doc
}

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn each_operation_takes_its_generated_duration_and_the_total_adds_the_rest() {
    let mut doc = part();
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let t = query(&doc, json!({"query": "cam_timeline", "setup": 1}));
    let ops = t["operations"].as_array().unwrap();
    assert_eq!(ops.len(), 3, "{t}");
    let gen_ops = generated["setups"][0]["operations"]
        .as_array()
        .unwrap_or_else(|| panic!("{generated}"));
    for (timed, gen_op) in ops.iter().zip(gen_ops) {
        assert_eq!(timed["id"], gen_op["id"]);
        let minutes = gen_op["duration"].as_f64().unwrap();
        let seconds = timed["duration"].as_f64().unwrap();
        assert!(
            near(seconds, minutes * 60.0, 1e-5),
            "{} s vs {} min",
            seconds,
            minutes
        );
        assert_eq!(
            timed["moves"].as_array().unwrap().len() as u64,
            gen_op["moves"].as_u64().unwrap()
        );
    }
    // Every move: [start, duration, kind, feed, x, y, z], one after the other.
    let moves = ops[0]["moves"].as_array().unwrap();
    assert_eq!(moves[0][2], json!("rapid"));
    assert_eq!(moves[0][3], json!(6000.0));
    for w in moves.windows(2) {
        let end = w[0][0].as_f64().unwrap() + w[0][1].as_f64().unwrap();
        assert!(near(w[1][0].as_f64().unwrap(), end, 2e-6));
    }
    // T1's change and spin-up, then before T3 the retract, the change and
    // the spin-up; the retract at the end.
    let kinds: Vec<&str> = t["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "tool_change",
            "spin_up",
            "retract",
            "tool_change",
            "spin_up",
            "retract"
        ]
    );
    assert_eq!(t["events"][3]["tool"], json!(3));
    assert_eq!(t["events"][3]["previous"], json!(1));
    assert_eq!(t["events"][3]["change"], json!("controller"));
    assert_eq!(t["events"][1]["duration"], json!(2.0));
    assert_eq!(
        (t["tool_changes"].as_u64(), t["operator_stops"].as_u64()),
        (Some(2), Some(0))
    );
    // The total: the operations' links and moves and the events.
    let moves_time: f64 = ops
        .iter()
        .map(|o| o["link"].as_f64().unwrap() + o["duration"].as_f64().unwrap())
        .sum();
    let events_time: f64 = t["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["duration"].as_f64().unwrap())
        .sum();
    assert!(near(
        t["total"].as_f64().unwrap(),
        moves_time + events_time,
        1e-5
    ));
    // Facing 2 follows Facing 1 with the same tool: a link, no change.
    assert!(ops[1]["link"].as_f64().unwrap() > 0.0);
    // Per tool.
    assert_eq!(t["tools"][0]["number"], json!(1));
    assert_eq!(t["tools"][0]["operations"], json!(2));
    assert_eq!(t["tools"][1]["number"], json!(3));
    assert_eq!(t["work_offset"], json!("G54"));
    assert_eq!(t["machine_origin"], Value::Null);
}

#[test]
fn a_selection_and_the_work_zero_machine_position() {
    let mut doc = part();
    let setup = query(&doc, json!({"query": "cam_setups"}))["setups"][0].clone();
    let third = setup["operations"][2]["id"].clone();
    let t = query(
        &doc,
        json!({"query": "cam_timeline", "setup": 1, "operations": [third]}),
    );
    assert_eq!(t["operations"].as_array().unwrap().len(), 1);
    assert_eq!(t["operations"][0]["tool"]["number"], json!(3));
    assert_eq!(t["earlier_left_out"], json!(2));
    assert_eq!(t["tool_changes"], json!(1));
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"placement": [200, 100, -50]}}),
    );
    let t = query(&doc, json!({"query": "cam_timeline", "setup": 1}));
    assert_eq!(t["machine_origin"], json!([200.0, 100.0, -50.0]));
}
