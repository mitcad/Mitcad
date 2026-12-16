// SPDX-License-Identifier: MIT
//! Whether a setup chose its program units (mitcad#5152): `post.units` is
//! stored and reported by `cam_setups` only when it was given (Millimeters
//! as well as Inches), so New Setup can copy the last setup's units when it
//! chose them and start from the design's length unit when it did not
//! (mitcad#3314). A setup without them posts in millimetres, as before;
//! a file of an earlier version, which always wrote the units, reads as
//! chosen. On the mock kernel's box.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn part() -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {"id": "mill", "machine": {
                "name": "Mill", "controller": "linuxcnc",
                "travel": {"min": [-600, -400, -400], "max": [0, 0, 0]},
                "spindle": {"min_rpm": 100, "max_rpm": 8000, "nose_diameter": 50, "nose_length": 80},
                "max_feed": 5000, "rapid_feed": 6000, "tool_changer": {"kind": "manual"}},
                "tools": {"tools": []}}},
        ]),
    );
    doc
}

/// The `post` of each setup as `cam_setups` reports it.
fn posts(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "cam_setups"}))["setups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|setup| setup["post"].clone())
        .collect()
}

fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    Document::from_json(&doc.to_json(), kernel).unwrap()
}

#[test]
fn units_are_stored_and_reported_only_when_chosen() {
    let mut doc = part();
    command(
        &mut doc,
        json!([
            {"cmd": "cam_setup_add", "setup": {"machine": "mill"}},
            {"cmd": "cam_setup_add", "setup": {"machine": "mill", "post": {"units": "millimetres"}}},
            {"cmd": "cam_setup_add", "setup": {"machine": "mill", "post": {"units": "inches"}}},
            {"cmd": "cam_setup_add", "setup": {"machine": "mill", "post": {"arcs": false}}},
        ]),
    );
    let check = |doc: &Document<MockKernel>| {
        let posts = posts(doc);
        assert_eq!(posts.len(), 4, "{posts:?}");
        // None chosen: no units, the other settings as before.
        assert!(posts[0].get("units").is_none(), "{}", posts[0]);
        assert_eq!(posts[0]["arcs"], json!(true), "{}", posts[0]);
        assert_eq!(posts[1]["units"], json!("millimetres"), "{}", posts[1]);
        assert_eq!(posts[2]["units"], json!("inches"), "{}", posts[2]);
        assert!(posts[3].get("units").is_none(), "{}", posts[3]);
        assert_eq!(posts[3]["arcs"], json!(false), "{}", posts[3]);
    };
    check(&doc);

    // The file writes the units only where they were chosen.
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let setups = file["cam"]["setups"].as_array().unwrap();
    assert!(setups[0]["post"].get("units").is_none(), "{}", setups[0]);
    assert_eq!(setups[1]["post"]["units"], json!("millimetres"));
    assert_eq!(setups[2]["post"]["units"], json!("inches"));
    check(&reopened(&doc));
}

#[test]
fn an_earlier_file_s_units_read_as_chosen() {
    let mut doc = part();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"machine": "mill"}}),
    );
    // An earlier version wrote the units of every setup.
    let mut older: Value = serde_json::from_str(&doc.to_json()).unwrap();
    older["cam"]["setups"][0]["post"]["units"] = json!("millimetres");
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let doc = Document::from_json(&older.to_string(), kernel).unwrap();
    assert_eq!(posts(&doc)[0]["units"], json!("millimetres"));
}

#[test]
fn an_edit_keeps_the_choice_unless_it_gives_the_post_settings_again() {
    let mut doc = part();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"machine": "mill", "post": {"units": "millimetres"}}}),
    );
    // Not touching the post settings keeps the chosen Millimeters.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"safe_height": 20}}),
    );
    assert_eq!(posts(&doc)[0]["units"], json!("millimetres"));
    // The post settings given again: their units as given.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"post": {"units": "inches"}}}),
    );
    assert_eq!(posts(&doc)[0]["units"], json!("inches"));
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"post": {"line_numbers": true}}}),
    );
    let post = &posts(&doc)[0];
    assert!(post.get("units").is_none(), "{post}");
    assert_eq!(post["line_numbers"], json!(true), "{post}");
    // Undone: Inches, chosen, again.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(posts(&doc)[0]["units"], json!("inches"));
}
