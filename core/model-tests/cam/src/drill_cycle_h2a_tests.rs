// SPDX-License-Identifier: MIT
//! H2a drilling cycles in the model: Cycle Type (Auto by depth over
//! diameter), the dwell (G82), the pecking depth reduction (written as
//! moves) and Drill Tip Through Bottom.

use super::*;

fn drill_id(doc: &Document<MockKernel>) -> Value {
    operations(doc)
        .iter()
        .find(|o| o["kind"]["type"] == json!("drill"))
        .map(|o| o["id"].clone())
        .unwrap()
}

/// The block on LinuxCNC with canned cycles on (plain grbl writes none).
fn linuxcnc() -> Document<MockKernel> {
    let mut doc = machined();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"dialect": "linuxcnc", "post": {"canned_cycles": true}}}),
    );
    doc
}

fn drill_with(kind: Value) -> (Document<MockKernel>, String) {
    let mut doc = linuxcnc();
    let id = drill_id(&doc);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": {"kind": kind}}),
    );
    let text = query(&doc, json!({"query": "cam_post", "setup": 1}))["text"]
        .as_str()
        .unwrap()
        .to_owned();
    (doc, text)
}

#[test]
fn an_old_drilling_posts_as_before_and_saves_no_new_fields() {
    let doc = linuxcnc();
    let before = query(&doc, json!({"query": "cam_post", "setup": 1}))["text"].clone();
    let (_, text) = drill_with(json!({"type": "drill"}));
    assert_eq!(before, json!(text));
    let op = operations(&doc)
        .into_iter()
        .find(|o| o["kind"]["type"] == json!("drill"))
        .unwrap();
    for key in [
        "cycle",
        "dwell",
        "peck_reduction",
        "min_peck",
        "tip_through",
        "break_through",
    ] {
        assert!(op["kind"].get(key).is_none(), "{key}: {op}");
    }
}

#[test]
fn counterboring_writes_g82_with_the_dwell_and_needs_one() {
    let (_, text) = drill_with(json!({"type": "drill", "cycle": "dwell", "dwell": 0.5}));
    assert!(text.contains("G82") && text.contains(" P0.5"), "{text}");
    // Plain grbl has no cycles here: the dwell after the hole's bottom.
    let mut doc = machined();
    let id = drill_id(&doc);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id,
               "changes": {"kind": {"type": "drill", "cycle": "dwell", "dwell": 0.5}}}),
    );
    let grbl = query(&doc, json!({"query": "cam_post", "setup": 1}))["text"].to_string();
    assert!(grbl.contains("G1 Z-11 F200\\nG4 P0.5"), "{grbl}");
    let mut doc = linuxcnc();
    let id = drill_id(&doc);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id,
               "changes": {"kind": {"type": "drill", "cycle": "dwell"}}}),
    );
    let post = doc.query(&json!({"query": "cam_post", "setup": 1}).to_string());
    let message = format!("{post:?}");
    assert!(message.contains("give it a Dwelling Period"), "{message}");
}

#[test]
fn auto_picks_chip_breaking_for_a_hole_two_diameters_deep() {
    // 11 mm deep, 5 mm drill: 2.2 x D.
    let (doc, text) = drill_with(json!({"type": "drill", "cycle": "auto"}));
    assert!(text.contains("G73"), "{text}");
    let auto = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1,
               "changes": {"kind": {"type": "drill", "cycle": "auto"}, "tool": 2,
                           "inputs": [{"kind": "point", "at": {"point": [20, 15, 10]}}],
                           "depths": {"bottom": -11}}}),
    );
    assert_eq!(
        auto["values"]["drill_cycle"]["value"],
        json!("chip_break"),
        "{auto}"
    );
}

#[test]
fn a_pecking_depth_reduction_writes_the_pecks_as_moves() {
    let (_, text) = drill_with(json!({"type": "drill", "cycle": "peck",
                                      "peck_reduction": 1, "min_peck": 1}));
    assert!(!text.contains("G83") && !text.contains("G73"), "{text}");
    let (_, even) = drill_with(json!({"type": "drill", "cycle": "peck"}));
    assert!(even.contains("G83"), "{even}");
}

#[test]
fn drill_tip_through_bottom_lowers_the_bottom_by_the_point_and_the_break_through() {
    // 118° point on a 5 mm drill: 2.5 / tan(59°) = 1.502 mm, plus 1 mm.
    let (_, text) = drill_with(json!({"type": "drill", "tip_through": true, "break_through": 1}));
    assert!(text.contains("Z-13.502"), "{text}");
}
