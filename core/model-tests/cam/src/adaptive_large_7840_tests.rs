// SPDX-License-Identifier: MIT
//! Areas too large for the load of an adaptive clearing to be measured
//! (mitcad#7840, GitHub #2078) on the mock kernel: a 200 x 200 block with
//! 3 mm of stock on top. 3D Roughing told nothing of it. Now each operation
//! that was not checked says so once, however many of its levels were not,
//! and 3D Roughing names 3D Adaptive Clearing as the way out; an operation
//! that was measured says nothing.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

#[test]
fn an_adaptive_clearing_not_measured_says_so_once() {
    let mut doc = Document::new(MockKernel::default());
    let tool = |number: u32, diameter: f64| {
        json!({"number": number, "name": format!("{diameter} mm flat end mill"),
               "shape": {"kind": "flat"}, "diameter": diameter, "flute_length": 12, "length": 17,
               "cutting": {"spindle_rpm": 10000, "feed": 1200, "plunge_feed": 300}})
    };
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 200, "height": 200},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [90, 90], "width": 20, "height": 20},
            {"cmd": "cam_machine_put", "machine": {
                "id": "m",
                "machine": {
                    "name": "M",
                    "controller": "grbl",
                    "travel": {"min": [-300, -300, -150], "max": [0, 0, 0]},
                    "spindle": {"min_rpm": 1000, "max_rpm": 13000, "spin_up_seconds": 3,
                                "nose_diameter": 19, "nose_length": 12},
                    "max_feed": 1200,
                    "rapid_feed": 1200
                },
                "tools": {"tools": [tool(1, 3.175), tool(2, 20.0)]}
            }},
            {"cmd": "cam_setup_add", "setup": {"machine": "m", "stock": {
                "kind": "around_bodies", "side": 0, "top": 3, "bottom": 0}}},
        ]),
    );
    let rough = |load: f64| json!({"type": "roughing_3d", "adaptive": true, "optimal_load": load});
    let flat = json!({"type": "adaptive", "optimal_load": 1.9});
    let area = |sketch: &str| json!([{"kind": "region", "sketch": sketch, "region": R}]);
    // (Two levels each.)
    let depths = json!({"top": 0, "bottom": -3, "step_down": 1.5});
    let helix = json!({"kind": "helix", "diameter": 1.6, "angle": "5 deg"});
    for (name, kind, tool, inputs) in [
        ("Rough, large", rough(1.9), 1, json!([])),
        ("Flat, large", flat.clone(), 1, area("F1")),
        ("Rough, measured", rough(8.0), 2, json!([])),
        ("Flat, measured", flat, 1, area("F3")),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "name": name, "kind": kind, "tool": tool, "inputs": inputs, "depths": depths,
                "entry": helix}}),
        );
    }
    let made = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let operations = made["setups"][0]["operations"].as_array().unwrap();
    assert_eq!(operations.len(), 4);
    for op in operations {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
        let name = op["name"].as_str().unwrap();
        let told: Vec<&str> = op["notes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|n| n.contains("too large for this tool's load to be measured"))
            .collect();
        assert_eq!(told.len(), usize::from(name.contains("large")), "{op}");
        for note in told {
            let way_out = note.contains("Use 3D Adaptive Clearing");
            assert_eq!(way_out, name.starts_with("Rough"), "{note}");
        }
    }
}
