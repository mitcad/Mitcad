// SPDX-License-Identifier: MIT
//! The post gate (hole-making plan H8, docs/cam.md "The post gate"):
//! `cam_post` with `check` writes a milling program only when Simulate
//! finds no problem in it; with one it answers the problems and no text,
//! unless `write_anyway`, which lists them at the program's start. Without
//! `check`, written as before. On the mock
//! kernel's box (40 x 30 x 10), as `playback_tests.rs`.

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

/// A mill with a 10 mm (1) and a 6 mm (3) end mill; Facing 1 to -1 with
/// T1, Facing 2 to -2.5 with T3.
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
            {"cmd": "cam_setup_add", "setup": {"machine": "mill",
                "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 1}}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "facing"}, "tool": 1, "depths": {"bottom": -1}}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "facing"}, "tool": 3, "depths": {"bottom": -2.5}}},
        ]),
    );
    doc
}

fn ops(doc: &Document<MockKernel>) -> Vec<u64> {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].as_u64().unwrap())
        .collect()
}

#[test]
fn a_program_simulate_finds_a_problem_in_is_not_written() {
    // Facing 2 to -2.5 cuts 1.5 mm into the box's top.
    let doc = part();
    let posted = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "check": true}),
    );
    assert_eq!(posted["blocked"], json!(true), "{posted}");
    assert!(posted.get("text").is_none(), "{posted}");
    assert!(posted.get("record").is_none(), "{posted}");
    let checks = posted["checks"].as_array().unwrap();
    assert_eq!(checks.len(), 1, "{posted}");
    assert_eq!(checks[0]["kind"], json!("gouge"));
    assert_eq!(checks[0]["operation"], json!(ops(&doc)[1]));
    assert_eq!(
        posted["message"],
        json!("Not written: Simulate finds a problem in this program. Fix it, or write it anyway.")
    );
    // The same problem as Simulate's, on the same grid.
    let simulated = query(
        &doc,
        json!({"query": "cam_playback", "setup": 1, "max_nodes": 20000}),
    );
    let posted = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "check": true, "max_nodes": 20000}),
    );
    assert_eq!(posted["checks"], simulated["problems"]);
    // Not asked to check (scripts, older callers): written as before.
    let plain = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert!(
        plain.get("blocked").is_none() && plain.get("checks").is_none(),
        "{plain}"
    );
    assert!(
        !plain["text"]
            .as_str()
            .unwrap()
            .contains("safety checks failed")
    );
}

#[test]
fn written_anyway_the_program_lists_its_problems_at_its_start() {
    let doc = part();
    let posted = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "write_anyway": true}),
    );
    assert!(posted.get("blocked").is_none(), "{posted}");
    let text = posted["text"].as_str().unwrap();
    let message = posted["checks"][0]["message"].as_str().unwrap();
    assert!(
        message.starts_with("Facing 2: the tool cuts into the part"),
        "{message}"
    );
    let lines: Vec<&str> = text.lines().collect();
    let notice = lines
        .iter()
        .position(|l| l.contains("before cutting."))
        .unwrap();
    assert_eq!(
        lines[notice + 1],
        "(WARNING: written although these safety checks failed.)"
    );
    assert_eq!(
        lines[notice + 2],
        "(Find each in Simulate before running this program.)"
    );
    assert!(
        lines[notice + 3].starts_with("(- Facing 2: the tool cuts into the part"),
        "{text}"
    );
    // Recorded as any program written.
    assert!(posted.get("record").is_some());
}

#[test]
fn a_program_without_problems_is_written_as_before() {
    let mut doc = part();
    let id = ops(&doc);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id[1], "changes": {"depths": {"bottom": -1}}}),
    );
    let posted = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "check": true}),
    );
    assert!(posted.get("blocked").is_none(), "{posted}");
    assert!(posted.get("checks").is_none(), "{posted}");
    let text = posted["text"].as_str().unwrap();
    assert!(!text.contains("safety checks failed"), "{text}");
    // Writing anyway changes nothing then.
    let anyway = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "check": true, "write_anyway": true}),
    );
    assert_eq!(anyway["text"], posted["text"]);
    assert!(anyway.get("checks").is_none(), "{anyway}");
}

#[test]
fn some_operations_are_checked_as_they_are_posted() {
    // Facing 1 alone is clean; Facing 2 alone, after what Facing 1 leaves,
    // still cuts into the part.
    let doc = part();
    let id = ops(&doc);
    let first = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "check": true, "operations": [id[0]]}),
    );
    assert!(first.get("blocked").is_none(), "{first}");
    assert!(first["text"].as_str().is_some());
    let second = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "check": true, "operations": [id[1]]}),
    );
    assert_eq!(second["blocked"], json!(true), "{second}");
    assert_eq!(second["checks"][0]["kind"], json!("gouge"));
}

#[test]
fn a_feed_beyond_the_machine_holds_the_post_too() {
    let mut doc = part();
    let id = ops(&doc);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id[1], "changes": {"depths": {"bottom": -1}}}),
    );
    let mut machine = query(&doc, json!({"query": "cam_machines"}))["machines"][0].clone();
    machine["machine"]["max_feed"] = json!(900);
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": machine}),
    );
    let posted = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "check": true}),
    );
    assert_eq!(posted["blocked"], json!(true), "{posted}");
    assert_eq!(posted["checks"][0]["kind"], json!("feed"));
}
