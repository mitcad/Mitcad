// SPDX-License-Identifier: MIT
//! Rest Machining from earlier operations (mitcad#2821, GitHub
//! mitcad/Mitcad#883) on the mock kernel: the 40 x 30 block, a 6 mm
//! roughing of the 12 x 10 pocket (F3) and a 2 mm rest machining of the
//! same area that follows the stock as the roughing cut it. A shallower
//! roughing leaves more for the rest; two roughings with one tool are
//! followed apart, Previous Operations takes them together; editing,
//! moving, suppressing, deleting or failing a source marks the rest out
//! of date and refuses it in words; a chosen source's areas are taken
//! when the rest has none; Bigger Tool is written and reads back as it
//! was.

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

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// The block 40 x 30 x 10 (F2.b0) with a 12 x 10 pocket profile at
/// (10, 10) (F3) and a 8 x 20 one at (28, 5) (F4); a router with a 6 mm
/// flat end mill (1), a drill (2) and a 2 mm flat end mill (3); one
/// setup, its stock 1 mm above the block.
fn rest_block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [10, 10], "width": 12, "height": 10},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [28, 5], "width": 8, "height": 20},
        ]),
    );
    let tool = |number: u32, name: &str, shape: Value, diameter: f64| {
        json!({"number": number, "name": name, "shape": shape, "diameter": diameter,
               "flute_length": diameter * 3.0, "length": 25,
               "cutting": {"spindle_rpm": 18000, "feed": 1000, "plunge_feed": 250}})
    };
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
                tool(1, "6 mm flat end mill", json!({"kind": "flat"}), 6.0),
                tool(2, "5 mm drill", json!({"kind": "drill", "point_angle": 118}), 5.0),
                tool(3, "2 mm flat end mill", json!({"kind": "flat"}), 2.0),
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 1}}}),
    );
    doc
}

fn area(sketch: &str) -> Value {
    json!([{"kind": "region", "sketch": sketch, "region": R}])
}

/// Adds an operation to setup 1; its id.
fn add(doc: &mut Document<MockKernel>, operation: Value) -> u64 {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    )["operation"]
        .as_u64()
        .unwrap()
}

fn rough(sketch: &str, tool: u32, bottom: f64) -> Value {
    json!({"kind": {"type": "pocket"}, "tool": tool, "inputs": area(sketch),
           "depths": {"bottom": bottom, "step_down": 3}})
}

fn rest(source: Value, inputs: Value) -> Value {
    json!({"kind": {"type": "rest", "source": source}, "tool": 3, "inputs": inputs,
           "depths": {"bottom": -3, "step_down": 3}})
}

fn edit(doc: &mut Document<MockKernel>, operation: u64, changes: Value) {
    command(
        doc,
        json!({"cmd": "cam_operation_edit", "operation": operation, "changes": changes}),
    );
}

