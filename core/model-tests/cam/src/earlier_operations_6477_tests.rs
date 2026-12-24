// SPDX-License-Identifier: MIT
//! A drilling follows what the setup's earlier operations cut, its Auto
//! Top and a tap's drilled holes (mitcad#6477): each earlier operation is
//! worked out once, however many of them are drillings that follow the
//! ones before them, and with the holes its Hole Selection finds.

use super::*;
use mitcad_model::cam::operations_computed_on_this_thread as computed;

/// Enough drillings that working out each one's earlier operations anew
/// (twice the work for every one more) would never end.
const DRILLINGS: usize = 40;

/// The plate with a drilling of its two through holes, one picked and the
/// other found by Same Diameter.
fn drilled_by_rule() -> Document<MockKernel> {
    let mut doc = plate_with(false);
    doc.kernel().copies_by_bounds.set(true);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "drill", "holes": {"mode": "same_diameter"}}, "tool": 2,
            "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": "F2:side0"}}],
            "depths": {"bottom": -11}}}),
    );
    doc
}

/// The last operation's toolpath asked for alone, in the design opened
/// anew (nothing computed yet), and how many operations that computed.
fn last_alone(doc: &Document<MockKernel>) -> (Value, u64) {
    let last = query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()["id"]
        .clone();
    let mut opened = Document::from_json(&doc.to_json(), plate_kernel()).unwrap();
    opened.kernel().copies_by_bounds.set(true);
    opened.recompute();
    let before = computed();
    let paths = query(
        &opened,
        json!({"query": "cam_toolpaths", "setup": 1, "operations": [last]}),
    );
    (paths["operations"][0].clone(), computed() - before)
}

#[test]
fn many_drillings_are_each_worked_out_once() {
    let mut doc = drilled_by_rule();
    let drill = json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
        "kind": {"type": "drill"}, "tool": 2,
        "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": "F2:side0"}}],
        "depths": {"bottom": -11}}});
    command(&mut doc, Value::Array(vec![drill; DRILLINGS - 1]));
    // Their states: every operation's fingerprint takes the earlier ones'.
    let shown = states(&doc);
    assert_eq!(shown.len(), DRILLINGS);
    assert!(shown.iter().all(|s| s == "not_generated"), "{shown:?}");
    let (path, count) = last_alone(&doc);
    assert!(path.get("error").is_none(), "{path:#}");
    assert_eq!(count, DRILLINGS as u64);
}

#[test]
fn a_tapping_alone_sees_the_holes_a_drillings_rule_found() {
    let mut doc = drilled_by_rule();
    let mut machine = router();
    machine["machine"]["controller"] = json!("linuxcnc");
    machine["machine"]["spindle"]["min_rpm"] = json!(100);
    machine["tools"]["tools"]
        .as_array_mut()
        .unwrap()
        .push(json!(
        {"number": 3, "shape": {"kind": "tap", "pitch": 1}, "diameter": 6,
         "flute_length": 15, "length": 30,
         "cutting": {"spindle_rpm": 300, "feed": 300, "plunge_feed": 300}}));
    // The hole at (50, 10) is the one the rule adds, not the picked one.
    command(
        &mut doc,
        json!([
            {"cmd": "cam_machine_put", "machine": machine},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "drill"}, "tool": 3,
                "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": "F3:side0"}}],
                "depths": {"bottom": -8}}},
        ]),
    );
    let (path, count) = last_alone(&doc);
    assert!(path.get("error").is_none(), "{path:#}");
    assert!(path["toolpath"].is_object(), "{path:#}");
    assert_eq!(count, 2, "the drilling and the tapping");
}
