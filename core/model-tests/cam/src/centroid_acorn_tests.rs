// SPDX-License-Identifier: MIT
//! Centroid's CNC12 control as a milling post (GitHub mitcad/Mitcad#1976 and
//! #2027) on the mock kernel: listed once, a setup posted in both units and
//! in another work offset, and Save as My Post's copy, which writes the same
//! program at the machine's Tool Change Height.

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

fn text(post: &Value) -> String {
    post["text"].as_str().unwrap().to_owned()
}

#[test]
fn a_setup_and_its_copy_of_the_post_write_the_same_cnc12_program() {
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
                "machine": {"name": "Mill", "controller": "centroid",
                    "travel": {"min": [0, 0, -300], "max": [600, 400, 0]},
                    "spindle": {"min_rpm": 100, "max_rpm": 24000, "spin_up_seconds": 2,
                                "nose_diameter": 60, "nose_length": 80},
                    "max_feed": 6000, "rapid_feed": 6000, "tool_change_z": -2,
                    "tool_changer": {"kind": "manual"}},
                "tools": {"tools": [
                    {"number": 1, "name": "10 mm end mill", "shape": {"kind": "flat"},
                     "diameter": 10, "flute_length": 25, "length": 40,
                     "cutting": {"spindle_rpm": 8000, "feed": 1000, "plunge_feed": 300}},
                    {"number": 3, "name": "6 mm end mill", "shape": {"kind": "flat"},
                     "diameter": 6, "flute_length": 15, "length": 30,
                     "cutting": {"spindle_rpm": 9000, "feed": 800, "plunge_feed": 200}}
                ]}}},
            {"cmd": "cam_setup_add", "setup": {"machine": "mill",
                "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 1}}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "facing"}, "tool": 1, "depths": {"bottom": -1}}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "facing"}, "tool": 3, "depths": {"bottom": -1}}},
        ]),
    );
    let listed = query(&doc, json!({"query": "cam_dialects"}));
    let entry = json!({"id": "centroid", "label": "Centroid CNC12 (Acorn)", "extension": "nc"});
    assert_eq!(
        listed["dialects"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| **d == entry)
            .count(),
        1,
        "{listed}"
    );

    let template = query(
        &doc,
        json!({"query": "cam_my_post_template", "dialect": "centroid", "name": "Shop CNC12"}),
    );
    assert_eq!(
        template["post"]["milling"]["first_retract"],
        json!(["G53 G0 Z{change_z}"])
    );
    let put = command(
        &mut doc,
        json!({"cmd": "cam_my_post_put", "id": template["id"], "post": template["post"]}),
    );
    for (work_offset, code) in [(1, "G54"), (4, "G57")] {
        command(
            &mut doc,
            json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"work_offset": work_offset}}),
        );
        for (units, g, up) in [
            ("millimetres", "G21", "G53 G0 Z-2"),
            ("inches", "G20", "G53 G0 Z-0.0787"),
        ] {
            let ask = |dialect: &Value| {
                let q =
                    json!({"query": "cam_post", "setup": 1, "units": units, "dialect": dialect});
                query(&doc, q)
            };
            let post = ask(&json!("centroid"));
            assert_eq!(post["label"], json!("Centroid CNC12 (Acorn)"));
            let program = text(&post);
            assert!(
                program.contains(&format!("\nG90 G94 G17 G40 G49 G80\n{g}\n{code}\n{up}\n")),
                "{program}"
            );
            assert!(
                program.contains(&format!("\nM5\n{up}\nT3 M6\nG43 H3\nS9000 M3\nG4 P2\n")),
                "{program}"
            );
            assert!(
                program.ends_with(&format!("\nM5\n{up}\nM30\n")),
                "{program}"
            );
            assert_eq!(text(&ask(&put["controller"])), program);
        }
    }
    // A pattern in G57 and G58: the copy of the post as the dialect; a post
    // without the setting, as those saved before it, refuses in words.
    let operations = query(&doc, json!({"query": "cam_operations", "setup": 1}));
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": [{
            "name": "Plates", "operations": [operations["operations"][1]["id"]],
            "kind": {"type": "linear", "count": 2}, "work_offsets": true}]}}),
    );
    let ask = |dialect: &Value| json!({"query": "cam_post", "setup": 1, "dialect": dialect});
    let program = text(&query(&doc, ask(&json!("centroid"))));
    assert!(program.contains("\nG58\n"), "{program}");
    assert_eq!(text(&query(&doc, ask(&put["controller"]))), program);
    let mut older = template["post"].clone();
    let milling = older["milling"].as_object_mut().unwrap();
    assert_eq!(milling.remove("work_offset_per_copy"), Some(json!(true)));
    let older = command(
        &mut doc,
        json!({"cmd": "cam_my_post_put", "id": "older", "post": older}),
    );
    let e = doc
        .query(&ask(&older["controller"]).to_string())
        .unwrap_err()
        .to_string();
    assert!(e.contains("turn off the work offset per copy"), "{e}");
}