/// `cam_generate`'s operations by id.
fn generate(doc: &mut Document<MockKernel>) -> Vec<Value> {
    command(doc, json!({"cmd": "cam_generate", "setup": 1}))["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .clone()
}

fn of(ops: &[Value], id: u64) -> &Value {
    ops.iter()
        .find(|o| o["id"].as_u64() == Some(id))
        .unwrap_or_else(|| panic!("operation {id} in {ops:?}"))
}

fn cut_length(ops: &[Value], id: u64) -> f64 {
    let op = of(ops, id);
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    op["cut_length"].as_f64().unwrap()
}

fn error(ops: &[Value], id: u64) -> String {
    let op = of(ops, id);
    assert_eq!(op["state"], json!("failed"), "{op}");
    op["error"].as_str().unwrap().to_owned()
}

/// The operations' states as `cam_operations` gives them, without
/// generating.
fn state(doc: &Document<MockKernel>, id: u64) -> String {
    let ops = query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"].clone();
    of(ops.as_array().unwrap(), id)["state"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The material the simulation finds over the block after the setup's
/// program (mm³).
fn removed(doc: &Document<MockKernel>) -> f64 {
    query(
        doc,
        json!({"query": "cam_simulate", "setup": 1, "result": "remaining"}),
    )["removed"]
        .as_f64()
        .unwrap()
}

#[test]
fn a_rest_after_a_chosen_roughing_cleans_up_what_it_left_and_follows_its_changes() {
    let mut doc = rest_block();
    let roughing = add(&mut doc, rough("F3", 1, -3.0));
    let after = add(
        &mut doc,
        rest(
            json!({"kind": "operation", "operation": roughing}),
            area("F3"),
        ),
    );
    // A whole pocket with the 2 mm tool, after them, to compare with.
    let full = add(&mut doc, rough("F3", 3, -3.0));
    let ops = generate(&mut doc);
    let corners = cut_length(&ops, after);
    let whole = cut_length(&ops, full);
    // The four corners the 6 mm tool rounded, not the pocket again.
    assert!(
        corners > 0.0 && corners < whole * 0.5,
        "{corners} of {whole}"
    );
    let cleaned = removed(&doc);

    // A shallower roughing leaves the floor below it to the rest, its
    // middle too: the rest is out of date and cuts more once generated.
    edit(&mut doc, roughing, json!({"depths": {"bottom": -1.5}}));
    assert_eq!(state(&doc, after), "out_of_date");
    let ops = generate(&mut doc);
    let floor = cut_length(&ops, after);
    assert!(floor > whole * 0.8, "{floor} of {whole}");
    // Together they take off as much as before.
    let again = removed(&doc);
    assert!(
        (again - cleaned).abs() < cleaned * 0.01,
        "{again} != {cleaned}"
    );

    // A rest without areas of its own cleans up the chosen roughing's.
    edit(&mut doc, after, json!({"inputs": []}));
    let ops = generate(&mut doc);
    assert!((cut_length(&ops, after) - floor).abs() < 1e-6);

    // The source moved below it, suppressed or deleted: refused in words,
    // nothing assumed cleared.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_move", "operation": after, "index": 0}),
    );
    assert_eq!(state(&doc, after), "out_of_date");
    let ops = generate(&mut doc);
    assert_eq!(
        error(&ops, after),
        "The operation the rest machining follows comes after it: move the rest machining below \
         it, or choose an earlier operation."
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_move", "operation": after, "index": 1}),
    );
    edit(&mut doc, roughing, json!({"suppressed": true}));
    let ops = generate(&mut doc);
    assert_eq!(
        error(&ops, after),
        "The operation the rest machining follows is suppressed: unsuppress it, or choose another."
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_delete", "operation": roughing}),
    );
    let ops = generate(&mut doc);
    assert_eq!(
        error(&ops, after),
        "The operation the rest machining follows was deleted: choose another."
    );
    // Without a chosen operation it says what is missing.
    edit(
        &mut doc,
        after,
        json!({"kind": {"type": "rest", "source": {"kind": "operation"}}, "inputs": area("F3")}),
    );
    let ops = generate(&mut doc);
    assert_eq!(
        error(&ops, after),
        "Choose the operation the rest machining follows."
    );
    // Previous Operations with none before it.
    edit(
        &mut doc,
        after,
        json!({"kind": {"type": "rest", "source": {"kind": "previous_operations"}}}),
    );
    let ops = generate(&mut doc);
    assert!(error(&ops, after).starts_with(
        "The rest machining follows the earlier operations of its setup, and none comes before it"
    ));
}

#[test]
fn roughings_with_one_tool_are_followed_apart_and_previous_operations_takes_them_together() {
    let mut doc = rest_block();
    let first = add(&mut doc, rough("F3", 1, -3.0));
    let second = add(&mut doc, rough("F4", 1, -3.0));
    let previous = add(
        &mut doc,
        rest(json!({"kind": "previous_operations"}), area("F3")),
    );
    let after_first = add(
        &mut doc,
        rest(json!({"kind": "operation", "operation": first}), area("F3")),
    );
    let after_second = add(
        &mut doc,
        rest(
            json!({"kind": "operation", "operation": second}),
            area("F3"),
        ),
    );
    let ops = generate(&mut doc);
    let corners = cut_length(&ops, after_first);
    // The roughing of F4 cut nothing in F3: the rest after it clears F3
    // whole.
    let whole = cut_length(&ops, after_second);
    assert!(whole > corners * 2.0, "{whole} after {corners}");
    // Both roughings together leave in F3 what the first left.
    assert!(
        (cut_length(&ops, previous) - corners).abs() < 1e-6,
        "{}",
        cut_length(&ops, previous)
    );

    // Editing the second roughing leaves the rest after the first up to
    // date; Previous Operations follows both.
    edit(&mut doc, second, json!({"depths": {"bottom": -2}}));
    assert_eq!(state(&doc, after_first), "up_to_date");
    assert_eq!(state(&doc, after_second), "out_of_date");
    assert_eq!(state(&doc, previous), "out_of_date");
    // Swapping the roughings' order changes what Previous Operations cut.
    let _ = generate(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_move", "operation": second, "index": 0}),
    );
    assert_eq!(state(&doc, previous), "out_of_date");

    // A roughing that fails: what it leaves is not known.
    edit(&mut doc, second, json!({"tool": 2}));
    let ops = generate(&mut doc);
    assert_eq!(
        error(&ops, after_second),
        "The operation the rest machining follows fails, so the material it leaves is not known."
    );
    assert_eq!(
        error(&ops, previous),
        "An earlier operation of the setup fails, so the material it leaves is not known."
    );
    cut_length(&ops, after_first);
}

#[test]
fn a_rest_follows_operations_of_its_own_setup_only() {
    let mut doc = rest_block();
    let roughing = add(&mut doc, rough("F3", 1, -3.0));
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 1}}}),
    );
    let setups = query(&doc, json!({"query": "cam_setups"}))["setups"].clone();
    let other = setups[1]["id"].as_u64().unwrap();
    let after = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": other,
               "operation": rest(json!({"kind": "operation", "operation": roughing}), area("F3"))}),
    )["operation"]
        .as_u64()
        .unwrap();
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": other}));
    let ops = generated["setups"][0]["operations"].as_array().unwrap();
    assert_eq!(
        error(ops, after),
        "The operation the rest machining follows is in another setup: choose one of its own setup."
    );
}

