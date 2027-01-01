// SPDX-License-Identifier: MIT
//! MitCad's TwoTrees TTC6050 with its post (mitcad#8002) on the mock kernel:
//! copied from the built-in machines, saved, opened again and posted a tool
//! at a time with no post of the user's own; and the way back to the work
//! zero, which no operation has, checked against the fixtures and the
//! machine's travel.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const TTC: &str = "twotrees-ttc6050";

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

fn refused(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel
}

/// The setup's changes.
fn set(doc: &mut Document<MockKernel>, changes: Value) {
    command(
        doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": changes}),
    );
}

/// A 40 x 30 block 10 high (F1.b0) and a post 130 high off its corner
/// (F2.b0); the built-in machine with tools 10 and 1; a setup with its work
/// zero on the block's top corner; Facing 1 with tool 10, Facing 2 with
/// tool 1. With the operations' ids.
fn part() -> (Document<MockKernel>, Vec<Value>) {
    let mut doc = Document::new(kernel());
    let copied = command(
        &mut doc,
        json!({"cmd": "cam_machine_from_library", "library": "examples", "id": TTC}),
    );
    assert_eq!(copied["machine"], json!(TTC), "{copied}");
    for (number, diameter, rpm) in [(10, 10, 5090), (1, 6, 12000)] {
        command(
            &mut doc,
            json!({"cmd": "cam_tool_put", "machine": TTC, "tool": {
                "number": number, "shape": {"kind": "flat"}, "diameter": diameter,
                "flute_length": 15, "length": 40,
                "cutting": {"spindle_rpm": rpm, "feed": 1000, "plunge_feed": 300}}}),
        );
    }
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-30, -30],
             "length": 20, "width": 20, "height": 130, "operation": "new_body"}},
            {"cmd": "cam_setup_add", "setup": {"machine": TTC, "bodies": ["F1.b0"],
                "stock": {"kind": "around_bodies", "top": 1},
                "wcs": {"origin": {"kind": "point", "at": {"point": [0, 0, 10]}}}}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "facing"}, "tool": 10, "depths": {"bottom": 0}}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "facing"}, "tool": 1, "depths": {"bottom": 0}}},
        ]),
    );
    let ids = query(&doc, json!({"query": "cam_operations", "setup": 1}))["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].clone())
        .collect();
    (doc, ids)
}

#[test]
fn the_built_in_machine_posts_a_tool_at_a_time_after_a_save() {
    let (doc, ids) = part();
    let mut doc = Document::from_json(&doc.to_json(), kernel()).unwrap();
    // A document read from a file builds its bodies before it is used.
    doc.recompute();
    assert_eq!(
        refused(&doc, json!({"query": "cam_post", "setup": 1})),
        "TwoTrees TTC6050 GRBL_ESP32 cannot stop a program for a tool change by hand: post the \
         operations of each tool as a program of their own."
    );
    for (id, tool, rpm) in [(&ids[0], 10, 5090), (&ids[1], 1, 12000)] {
        let post = query(
            &doc,
            json!({"query": "cam_post", "setup": 1, "operations": [id]}),
        );
        assert_eq!(post["dialect"], json!("twotrees_ttc6050"));
        assert_eq!(post["label"], json!("TwoTrees TTC6050 GRBL_ESP32"));
        let g = post["text"].as_str().unwrap();
        assert!(g.contains("\nG17 G90\nG21\nG54\n"), "{g}");
        assert!(g.contains(&format!("\n(Tool {tool}: ")), "{g}");
        assert!(g.contains(&format!("\nM3 S{rpm}\n")), "{g}");
        assert!(g.ends_with("\nG0 X0 Y0\nM30\n"), "{g}");
        // The setup has no place on the machine: said, not held.
        let said = post["warnings"].as_array().unwrap();
        assert!(
            said.iter()
                .any(|w| w.as_str().unwrap().starts_with(
                    "The return to X0 Y0 was not checked against the machine's travel"
                )),
            "{said:?}"
        );
    }
}

#[test]
fn a_way_back_to_the_work_zero_that_is_not_clear_holds_the_program() {
    let (mut doc, ids) = part();
    let post = json!({"query": "cam_post", "setup": 1, "operations": [ids[0]]});
    // On the machine with room all round: nothing to say.
    set(&mut doc, json!({"placement": [100, 100, -60]}));
    let clear = query(&doc, post.clone());
    assert!(clear.get("warnings").is_none(), "{}", clear["warnings"]);
    // The work zero off the machine.
    set(&mut doc, json!({"placement": [-1, 100, -60]}));
    let why = refused(&doc, post.clone());
    assert!(
        why.starts_with("The return to X0 Y0: the tool goes beyond the machine's travel."),
        "{why}"
    );
    // The post beside the work zero is a fixture: the spindle meets it,
    // also when the program would be written anyway.
    set(
        &mut doc,
        json!({"placement": [100, 100, -60], "fixtures": ["F2.b0"]}),
    );
    let mut anyway = post.clone();
    anyway["check"] = json!(true);
    anyway["write_anyway"] = json!(true);
    for asked in [post.clone(), anyway] {
        let why = refused(&doc, asked);
        assert!(
            why.starts_with("The return to X0 Y0: ") && why.contains("runs into the fixture "),
            "{why}"
        );
    }
    // No place on the machine, and the way longer than the machine is.
    set(
        &mut doc,
        json!({"placement": null, "fixtures": [],
               "wcs": {"origin": {"kind": "point", "at": {"point": [-620, 0, 10]}}}}),
    );
    assert_eq!(
        refused(&doc, post),
        "The toolpaths and the return to X0 Y0 together are longer than the machine's travel: put \
         the work zero nearer to the toolpaths."
    );
}
