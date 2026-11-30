// SPDX-License-Identifier: MIT
//! A lathe setup's points profiles copied and shown (mitcad#2767, GitHub
//! mitcad/Mitcad#850) on the mock kernel: an operation's toolpath depends
//! only on the profile it follows, so a copy (a new profile with the same
//! rows), another profile's edit or a rename leaves the generated
//! toolpaths up to date, and editing the followed profile's rows puts its
//! operations out of date. The profile's eye (`visible`) is display state,
//! kept in the file only when off, shown for designs without it.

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

/// A two-axis lathe on a Fanuc control with a turning tool (1).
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
             "diameter": 20, "flute_length": 3, "length": 30}
        ]}
    })
}

/// A block 40 x 30 x 10 turned about the design's Z through its middle,
/// the stock 2 mm over its radius; a roughing (0.2 left) and a finish of
/// the outside, both from the model.
fn turned() -> Document<MockKernel> {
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
        json!({"cmd": "cam_machine_put", "machine": lathe()}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {
            "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5},
            "lathe": {"program_number": 2001}
        }}),
    );
    for operation in [
        json!({"kind": {"type": "turn_rough", "side": "outside"}, "tool": 1, "stock_to_leave": 0.2}),
        json!({"kind": {"type": "turn_finish", "side": "outside"}, "tool": 1}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
    }
    doc
}

/// A step: Ø36 from the face to -6, out to Ø40, along to -10.
fn step_rows(diameter: f64) -> Value {
    json!([{"x": diameter, "z": 0}, {"x": diameter, "z": -6}, {"x": 40, "z": -6}, {"x": 40, "z": -10}])
}

/// The first setup's lathe values with these profiles.
fn set_profiles(doc: &mut Document<MockKernel>, profiles: Value) {
    command(
        doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"lathe": {
            "program_number": 2001, "profiles": profiles}}}),
    );
}

/// The first setup as the `cam_setups` query gives it.
fn setup(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_setups"}))["setups"][0].clone()
}

/// The first setup's operations: (id, state).
fn states(doc: &Document<MockKernel>) -> Vec<(u64, String)> {
    setup(doc)["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            (
                o["id"].as_u64().unwrap(),
                o["state"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn state_of(doc: &Document<MockKernel>, id: u64) -> String {
    states(doc)
        .into_iter()
        .find(|(o, _)| *o == id)
        .map(|(_, s)| s)
        .unwrap_or_else(|| panic!("no operation {id}: {:?}", states(doc)))
}

/// The roughing follows "Step" (1), the finish the model; both generated.
fn generated_on_step() -> (Document<MockKernel>, u64, u64) {
    let mut doc = turned();
    let ids: Vec<u64> = states(&doc).into_iter().map(|(id, _)| id).collect();
    let (roughing, finishing) = (ids[0], ids[1]);
    set_profiles(
        &mut doc,
        json!([{"id": 1, "name": "Step", "points": step_rows(36.0)}]),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": roughing, "changes": {
            "turning": {"profile": 1}}}),
    );
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert!(
        states(&doc).iter().all(|(_, s)| s == "up_to_date"),
        "{:?}",
        states(&doc)
    );
    (doc, roughing, finishing)
}