#[test]
fn bigger_tool_is_written_and_read_as_before() {
    let mut doc = rest_block();
    add(&mut doc, rough("F3", 1, -3.0));
    let legacy = add(
        &mut doc,
        json!({"kind": {"type": "rest", "from_tool": 1}, "tool": 3, "inputs": area("F3"),
               "depths": {"bottom": -3, "step_down": 3}}),
    );
    let chosen = add(
        &mut doc,
        rest(json!({"kind": "previous_operations"}), area("F3")),
    );
    let ops = generate(&mut doc);
    let corners = cut_length(&ops, legacy);
    assert!(corners > 0.0);
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let operations = file["cam"]["setups"][0]["operations"].as_array().unwrap();
    let kind = |id: u64| {
        operations
            .iter()
            .find(|o| o["id"].as_u64() == Some(id))
            .unwrap()["kind"]
            .clone()
    };
    // No source written for the bigger tool: older files read the same.
    assert_eq!(kind(legacy), json!({"type": "rest", "from_tool": 1}));
    assert_eq!(
        kind(chosen),
        json!({"type": "rest", "source": {"kind": "previous_operations"}})
    );
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(reopened.to_json(), saved);
    // A document read from a file builds its bodies before it is used.
    reopened.recompute();
    assert_eq!(state(&reopened, legacy), "up_to_date");
    assert_eq!(state(&reopened, chosen), "up_to_date");
    let ops = generate(&mut reopened);
    assert!((cut_length(&ops, legacy) - corners).abs() < 1e-9);
}
