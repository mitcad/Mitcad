// SPDX-License-Identifier: MIT
//! Failed CAM generation shown on its operations (mitcad#2841, GitHub
//! mitcad/Mitcad#893) through the JSON api on the mock kernel: two mill
//! setups, each with an operation whose tool was taken out of the
//! machine's library, generated from the setup's row and for every setup.
//! `cam_setups` gives each failed operation `state` `failed` with its
//! `error` while its inputs are as they were at that Generate; a later
//! successful Generate, an edit or an undo that changes them leaves it
//! behind; the other setups' results stay as they were; successful,
//! suppressed and not generated operations keep their states; a setup
//! that cannot be computed (no machine) is the setup's `error`, not its
//! operations'. A lathe setup does the same.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// What Generate says of a tool no longer in the library.
const NO_TOOL: &str = "The operation's tool is not in the machine's tool library.";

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

/// A 40 x 30 x 10 block (F2.b0).
fn block() -> Document<MockKernel> {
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
    doc
}

/// A router with a 6 mm flat end mill (1).
fn router() -> Value {
    json!({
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
    })
}

/// Tool 3 of the router, a 3 mm flat end mill.
fn small_tool() -> Value {
    json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
        "number": 3, "name": "3 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 3,
        "flute_length": 9, "length": 20,
        "cutting": {"spindle_rpm": 18000, "feed": 800, "plunge_feed": 200}}})
}

fn add_setup(doc: &mut Document<MockKernel>, name: &str) -> u64 {
    let added = command(
        doc,
        json!({"cmd": "cam_setup_add", "setup": {
            "name": name, "stock": {"kind": "around_bodies", "top": 1}}}),
    );
    added["setup"].as_u64().unwrap()
}

fn add_facing(doc: &mut Document<MockKernel>, setup: u64, name: &str, tool: u32) -> u64 {
    let added = command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": setup, "operation": {
            "name": name, "kind": {"type": "facing"}, "tool": tool}}),
    );
    added["operation"].as_u64().unwrap()
}

/// The design of the report: setup A with a facing that computes and
/// "P1 leave", setup B2 with "P1" and a suppressed facing; both P1s on
/// tool 3, which is then taken out of the library.
fn reported() -> (Document<MockKernel>, u64, u64) {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": router()}),
    );
    command(&mut doc, small_tool());
    let a = add_setup(&mut doc, "A");
    add_facing(&mut doc, a, "Face A", 1);
    add_facing(&mut doc, a, "P1 leave", 3);
    let b2 = add_setup(&mut doc, "B2");
    add_facing(&mut doc, b2, "P1", 3);
    let off = add_facing(&mut doc, b2, "Off", 1);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": off, "changes": {"suppressed": true}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_tool_delete", "machine": "router", "number": 3}),
    );
    (doc, a, b2)
}

/// Each operation's name with its state and error as `cam_setups` gives
/// them, setup by setup.
fn states(doc: &Document<MockKernel>) -> Vec<(String, String, Option<String>)> {
    let setups = query(doc, json!({"query": "cam_setups"}));
    let mut states = Vec::new();
    for setup in setups["setups"].as_array().unwrap() {
        for op in setup["operations"].as_array().unwrap() {
            states.push((
                op["name"].as_str().unwrap().to_owned(),
                op["state"].as_str().unwrap().to_owned(),
                op["error"].as_str().map(str::to_owned),
            ));
        }
    }
    states
}

fn state_of(doc: &Document<MockKernel>, name: &str) -> (String, Option<String>) {
    states(doc)
        .into_iter()
        .find(|(n, _, _)| n == name)
        .map(|(_, state, error)| (state, error))
        .unwrap_or_else(|| panic!("no operation {name}"))
}

fn failed() -> (String, Option<String>) {
    ("failed".to_owned(), Some(NO_TOOL.to_owned()))
}

fn plain(state: &str) -> (String, Option<String>) {
    (state.to_owned(), None)
}

