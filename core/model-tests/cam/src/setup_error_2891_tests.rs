// SPDX-License-Identifier: MIT
//! A mill setup that cannot be computed for want of a machine gives its
//! error in `cam_setups` (mitcad#2891, after mitcad#2841), through the JSON
//! api on the mock kernel: the setup's `error` is the one Generate gives
//! it, while it has an operation to compute; its operations are not marked
//! failed one by one; a machine given back, or nothing left to compute,
//! takes the error away, and an undo brings it back.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// What a setup without a machine cannot do.
const NO_MACHINE: &str = "Choose a machine for the setup: the tools are in its tool library.";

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

/// A 40 x 30 x 10 block (F2.b0) and a router with a 6 mm flat end mill
/// (1), the design's only machine.
fn block_on_router() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": {
            "id": "router",
            "machine": {
                "name": "Bench router",
                "controller": "grbl",
                "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
                "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                            "nose_diameter": 50, "nose_length": 80},
                "max_feed": 5000,
                "rapid_feed": 6000,
                "tool_changer": {"kind": "manual"}
            },
            "tools": {"tools": [
                {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
                 "flute_length": 18, "length": 25,
                 "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}}
            ]}
        }}),
    );
    doc
}

/// The setup named so, as `cam_setups` gives it.
fn setup(doc: &Document<MockKernel>, name: &str) -> Value {
    query(doc, json!({"query": "cam_setups"}))["setups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == json!(name))
        .cloned()
        .unwrap_or_else(|| panic!("no setup {name}"))
}

#[test]
fn a_setup_without_a_machine_gives_its_error_in_cam_setups() {
    let mut doc = block_on_router();
    let added = command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {
            "name": "A", "stock": {"kind": "around_bodies", "top": 1}}}),
    );
    let a = added["setup"].as_u64().unwrap();
    let added = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": a, "operation": {
            "name": "Face A", "kind": {"type": "facing"}, "tool": 1}}),
    );
    let facing = added["operation"].as_u64().unwrap();
    // On the router: no error.
    let on_router = setup(&doc, "A");
    assert!(on_router.get("error").is_none(), "{on_router}");

    // Its machine taken away: the setup's error, its work still found and
    // its operation not failed.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": a, "changes": {"machine": null}}),
    );
    let without = setup(&doc, "A");
    assert_eq!(without["error"], json!(NO_MACHINE), "{without}");
    assert!(without["work"].get("error").is_none(), "{without}");
    assert_eq!(without["operations"][0]["state"], json!("not_generated"));
    assert!(without["operations"][0].get("error").is_none(), "{without}");
    // Generate gives the setup the same error and leaves it as it was.
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": a}));
    assert_eq!(generated["setups"][0]["error"], without["error"]);
    assert_eq!(setup(&doc, "A"), without);

    // Nothing left to compute (its operation suppressed): no error; the
    // undo brings it back.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": facing, "changes": {"suppressed": true}}),
    );
    let suppressed = setup(&doc, "A");
    assert!(suppressed.get("error").is_none(), "{suppressed}");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(setup(&doc, "A")["error"], json!(NO_MACHINE));

    // The machine given back: no error, and Generate computes it; the
    // undo brings the error back.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": a, "changes": {"machine": "router"}}),
    );
    let back = setup(&doc, "A");
    assert!(back.get("error").is_none(), "{back}");
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": a}));
    assert!(generated["setups"][0].get("error").is_none(), "{generated}");
    assert_eq!(
        setup(&doc, "A")["operations"][0]["state"],
        json!("up_to_date")
    );
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(setup(&doc, "A")["error"], json!(NO_MACHINE));
}

/// A setup without a machine and without operations has nothing to
/// compute: no error, as Generate gives none.
#[test]
fn an_empty_setup_without_a_machine_has_no_error() {
    let mut doc = block_on_router();
    let added = command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {
            "name": "Empty", "stock": {"kind": "around_bodies", "top": 1}}}),
    );
    let empty = added["setup"].as_u64().unwrap();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": empty, "changes": {"machine": null}}),
    );
    let without = setup(&doc, "Empty");
    assert!(without.get("error").is_none(), "{without}");
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": empty}));
    assert!(generated["setups"][0].get("error").is_none(), "{generated}");
}
