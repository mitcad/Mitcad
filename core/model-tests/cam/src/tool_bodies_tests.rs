// SPDX-License-Identifier: MIT
//! `cam_tool_bodies` (simulation S4a): what the player draws for each
//! operation's tool. A milling tool: its outline, its holder of the
//! holder library above the stick-out, or without one the machine's
//! spindle nose. A turning tool: its insert and holder outlines from the
//! controlled point with the insert's thickness (the code's, else 4.76
//! mm). A grooving tool: none yet.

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

fn doc_with(machine: Value, ops: &[Value]) -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": machine},
            {"cmd": "cam_setup_add", "setup": {}},
        ]),
    );
    for op in ops {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": op}),
        );
    }
    doc
}

fn drill(tool: u32) -> Value {
    json!({"kind": {"type": "drill"}, "tool": tool, "depths": {"bottom": -2},
           "inputs": [{"kind": "point", "at": {"point": [20, 15, 10]}}]})
}

fn bodies(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "cam_tool_bodies", "setup": 1}))["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|op| op["body"].clone())
        .collect()
}

#[test]
fn a_milling_tool_has_its_outline_and_its_holder_or_the_spindle_nose() {
    let doc = doc_with(
        json!({"id": "mill", "machine": {
        "name": "BT40 mill", "controller": "linuxcnc",
        "travel": {"min": [0, 0, -400], "max": [800, 500, 0]},
        "spindle": {"min_rpm": 100, "max_rpm": 8000, "nose_diameter": 100, "nose_length": 80},
        "max_feed": 10000, "rapid_feed": 12000, "tool_changer": {"kind": "manual"}},
        "tools": {"tools": [
            {"number": 1, "name": "", "shape": {"kind": "drill", "point_angle": 118},
             "diameter": 8, "flute_length": 40, "length": 60, "holder": "BT40-APU13-110",
             "cutting": {"spindle_rpm": 1000, "feed": 100, "plunge_feed": 100}},
            {"number": 2, "name": "", "shape": {"kind": "drill", "point_angle": 118},
             "diameter": 6, "flute_length": 30, "length": 45, "holder": "Old chuck",
             "cutting": {"spindle_rpm": 1000, "feed": 100, "plunge_feed": 100}}
        ]}}),
        &[drill(1), drill(2)],
    );
    let b = bodies(&doc);
    assert_eq!(b[0]["kind"], json!("mill"));
    assert_eq!(b[0]["stick_out"], json!(60.0));
    assert_eq!(b[0]["profile"][0], json!([0.0, 0.0]));
    assert_eq!(b[0]["holder"]["name"], json!("BT40-APU13-110"));
    assert_eq!(b[0]["spindle"], Value::Null);
    assert_eq!(b[1]["holder"], Value::Null);
    assert_eq!(b[1]["spindle"], json!({"diameter": 100.0, "length": 80.0}));
}

#[test]
fn a_lathe_tool_has_its_insert_and_holder() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": {
            "id": "lathe",
            "machine": {
                "name": "Lathe", "controller": "fanuc_turning",
                "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
                "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
                "max_feed": 5000, "rapid_feed": 20000,
                "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50}
            },
            "tools": {"tools": [
                {"number": 1, "name": "Turning", "shape": {"kind": "turning", "nose_radius": 0.4},
                 "diameter": 20, "flute_length": 3, "length": 30},
                {"number": 3, "name": "Groove", "shape": {"kind": "grooving", "width": 3, "nose_radius": 0.2},
                 "diameter": 20, "flute_length": 5, "length": 30}
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "lathe", "tool": {
            "number": 2, "shape": {"kind": "turning"}, "diameter": 25, "flute_length": 3, "length": 30,
            "insert": {"insert": "CNMG 120608", "holder": "PCLNR 2525 M12"}}}),
    );
    let lathe =
        query(&doc, json!({"query": "cam_machines"}))["machines"][0]["tools"]["tools"].clone();
    let tool = |n: u64| {
        lathe
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["number"] == json!(n))
            .unwrap()
            .clone()
    };
    let body = |t: &Value| {
        let machine: mitcad_model::cam::engine::Machine = serde_json::from_value(
            query(&doc, json!({"query": "cam_machines"}))["machines"][0]["machine"].clone(),
        )
        .unwrap();
        let tool: mitcad_model::cam::CamTool = serde_json::from_value(t.clone()).unwrap();
        tool.body(&machine)
    };
    let plain = body(&tool(1));
    assert_eq!(plain["kind"], json!("turn"));
    assert_eq!(plain["inside"], json!(false));
    assert_eq!(plain["thickness"], json!(4.76));
    assert!(plain["outline"]["insert"].as_array().unwrap().len() >= 4);
    assert!(plain["outline"]["holder"].as_array().unwrap().len() >= 4);
    let coded = body(&tool(2));
    assert_eq!(coded["holder_size"], json!(25.0));
    assert_eq!(coded["thickness"], json!(6.35));
    // A grooving tool's from its own values.
    let groove = body(&tool(3));
    assert_eq!(groove["kind"], json!("turn"));
    assert_eq!(groove["inside"], json!(false));
    assert_eq!(groove["holder_size"], json!(20.0));
    assert!(groove["outline"]["insert"].as_array().unwrap().len() >= 4);
    assert!(groove["outline"]["holder"].as_array().unwrap().len() >= 4);
}
