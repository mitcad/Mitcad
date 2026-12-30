// SPDX-License-Identifier: MIT
//! H2a drilling cycles in the model: Cycle Type (Auto by depth over
//! diameter) and Drill Tip Through Bottom.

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
    // Counterboring dwells at the bottom.
    let (_, text) = drill_with(json!({"type": "drill", "cycle": "dwell", "dwell": 0.5}));
    assert!(text.contains("G82") && text.contains(" P0.5"), "{text}");
    // Pecks that get shorter are moves: G83 has one depth for all.
    let (_, text) = drill_with(json!({"type": "drill", "cycle": "peck"}));
    assert!(text.contains("G83"), "{text}");
    let (_, text) = drill_with(json!({"type": "drill", "cycle": "peck",
                                      "peck_reduction": 1, "min_peck": 1}));
    assert!(!text.contains("G83") && !text.contains("G73"), "{text}");
}

#[test]
fn drill_tip_through_bottom_lowers_the_bottom_by_the_point_and_the_break_through() {
    // 118° point on a 5 mm drill: 2.5 / tan(59°) = 1.502 mm, plus 1 mm.
    let (_, text) = drill_with(json!({"type": "drill", "tip_through": true, "break_through": 1}));
    assert!(text.contains("Z-13.502"), "{text}");
}
