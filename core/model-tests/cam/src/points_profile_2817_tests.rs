// SPDX-License-Identifier: MIT
//! A lathe setup's points profile deleted (mitcad#2817, GitHub
//! mitcad/Mitcad#850) on the mock kernel, as the Browser's Delete edits
//! the setup: an unused profile goes in one undo step, the generated
//! toolpaths up to date, and Undo brings it back with its eye; a profile
//! that a Turn Roughing and a Turn Finishing follow stays, the refusal
//! naming the profile and both operations, the setup and the references
//! unchanged; one edit that takes a profile and a block of manual G-code
//! out keeps both changes; once its operations are gone the profile goes.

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

/// A step: Ø36 from the face to -6, out to Ø40, along to -10.
fn step_rows(diameter: f64) -> Value {
    json!([{"x": diameter, "z": 0}, {"x": diameter, "z": -6}, {"x": 40, "z": -6}, {"x": 40, "z": -10}])
}

/// The setup's profiles: Pin (1) followed, Spare (2) shown and Stub (3)
/// hidden, both unused.
fn profiles() -> Value {
    json!([
        {"id": 1, "name": "Pin", "points": step_rows(36.0)},
        {"id": 2, "name": "Spare", "points": step_rows(32.0)},
        {"id": 3, "name": "Stub", "points": step_rows(34.0), "visible": false}
    ])
}

/// One block of manual G-code at the program's start.
fn manual() -> Value {
    json!([{"name": "Bar pull", "text": "M5"}])
}

/// The lathe values with these profiles and blocks, as the Browser's
/// Delete writes them (the whole `lathe`).
fn lathe_values(profiles: Value, manual: Value) -> Value {
    let mut values = json!({"program_number": 2001, "profiles": profiles});
    if manual.as_array().is_some_and(|m| !m.is_empty()) {
        values["manual_code"] = manual;
    }
    values
}

/// A block 40 x 30 x 10 turned about the design's Z through its middle;
/// a Turn Roughing and a Turn Finishing that both follow Pin, and a Turn
/// Facing from the model; generated.
fn turned() -> (Document<MockKernel>, Vec<u64>) {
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
            "lathe": lathe_values(profiles(), manual())
        }}),
    );
    for operation in [
        json!({"kind": {"type": "turn_face"}, "tool": 1}),
        json!({"kind": {"type": "turn_rough", "side": "outside"}, "tool": 1, "stock_to_leave": 0.2,
               "turning": {"profile": 1}}),
        json!({"kind": {"type": "turn_finish", "side": "outside"}, "tool": 1,
               "turning": {"profile": 1}}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
    }
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let ids = operations(&doc)
        .iter()
        .map(|o| o["id"].as_u64().unwrap())
        .collect();
    assert_all_up_to_date(&doc, "generated");
    (doc, ids)
}

/// The first setup as the `cam_setups` query gives it.
fn setup(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_setups"}))["setups"][0].clone()
}

fn operations(doc: &Document<MockKernel>) -> Vec<Value> {
    setup(doc)["operations"].as_array().unwrap().clone()
}

