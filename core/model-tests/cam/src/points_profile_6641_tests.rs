// SPDX-License-Identifier: MIT
//! A turning operation edited into another lathe setup by one command
//! (mitcad#6641, `cam_operation_edit` with `setup`), on the mock kernel.
//! The profiles' ids are each setup's own (First's Pin and Second's Stub
//! are both 1), and Second's lathe has another tool than First's: the
//! operation is checked as it will be in Second, follows the profile the
//! changes name there, and goes back by one undo step.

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

/// A two-axis lathe whose one turning tool is number `tool`.
fn lathe(id: &str, tool: u32) -> Value {
    json!({
        "id": id,
        "machine": {
            "name": id,
            "controller": "fanuc_turning",
            "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
            "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
            "max_feed": 5000,
            "rapid_feed": 20000,
            "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50}
        },
        "tools": {"tools": [
            {"number": tool, "name": "Turning", "shape": {"kind": "turning", "nose_radius": 0.4},
             "diameter": 20, "flute_length": 3, "length": 30}
        ]}
    })
}

/// A lathe setup with the points profiles given, each a step of its own
/// diameter.
fn add_setup(
    doc: &mut Document<MockKernel>,
    name: &str,
    machine: &str,
    profiles: &[(u32, &str, f64)],
) {
    let profiles: Vec<Value> = profiles
        .iter()
        .map(|(id, name, diameter)| {
            json!({"id": id, "name": name, "points": [
                {"x": diameter, "z": 0}, {"x": diameter, "z": -6}, {"x": 40, "z": -6}, {"x": 40, "z": -10}]})
        })
        .collect();
    command(
        doc,
        json!({"cmd": "cam_setup_add", "setup": {
            "name": name, "machine": machine,
            "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5},
            "lathe": {"program_number": 2001, "profiles": profiles}}}),
    );
}

/// A block turned in two setups: First on a lathe with tool 1, its profile
/// 1 Pin; Second on a lathe with tool 5 alone, its profiles 1 Stub and 2
/// Neck. Finish, a Turn Finishing of First with tool 1, follows Pin.
/// Returns Finish's id.
fn turned() -> (Document<MockKernel>, Value) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": lathe("small", 1)},
            {"cmd": "cam_machine_put", "machine": lathe("large", 5)},
        ]),
    );
    add_setup(&mut doc, "First", "small", &[(1, "Pin", 36.0)]);
    add_setup(
        &mut doc,
        "Second",
        "large",
        &[(1, "Stub", 32.0), (2, "Neck", 28.0)],
    );
    let finish = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": "First", "operation": {
            "name": "Finish", "kind": {"type": "turn_finish", "side": "outside"}, "tool": 1,
            "turning": {"profile": 1, "limit_to": -7.5}}}),
    )["operation"]
        .clone();
    (doc, finish)
}

/// The operations of a setup, as `cam_operations` gives them: name, tool,
/// the points profile followed and Limit Z-.
fn operations(doc: &Document<MockKernel>, setup: &str) -> Vec<Value> {
    let answer = doc
        .query(&json!({"query": "cam_operations", "setup": setup}).to_string())
        .unwrap();
    let answer: Value = serde_json::from_str(&answer).unwrap();
    answer["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|op| {
            json!([
                op["name"],
                op["tool"],
                op["turning"]["profile"],
                op["turning"]["limit_to"]
            ])
        })
        .collect()
}

#[test]
fn an_operation_edited_into_another_setup_follows_the_profile_named_there() {
    let (mut doc, finish) = turned();
    let before = operations(&doc, "First");
    assert_eq!(before, [json!(["Finish", 1, 1, -7.5])]);
    // Second's own profile of Pin's number, and one First does not have.
    for profile in [1, 2] {
        let depth = doc.undo_depth();
        command(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": finish, "setup": "Second", "changes": {
                "name": "Second finish", "tool": 5, "turning": {"profile": profile, "limit_to": -5.5}}}),
        );
        assert!(operations(&doc, "First").is_empty(), "{profile}");
        assert_eq!(
            operations(&doc, "Second"),
            [json!(["Second finish", 5, profile, -5.5])]
        );
        // One undo step brings it back as it was.
        assert_eq!(doc.undo_depth(), depth + 1);
        command(&mut doc, json!({"cmd": "undo"}));
        assert_eq!(operations(&doc, "First"), before);
        assert!(operations(&doc, "Second").is_empty(), "{profile}");
    }
}

#[test]
fn an_operation_edited_into_another_setup_leaves_its_own_profile_behind() {
    let (mut doc, finish) = turned();
    // A block of manual G-code after it stays in First, at the start now.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": "First", "changes": {"lathe": {
            "program_number": 2001,
            "manual_code": [{"name": "Bar pull", "after": finish, "text": "M5"}],
            "profiles": [{"id": 1, "name": "Pin", "points": [{"x": 36, "z": 0}, {"x": 36, "z": -10}]}]}}}),
    );
    // No geometry named: not Second's profile of the same number.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": finish, "setup": "Second",
               "changes": {"tool": 5}}),
    );
    assert_eq!(
        operations(&doc, "Second"),
        [json!(["Finish", 5, null, -7.5])]
    );
    let setups: Value = serde_json::from_str(
        &doc.query(&json!({"query": "cam_setups"}).to_string())
            .unwrap(),
    )
    .unwrap();
    let blocks = &setups["setups"][0]["lathe"]["manual_code"];
    assert_eq!(blocks[0]["name"], json!("Bar pull"), "{blocks}");
    assert_eq!(blocks[0]["after"], Value::Null, "{blocks}");

    // Its own setup named: an edit where it is, its profile kept.
    let (mut doc, finish) = turned();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": finish, "setup": "First",
               "changes": {"name": "Renamed"}}),
    );
    assert_eq!(operations(&doc, "First"), [json!(["Renamed", 1, 1, -7.5])]);
}

#[test]
fn an_edit_the_other_setup_refuses_changes_nothing() {
    let (mut doc, finish) = turned();
    let before = operations(&doc, "First");
    let depth = doc.undo_depth();
    for (setup, changes, says) in [
        // First's tool is not on Second's lathe.
        ("Second", json!({"name": "Moved"}), "has no tool 1"),
        // A profile Second does not have.
        (
            "Second",
            json!({"tool": 5, "turning": {"profile": 3}}),
            "follows a points profile the setup does not have",
        ),
        ("Third", json!({"tool": 5}), "There is no such CAM setup."),
    ] {
        let ask = json!({"cmd": "cam_operation_edit", "operation": finish, "setup": setup,
                         "changes": changes});
        let refused = doc.command(&ask.to_string()).unwrap_err().to_string();
        assert!(refused.contains(says), "{ask}: {refused}");
    }
    assert_eq!(operations(&doc, "First"), before);
    assert!(operations(&doc, "Second").is_empty());
    assert_eq!(doc.undo_depth(), depth);
}