/// The reported case: both operations whose tool is gone are failed with
/// the reason, each in its own setup; the setup-row Generate marks only its
/// own setup's; the others keep their states.
#[test]
fn each_failed_operation_keeps_its_reason_until_its_inputs_change() {
    let (mut doc, a, b2) = reported();
    assert_eq!(state_of(&doc, "P1 leave"), plain("not_generated"));

    // The setup row's Generate: A only. B2's P1 was not attempted.
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": a}));
    assert!(generated["setups"][0].get("error").is_none(), "{generated}");
    assert_eq!(state_of(&doc, "Face A"), plain("up_to_date"));
    assert_eq!(state_of(&doc, "P1 leave"), failed());
    assert_eq!(state_of(&doc, "P1"), plain("not_generated"));
    assert_eq!(state_of(&doc, "Off"), plain("suppressed"));

    // Generate for every setup: both failed, each with its reason; the
    // setups themselves have no error.
    let generated = command(&mut doc, json!({"cmd": "cam_generate"}));
    for setup in generated["setups"].as_array().unwrap() {
        assert!(setup.get("error").is_none(), "{setup}");
    }
    let failures: Vec<&str> = generated["setups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["operations"].as_array().unwrap())
        .filter(|op| op["state"] == json!("failed"))
        .map(|op| op["name"].as_str().unwrap())
        .collect();
    assert_eq!(failures, ["P1 leave", "P1"]);
    assert_eq!(
        states(&doc),
        [
            ("Face A".to_owned(), "up_to_date".to_owned(), None),
            (
                "P1 leave".to_owned(),
                "failed".to_owned(),
                Some(NO_TOOL.to_owned())
            ),
            (
                "P1".to_owned(),
                "failed".to_owned(),
                Some(NO_TOOL.to_owned())
            ),
            ("Off".to_owned(), "suppressed".to_owned(), None),
        ]
    );
    // `cam_operations` gives the same.
    let ops = query(&doc, json!({"query": "cam_operations", "setup": b2}));
    assert_eq!(ops["operations"][0]["state"], json!("failed"));
    assert_eq!(ops["operations"][0]["error"], json!(NO_TOOL));

    // The tool back in the library: both are to be generated again, their
    // failures behind them.
    command(&mut doc, small_tool());
    assert_eq!(state_of(&doc, "P1 leave"), plain("not_generated"));
    assert_eq!(state_of(&doc, "P1"), plain("not_generated"));
    assert_eq!(state_of(&doc, "Face A"), plain("up_to_date"));
    // Its undo: the inputs they failed with, and Generate would fail them
    // again the same way.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(state_of(&doc, "P1 leave"), failed());
    assert_eq!(state_of(&doc, "P1"), failed());
    command(&mut doc, json!({"cmd": "redo"}));

    // Generate B2 alone: its P1 up to date; A's operations not attempted
    // stay as they were.
    command(&mut doc, json!({"cmd": "cam_generate", "setup": b2}));
    assert_eq!(state_of(&doc, "P1"), plain("up_to_date"));
    assert_eq!(state_of(&doc, "P1 leave"), plain("not_generated"));
    assert_eq!(state_of(&doc, "Off"), plain("suppressed"));
    // The tool gone again: P1 out of date (it was generated), P1 leave
    // failed again from its earlier Generate's inputs.
    command(
        &mut doc,
        json!({"cmd": "cam_tool_delete", "machine": "router", "number": 3}),
    );
    assert_eq!(state_of(&doc, "P1"), plain("out_of_date"));
    assert_eq!(state_of(&doc, "P1 leave"), failed());
    // An edit of P1 leave to a tool the library has: its failure is behind
    // it; a successful Generate of A makes it up to date.
    let ops = query(&doc, json!({"query": "cam_operations", "setup": a}));
    let leave = ops["operations"][1]["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": leave, "changes": {"tool": 1}}),
    );
    assert_eq!(state_of(&doc, "P1 leave"), plain("not_generated"));
    command(&mut doc, json!({"cmd": "cam_generate", "setup": a}));
    assert_eq!(state_of(&doc, "P1 leave"), plain("up_to_date"));
    assert_eq!(state_of(&doc, "P1"), plain("out_of_date"));
}

/// A setup that cannot be computed (no machine) is the setup's error in
/// Generate's answer; its operations are not marked failed one by one.
#[test]
fn a_setup_without_a_machine_is_the_setup_s_failure() {
    let (mut doc, _, _) = reported();
    let c = add_setup(&mut doc, "C");
    add_facing(&mut doc, c, "Face C", 1);
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": c, "changes": {"machine": null}}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate"}));
    let setup = &generated["setups"][2];
    assert_eq!(setup["name"], json!("C"));
    assert_eq!(
        setup["error"],
        json!("Choose a machine for the setup: the tools are in its tool library.")
    );
    assert_eq!(setup["operations"][0]["state"], json!("failed"));
    assert_eq!(state_of(&doc, "Face C"), plain("not_generated"));
    // The other setups' operations are as before.
    assert_eq!(state_of(&doc, "P1 leave"), failed());
    assert_eq!(state_of(&doc, "P1"), failed());
    assert_eq!(state_of(&doc, "Face A"), plain("up_to_date"));
    // A setup without a machine and with nothing to compute has no error.
    let empty = add_setup(&mut doc, "Empty");
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": empty, "changes": {"machine": null}}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": empty}));
    assert!(generated["setups"][0].get("error").is_none(), "{generated}");
}

/// A lathe with a turning tool (1) and a parting tool (2).
fn lathe() -> Value {
    json!({
        "id": "lathe",
        "machine": {
            "name": "Lathe",
            "controller": "fanuc_turning",
            "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
            "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
            "max_feed": 5000,
            "rapid_feed": 20000,
            "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50}
        },
        "tools": {"tools": [
            {"number": 1, "name": "Turning", "shape": {"kind": "turning", "nose_radius": 0.4},
             "diameter": 20, "flute_length": 3, "length": 30},
            {"number": 2, "name": "Parting", "shape": {"kind": "parting", "width": 3},
             "diameter": 20, "flute_length": 25, "length": 30}
        ]}
    })
}

/// A lathe setup's operation whose tool is gone is failed with its reason
/// as a mill's is, and a successful Generate clears it.
#[test]
fn a_lathe_setup_marks_its_failed_operation_too() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": lathe()}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {
            "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5},
            "lathe": {"program_number": 2001}
        }}),
    );
    for (name, operation) in [
        ("Face", json!({"kind": {"type": "turn_face"}, "tool": 1})),
        (
            "Part",
            json!({"kind": {"type": "turn_part_off"}, "tool": 2, "turning": {"peck": 3}}),
        ),
    ] {
        let mut operation = operation;
        operation["name"] = json!(name);
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "cam_tool_delete", "machine": "lathe", "number": 2}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert!(generated["setups"][0].get("error").is_none(), "{generated}");
    assert_eq!(state_of(&doc, "Face"), plain("up_to_date"));
    assert_eq!(state_of(&doc, "Part"), failed());
    // The tool back: no longer failed; Generate makes it up to date.
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "lathe", "tool": {
            "number": 2, "name": "Parting", "shape": {"kind": "parting", "width": 3},
            "diameter": 20, "flute_length": 25, "length": 30}}),
    );
    assert_eq!(state_of(&doc, "Part"), plain("not_generated"));
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert_eq!(state_of(&doc, "Part"), plain("up_to_date"));
}