/// The profiles' names, a hidden one marked so.
fn profile_names(doc: &Document<MockKernel>) -> Vec<String> {
    setup(doc)["lathe"]["profiles"]
        .as_array()
        .map(|all| {
            all.iter()
                .map(|p| {
                    let name = p["name"].as_str().unwrap().to_owned();
                    if p["visible"] == json!(false) {
                        format!("{name} hidden")
                    } else {
                        name
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn manual_names(doc: &Document<MockKernel>) -> Vec<String> {
    setup(doc)["lathe"]["manual_code"]
        .as_array()
        .map(|all| {
            all.iter()
                .map(|b| b["name"].as_str().unwrap().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn undo_depth(doc: &Document<MockKernel>) -> usize {
    doc.undo_depth()
}

fn assert_all_up_to_date(doc: &Document<MockKernel>, when: &str) {
    let states: Vec<String> = operations(doc)
        .iter()
        .map(|o| format!("{} {}", o["name"], o["state"]))
        .collect();
    assert!(
        operations(doc)
            .iter()
            .all(|o| o["state"] == json!("up_to_date")),
        "{when}: {states:?}"
    );
}

/// The setup's lathe values replaced, as the Browser's Delete writes them.
fn edit_lathe(doc: &mut Document<MockKernel>, values: Value) {
    command(
        doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"lathe": values}}),
    );
}

/// Spare (shown) and Stub (hidden), neither followed: each goes in one
/// undo step, the generated toolpaths (the facing from the model, the
/// roughing and the finish on Pin) up to date; Undo brings each back as
/// it was, Stub still hidden.
#[test]
fn an_unused_points_profile_is_deleted_in_one_undo_step() {
    let (mut doc, _) = turned();
    let all = profiles();
    let depth = undo_depth(&doc);

    // Spare out, as the Browser's Delete writes the setup's lathe values.
    edit_lathe(&mut doc, lathe_values(json!([all[0], all[2]]), manual()));
    assert_eq!(profile_names(&doc), ["Pin", "Stub hidden"]);
    assert_eq!(manual_names(&doc), ["Bar pull"]);
    assert_eq!(undo_depth(&doc), depth + 1);
    assert_all_up_to_date(&doc, "Spare deleted");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(profile_names(&doc), ["Pin", "Spare", "Stub hidden"]);
    assert_eq!(undo_depth(&doc), depth);
    assert_all_up_to_date(&doc, "Spare back");

    // Stub (hidden) out; Undo: hidden again.
    edit_lathe(&mut doc, lathe_values(json!([all[0], all[1]]), manual()));
    assert_eq!(profile_names(&doc), ["Pin", "Spare"]);
    assert_all_up_to_date(&doc, "Stub deleted");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(profile_names(&doc), ["Pin", "Spare", "Stub hidden"]);
    assert_eq!(
        setup(&doc)["lathe"]["profiles"][2]["visible"],
        json!(false),
        "{}",
        setup(&doc)
    );
    assert_all_up_to_date(&doc, "Stub back");
}

/// Pin, followed by the Turn Roughing and the Turn Finishing: an edit
/// without it is refused before anything changes, the message naming the
/// profile and both operations; alone or with an unused profile, with or
/// without the setup's other values. Once one operation follows it the
/// message names that one; once none does, it goes.
#[test]
fn a_points_profile_in_use_stays_and_its_operations_are_named() {
    let (mut doc, ids) = turned();
    let (roughing, finishing) = (ids[1], ids[2]);
    let all = profiles();
    let depth = undo_depth(&doc);
    let both = "Turn Roughing 1 and Turn Finishing 1 follow the points profile Pin: change their Geometry first.";

    for values in [
        lathe_values(json!([all[1], all[2]]), manual()),
        lathe_values(json!([all[2]]), json!([])),
        json!({"program_number": 2001}),
    ] {
        let message = refused(
            &mut doc,
            json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"lathe": values}}),
        );
        assert!(message.contains(both), "{message}");
        assert_eq!(profile_names(&doc), ["Pin", "Spare", "Stub hidden"]);
        assert_eq!(manual_names(&doc), ["Bar pull"]);
        assert_eq!(undo_depth(&doc), depth);
        for op in [roughing, finishing] {
            let followed = operations(&doc)
                .into_iter()
                .find(|o| o["id"] == json!(op))
                .unwrap();
            assert_eq!(followed["turning"]["profile"], json!(1), "{followed}");
        }
        assert_all_up_to_date(&doc, "refused");
    }

    // The roughing from the model: only the finish named.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": roughing, "changes": {"turning": null}}),
    );
    let message = refused(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"lathe":
            lathe_values(json!([all[1], all[2]]), manual())}}),
    );
    assert!(
        message.contains(
            "Turn Finishing 1 follows the points profile Pin: change its Geometry first."
        ),
        "{message}"
    );

    // The finish deleted: nothing follows Pin, it goes.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_delete", "operation": finishing}),
    );
    edit_lathe(&mut doc, lathe_values(json!([all[1], all[2]]), manual()));
    assert_eq!(profile_names(&doc), ["Spare", "Stub hidden"]);
}

/// One edit takes Spare and the block of manual G-code out (the Browser's
/// Delete of both rows in one selection): both changes stay, one undo
/// step, the toolpaths up to date as far as the profiles go; Undo brings
/// both back.
#[test]
fn a_profile_and_manual_g_code_deleted_together_both_go() {
    let (mut doc, _) = turned();
    let all = profiles();
    let depth = undo_depth(&doc);
    edit_lathe(&mut doc, lathe_values(json!([all[0], all[2]]), json!([])));
    assert_eq!(profile_names(&doc), ["Pin", "Stub hidden"]);
    assert!(manual_names(&doc).is_empty(), "{}", setup(&doc));
    assert_eq!(undo_depth(&doc), depth + 1);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(profile_names(&doc), ["Pin", "Spare", "Stub hidden"]);
    assert_eq!(manual_names(&doc), ["Bar pull"]);
    assert_eq!(undo_depth(&doc), depth);
}
