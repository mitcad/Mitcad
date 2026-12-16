// SPDX-License-Identifier: MIT
//! A setup's fixtures (FX2): bodies that hold the stock are never
//! machined, the tools are checked against them by Generate and Simulate,
//! no toolpath and no program changes with them, and what cannot be is
//! refused in words.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was taken: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A 40 x 30 x 10 part (F1.b0) and beside it a jaw 40 x 20 x `jaw` high,
/// its face on the part's (F2.b0), a setup on both (no bodies named) with
/// a facing whose passes run out over the jaw.
fn clamped(jaw: f64) -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 30],
             "length": 40, "width": 20, "height": jaw, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {"id": "mill", "machine": {
                "name": "Mill", "controller": "linuxcnc",
                "travel": {"min": [-800, -500, -400], "max": [0, 0, 0]},
                "spindle": {"min_rpm": 100, "max_rpm": 12000, "nose_diameter": 60, "nose_length": 80},
                "max_feed": 5000, "rapid_feed": 10000},
                "tools": {"tools": [{"number": 1, "shape": {"kind": "flat"}, "diameter": 6,
                    "flute_length": 18, "length": 60,
                    "cutting": {"spindle_rpm": 8000, "feed": 800, "plunge_feed": 200}}]}}},
            {"cmd": "cam_setup_add", "setup": {"bodies": ["F1.b0"],
                "stock": {"kind": "around_bodies", "top": 1}}},
            {"cmd": "cam_operation_add", "setup": 1,
             "operation": {"kind": {"type": "facing"}, "tool": 1, "depths": {"bottom": -1}}},
        ]),
    );
    doc
}

fn set(doc: &mut Document<MockKernel>, changes: Value) {
    command(
        doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": changes}),
    );
}

fn findings(doc: &mut Document<MockKernel>) -> Vec<(String, String)> {
    command(doc, json!({"cmd": "cam_generate", "setup": 1}))["setups"][0]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["kind"].as_str().unwrap().to_owned(),
                f["message"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn a_tool_in_a_fixture_is_told_by_generate_and_simulate_and_changes_no_program() {
    // A jaw 12 high stands 2 over the part's top: the facing runs into it.
    let mut doc = clamped(12.0);
    assert_eq!(findings(&mut doc), []);
    let setup = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "cam_setups"}))["setups"][0].clone()
    };
    let post = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "cam_post", "setup": 1}))["text"].clone()
    };
    let text = post(&doc);
    assert!(setup(&doc).get("fixtures").is_none());
    set(&mut doc, json!({"fixtures": ["F2.b0"]}));
    // The toolpath does not depend on it.
    assert_eq!(setup(&doc)["fixtures"], json!(["F2.b0"]));
    assert_eq!(
        setup(&doc)["operations"][0]["state"],
        json!("up_to_date"),
        "{}",
        setup(&doc)
    );
    let name = query(&doc, json!({"query": "cam_fixtures", "setup": 1}))["fixtures"][0]["name"]
        .as_str()
        .unwrap()
        .to_owned();
    let hit = format!("Facing 1: the cutter runs into the fixture {name}.");
    assert_eq!(findings(&mut doc), [("fixture".to_owned(), hit.clone())]);
    assert_eq!(post(&doc), text);
    let played = query(&doc, json!({"query": "cam_playback", "setup": 1}));
    let problems: Vec<&Value> = played["problems"]
        .as_array()
        .unwrap_or_else(|| panic!("{played}"))
        .iter()
        .filter(|p| p["kind"] == json!("fixture"))
        .collect();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0]["message"], json!(hit));
    assert_eq!(problems[0]["operation"], json!(2));

    // Level with the faced top it is only touched.
    let mut doc = clamped(10.0);
    set(&mut doc, json!({"fixtures": ["F2.b0"]}));
    assert_eq!(findings(&mut doc), []);
}

#[test]
fn a_fixture_is_not_machined_when_the_setup_names_no_bodies() {
    let mut doc = clamped(12.0);
    let work = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "cam_setups"}))["setups"][0]["work"].clone()
    };
    let named = work(&doc);
    set(&mut doc, json!({"bodies": []}));
    assert_ne!(work(&doc), named);
    set(&mut doc, json!({"fixtures": ["F2.b0"]}));
    assert_eq!(work(&doc), named);
}

#[test]
fn what_cannot_be_a_fixture_is_refused() {
    let mut doc = clamped(12.0);
    let edit = |changes: Value| json!({"cmd": "cam_setup_edit", "setup": 1, "changes": changes});
    let why = refused(&mut doc, edit(json!({"fixtures": ["F1.b0"]})));
    assert!(
        why.contains("is both a fixture and a body the setup machines"),
        "{why}"
    );
    let why = refused(
        &mut doc,
        edit(json!({"fixtures": ["F2.b0"], "stock": {"kind": "body", "body": "F2.b0"}})),
    );
    assert!(why.contains("is both a fixture"), "{why}");
    let why = refused(&mut doc, edit(json!({"fixtures": ["F9.b0"]})));
    assert!(
        why.contains("A fixture of the setup is not in the design"),
        "{why}"
    );
    // Gone later: nothing is made as if it were not there.
    set(&mut doc, json!({"fixtures": ["F2.b0"]}));
    command(&mut doc, json!({"cmd": "delete_feature", "uid": "F2"}));
    let made = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert_eq!(
        made["setups"][0]["error"],
        json!("A fixture of the setup is not in the design at the timeline marker."),
        "{made}"
    );
    // Cleared, it cuts again.
    set(&mut doc, json!({"fixtures": []}));
    assert_eq!(findings(&mut doc), []);
}

#[test]
fn the_work_zero_can_be_a_point_of_a_fixture() {
    let mut doc = clamped(12.0);
    set(
        &mut doc,
        json!({"fixtures": ["F2.b0"],
               "wcs": {"origin": {"kind": "point", "at": {"point": [0, 30, 12]}}}}),
    );
    let work = query(&doc, json!({"query": "cam_setups"}))["setups"][0]["work"].clone();
    assert_eq!(work["origin"], json!([0.0, 30.0, 12.0]));
}
