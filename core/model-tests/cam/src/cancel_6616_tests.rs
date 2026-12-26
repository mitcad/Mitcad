// SPDX-License-Identifier: MIT
//! Cancel while the toolpaths are planned: the command is canceled as a
//! whole, no operation is kept as failed, and the next Generate plans them.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, RecomputeMonitor};
use mitcad_model_api::DocumentApi;

use crate::v_carve_5836_tests::{add, command, query};

/// A block 40 x 30 x 10 and its facing.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {
                "id": "mill",
                "machine": {"name": "Mill", "controller": "linuxcnc",
                    "travel": {"min": [0, 0, -200], "max": [600, 400, 0]},
                    "spindle": {"min_rpm": 100, "max_rpm": 12000, "spin_up_seconds": 1,
                                "nose_diameter": 50, "nose_length": 80},
                    "max_feed": 5000, "rapid_feed": 6000, "tool_changer": {"kind": "manual"}},
                "tools": {"tools": [
                    {"number": 1, "name": "end mill", "shape": {"kind": "flat"}, "diameter": 6,
                     "flute_length": 20, "length": 40,
                     "cutting": {"spindle_rpm": 9000, "feed": 900, "plunge_feed": 200}}
                ]}}},
            {"cmd": "cam_setup_add", "setup": {"bodies": ["F1.b0"],
                                               "stock": {"kind": "around_bodies", "top": 1}}},
        ]),
    );
    add(&mut doc, json!({"kind": {"type": "facing"}, "tool": 1}));
    doc
}

fn state(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0]["state"].clone()
}

#[test]
fn a_canceled_generate_keeps_nothing_and_the_next_one_plans() {
    let mut doc = block();
    let before = state(&doc);
    let generate = json!({"cmd": "cam_generate", "setup": 1}).to_string();
    let toolpaths = json!({"query": "cam_toolpaths", "setup": 1}).to_string();
    let monitor = Arc::new(RecomputeMonitor::new());
    monitor.cancel();
    doc.set_monitor(Some(monitor));
    let refused = doc.command(&generate).unwrap_err().to_string();
    assert!(refused.contains("canceled"), "{refused}");
    let refused = doc.query(&toolpaths).unwrap_err().to_string();
    assert!(refused.contains("canceled"), "{refused}");
    doc.set_monitor(None);
    assert_eq!(state(&doc), before);
    let made = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert_eq!(
        made["setups"][0]["operations"][0]["state"],
        json!("up_to_date"),
        "{made}"
    );
}
