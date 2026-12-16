// SPDX-License-Identifier: MIT
//! Sort by Tool (PT3, `cam_setup_sort_by_tool`): the block of `machined()`
//! (Facing, Pocket, Contour with tool 1, Drill 1 with tool 2 at (20, 15))
//! and more holes with a second drill: operations grouped by tool, never
//! one ahead of an operation cutting where it cuts, nothing past manual
//! G-code or a suppressed operation, one undo step, and a pattern ordered
//! by tool.

use super::*;

fn names(doc: &Document<MockKernel>) -> Vec<String> {
    operations(doc)
        .iter()
        .map(|o| o["name"].as_str().unwrap().to_owned())
        .collect()
}

fn id_of(doc: &Document<MockKernel>, name: &str) -> u32 {
    operations(doc)
        .iter()
        .find(|o| o["name"] == json!(name))
        .and_then(|o| o["id"].as_u64())
        .unwrap_or_else(|| panic!("no operation {name}")) as u32
}

fn hole(name: &str, tool: u32, x: f64, y: f64) -> Value {
    json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
        "name": name, "kind": {"type": "drill"}, "tool": tool,
        "inputs": [{"kind": "point", "at": {"point": [x, y, 10]}}],
        "depths": {"bottom": -5}}})
}

/// `machined()` with a 3 mm drill (tool 3) and holes after Drill 1: Small
/// A (tool 3), then Big B (tool 2) at `b`.
fn holes(b: [f64; 2]) -> Document<MockKernel> {
    let mut doc = machined();
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
            "number": 3, "name": "3 mm drill", "shape": {"kind": "drill", "point_angle": 118},
            "diameter": 3, "flute_length": 12, "length": 25,
            "cutting": {"spindle_rpm": 10000, "feed": 300, "plunge_feed": 150}}}),
    );
    command(&mut doc, hole("Small A", 3, 5.0, 5.0));
    command(&mut doc, hole("Big B", 2, b[0], b[1]));
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"dialect": "linuxcnc"}}),
    );
    doc
}

fn sort(doc: &mut Document<MockKernel>) -> Value {
    command(doc, json!({"cmd": "cam_setup_sort_by_tool", "setup": 1}))
}

fn post_text(doc: &Document<MockKernel>) -> String {
    query(doc, json!({"query": "cam_post", "setup": 1}))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn holes_apart_group_by_tool_with_one_undo_step() {
    let mut doc = holes([35.0, 25.0]);
    let before = names(&doc);
    let changes_before = post_text(&doc).matches("M6").count();
    let result = sort(&mut doc);
    assert_eq!(result["changed"], json!(true), "{result}");
    assert_eq!(result["tool_changes_before"], json!(4));
    assert_eq!(result["tool_changes"], json!(3));
    assert_eq!(result["kept"], json!([]));
    // The run time before and after (A4), as the timeline gives it now.
    let after = result["seconds_after"].as_f64().unwrap();
    let seconds_before = result["seconds_before"].as_f64().unwrap();
    assert!(after > 0.0 && seconds_before > 0.0, "{result}");
    let total = query(&doc, json!({"query": "cam_timeline", "setup": 1}))["total"]
        .as_f64()
        .unwrap();
    assert!((total - after).abs() < 1e-2, "{total} vs {result}");
    assert_eq!(
        names(&doc),
        [
            "Facing 1",
            "Pocket 1",
            "Contour 1",
            "Drill 1",
            "Big B",
            "Small A"
        ]
    );
    // One tool change fewer in the program.
    assert_eq!(post_text(&doc).matches("M6").count() + 1, changes_before);
    // Sorted again: nothing to do, nothing changed.
    let again = sort(&mut doc);
    assert_eq!(again["changed"], json!(false));
    assert_eq!(again["tool_changes"], json!(3));
    // One undo step back to the order before.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(names(&doc), before);
}

#[test]
fn a_hole_where_another_tool_cut_stays_after_it_and_is_told() {
    // Big B on Small A's hole: it stays after it.
    let mut doc = holes([5.0, 5.0]);
    let before = names(&doc);
    let result = sort(&mut doc);
    assert_eq!(result["changed"], json!(false), "{result}");
    assert_eq!(names(&doc), before);
    assert_eq!(
        result["kept"],
        json!([{"operation": id_of(&doc, "Big B"), "after": id_of(&doc, "Small A"), "why": "cuts_there"}])
    );
}

#[test]
fn nothing_moves_past_manual_g_code_or_a_suppressed_operation() {
    let mut doc = holes([35.0, 25.0]);
    let small = id_of(&doc, "Small A");
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"manual_code": [
            {"name": "Clamp change", "after": small, "text": "M0 (move the clamp)"}]}}),
    );
    let before = names(&doc);
    let result = sort(&mut doc);
    assert_eq!(result["changed"], json!(false), "{result}");
    assert_eq!(names(&doc), before);
    assert_eq!(
        result["kept"],
        json!([{"operation": id_of(&doc, "Big B"), "after": small, "why": "manual_code"}])
    );
    // A suppressed operation between Small A and Big B in place of the
    // block: the same (its toolpath is not known).
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"manual_code": []}}),
    );
    command(&mut doc, hole("Spare", 3, 12.0, 25.0));
    let spare = id_of(&doc, "Spare");
    command(
        &mut doc,
        json!({"cmd": "cam_operation_move", "operation": spare, "index": 5}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": spare, "changes": {"suppressed": true}}),
    );
    let before = names(&doc);
    let result = sort(&mut doc);
    assert_eq!(result["changed"], json!(false), "{result}");
    assert_eq!(names(&doc), before);
    assert_eq!(
        result["kept"],
        json!([{"operation": id_of(&doc, "Big B"), "after": spare, "why": "suppressed"}])
    );
}

#[test]
fn a_pattern_ordered_by_tool_cuts_each_tool_on_every_copy_once() {
    let mut doc = holes([35.0, 25.0]);
    let members = json!([
        id_of(&doc, "Drill 1"),
        id_of(&doc, "Small A"),
        id_of(&doc, "Big B")
    ]);
    let set = |doc: &mut Document<MockKernel>, order: &str| {
        command(
            doc,
            json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": [
                {"name": "Plates", "operations": members, "kind": {"type": "linear", "count": 2},
                 "order": order}]}}),
        );
    };
    set(&mut doc, "by_operation");
    let by_operation = post_text(&doc);
    set(&mut doc, "by_tool");
    let by_tool = post_text(&doc);
    let at = |text: &str, name: &str| text.find(name).unwrap_or_else(|| panic!("{name}: {text}"));
    // By operation: Small A's copies between the two big drills'.
    assert!(
        at(&by_operation, "(Small A, copy 1 of 2)") < at(&by_operation, "(Big B, copy 1 of 2)")
    );
    // By tool: Big B's copies with Drill 1's, Small A's last; one tool
    // change fewer.
    assert!(at(&by_tool, "(Drill 1, copy 2 of 2)") < at(&by_tool, "(Big B, copy 1 of 2)"));
    assert!(at(&by_tool, "(Big B, copy 2 of 2)") < at(&by_tool, "(Small A, copy 1 of 2)"));
    assert_eq!(
        by_tool.matches("M6").count() + 1,
        by_operation.matches("M6").count()
    );
    // The setup's sort moves the pattern as one block: nothing to change.
    let result = sort(&mut doc);
    assert_eq!(result["changed"], json!(false), "{result}");
}