/// Saved as a new profile: the copy is added with the same rows under a
/// new id and name, the original and the operation's choice stay, and
/// the toolpaths generated before stay up to date. Renaming the followed
/// profile or editing the copy's rows leaves them so too; editing the
/// followed profile's rows puts the roughing out of date, not the finish
/// from the model.
#[test]
fn a_copy_of_a_points_profile_leaves_the_toolpaths_up_to_date() {
    let (mut doc, roughing, finishing) = generated_on_step();
    let original = setup(&doc)["lathe"]["profiles"][0].clone();

    // The copy, as Points Profile's Save as a new profile writes it.
    set_profiles(
        &mut doc,
        json!([
            {"id": 1, "name": "Step", "points": step_rows(36.0)},
            {"id": 2, "name": "Step copy", "points": step_rows(36.0)}
        ]),
    );
    let after = setup(&doc);
    assert_eq!(after["lathe"]["profiles"][0], original, "{after}");
    assert_eq!(
        after["lathe"]["profiles"][1]["name"],
        json!("Step copy"),
        "{after}"
    );
    let rough = after["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == json!(roughing))
        .unwrap()
        .clone();
    assert_eq!(rough["turning"]["profile"], json!(1), "{rough}");
    assert!(
        states(&doc).iter().all(|(_, s)| s == "up_to_date"),
        "a copy: {:?}",
        states(&doc)
    );

    // The copy's rows changed, the original renamed: still up to date.
    set_profiles(
        &mut doc,
        json!([
            {"id": 1, "name": "Pin", "points": step_rows(36.0)},
            {"id": 2, "name": "Step copy", "points": step_rows(32.0)}
        ]),
    );
    assert!(
        states(&doc).iter().all(|(_, s)| s == "up_to_date"),
        "the copy edited, the original renamed: {:?}",
        states(&doc)
    );

    // The followed profile's rows changed: its roughing out of date, the
    // finish from the model not.
    set_profiles(
        &mut doc,
        json!([
            {"id": 1, "name": "Pin", "points": step_rows(34.0)},
            {"id": 2, "name": "Step copy", "points": step_rows(32.0)}
        ]),
    );
    assert_eq!(state_of(&doc, roughing), "out_of_date");
    assert_eq!(state_of(&doc, finishing), "up_to_date");

    // A row's value through a parameter counts as it evaluates: the
    // parameter changed, the roughing out of date again after a generate.
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "d", "value": 34}),
    );
    let mut rows = step_rows(34.0);
    rows[0]["x"] = json!("d");
    rows[1]["x"] = json!("d");
    set_profiles(&mut doc, json!([{"id": 1, "name": "Pin", "points": rows}]));
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert_eq!(state_of(&doc, roughing), "up_to_date");
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "d", "value": 33}),
    );
    assert_eq!(state_of(&doc, roughing), "out_of_date");
}

/// The eye: hiding a profile writes its `visible` false, showing it takes
/// the key out again; neither puts a toolpath out of date; the hidden eye
/// is kept through a save, and a design written without the key opens
/// with the profile shown.
#[test]
fn a_points_profiles_eye_is_display_state() {
    let (mut doc, _, _) = generated_on_step();
    let profile = |doc: &Document<MockKernel>| setup(doc)["lathe"]["profiles"][0].clone();
    assert!(profile(&doc).get("visible").is_none(), "{}", profile(&doc));

    set_profiles(
        &mut doc,
        json!([{"id": 1, "name": "Step", "points": step_rows(36.0), "visible": false}]),
    );
    assert_eq!(profile(&doc)["visible"], json!(false));
    assert!(
        states(&doc).iter().all(|(_, s)| s == "up_to_date"),
        "hidden: {:?}",
        states(&doc)
    );

    // Kept through a save, the toolpaths still up to date.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["cam"]["setups"][0]["lathe"]["profiles"][0]["visible"],
        json!(false),
        "{file}"
    );
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(profile(&reopened)["visible"], json!(false));
    assert!(
        states(&reopened).iter().all(|(_, s)| s == "up_to_date"),
        "reopened: {:?}",
        states(&reopened)
    );

    // Shown again: the key out, still up to date.
    set_profiles(
        &mut reopened,
        json!([{"id": 1, "name": "Step", "points": step_rows(36.0), "visible": true}]),
    );
    assert!(
        profile(&reopened).get("visible").is_none(),
        "{}",
        profile(&reopened)
    );
    assert!(
        states(&reopened).iter().all(|(_, s)| s == "up_to_date"),
        "shown: {:?}",
        states(&reopened)
    );

    // An older design without the key: shown (were it hidden, the query
    // would give `visible: false`), up to date.
    let mut older = file.clone();
    older["cam"]["setups"][0]["lathe"]["profiles"][0]
        .as_object_mut()
        .unwrap()
        .remove("visible");
    let mut old = Document::from_json(&older.to_string(), MockKernel::default()).unwrap();
    old.recompute();
    assert!(profile(&old).get("visible").is_none(), "{}", profile(&old));
    assert!(
        states(&old).iter().all(|(_, s)| s == "up_to_date"),
        "older: {:?}",
        states(&old)
    );
}
