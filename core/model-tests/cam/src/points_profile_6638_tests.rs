// SPDX-License-Identifier: MIT
//! A turning operation that follows a points profile, put into another
//! lathe setup (mitcad#6638), on the mock kernel. The profiles' ids are
//! each setup's own: First's Pin and Second's Stub are both 1. An operation
//! that follows Pin, pasted, duplicated or moved into Second, follows none
//! there and the answer names it (`needs_picks`), also into a setup without
//! profiles; in its own setup it keeps following Pin. A whole setup pasted
//! brings its profiles, and its operations keep following them. The same
//! between two designs.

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

/// A two-axis lathe with a turning tool (1).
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

/// A lathe setup with one points profile of id 1, a step of `diameter`;
/// without a profile when none is named.
fn add_setup(doc: &mut Document<MockKernel>, name: &str, profile: Option<(&str, f64)>) {
    let profiles: Vec<Value> = profile
        .iter()
        .map(|(name, diameter)| {
            json!({"id": 1, "name": name, "points": [
                {"x": diameter, "z": 0}, {"x": diameter, "z": -6}, {"x": 40, "z": -6}, {"x": 40, "z": -10}]})
        })
        .collect();
    command(
        doc,
        json!({"cmd": "cam_setup_add", "setup": {
            "name": name, "machine": "lathe",
            "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5},
            "lathe": {"program_number": 2001, "profiles": profiles}}}),
    );
}

/// A block turned about the design's Z in three setups: First, whose
/// profile 1 is Pin, Second, whose profile 1 is Stub, and Bare without
/// one. Finish, a Turn Finishing down to Z-7.5 in First, follows Pin.
/// Returns its id.
fn turned() -> (Document<MockKernel>, Value) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": lathe()},
        ]),
    );
    add_setup(&mut doc, "First", Some(("Pin", 36.0)));
    add_setup(&mut doc, "Second", Some(("Stub", 32.0)));
    add_setup(&mut doc, "Bare", None);
    let finish = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": "First", "operation": {
            "name": "Finish", "kind": {"type": "turn_finish", "side": "outside"}, "tool": 1,
            "turning": {"profile": 1, "limit_to": -7.5}}}),
    )["operation"]
        .clone();
    (doc, finish)
}

/// A setup as `cam_setups` gives it, by its name.
fn setup(doc: &Document<MockKernel>, name: &str) -> Value {
    query(doc, json!({"query": "cam_setups"}))["setups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == json!(name))
        .unwrap_or_else(|| panic!("no setup {name}"))
        .clone()
}

/// The operations of a setup: each one's name and the points profile it
/// follows. Every one keeps its limit.
fn follows(doc: &Document<MockKernel>, name: &str) -> Vec<(String, Option<u64>)> {
    setup(doc, name)["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|op| {
            assert_eq!(op["turning"]["limit_to"], json!(-7.5), "{op}");
            (
                op["name"].as_str().unwrap().to_owned(),
                op["turning"]["profile"].as_u64(),
            )
        })
        .collect()
}

fn one(name: &str, profile: Option<u64>) -> Vec<(String, Option<u64>)> {
    vec![(name.to_owned(), profile)]
}

#[test]
fn an_operation_pasted_into_another_setup_follows_no_points_profile_and_is_named() {
    let (mut doc, finish) = turned();
    // Second has a profile of the same id, Bare has none.
    for target in ["Second", "Bare"] {
        let depth = doc.undo_depth();
        let pasted = command(
            &mut doc,
            json!({"cmd": "cam_operations_paste", "setup": target, "operations": [finish]}),
        );
        assert_eq!(pasted["needs_picks"], json!(["Finish (2)"]), "{pasted}");
        for nothing in ["follows_none", "needs_tabs", "left_out"] {
            assert_eq!(pasted[nothing], json!([]), "{pasted}");
        }
        assert_eq!(follows(&doc, target), one("Finish (2)", None), "{target}");
        assert_eq!(follows(&doc, "First"), one("Finish", Some(1)), "{target}");
        assert_eq!(doc.undo_depth(), depth + 1);
        command(&mut doc, json!({"cmd": "undo"}));

        // Duplicate into it: the same.
        command(
            &mut doc,
            json!({"cmd": "cam_operation_duplicate", "operation": finish, "setup": target}),
        );
        assert_eq!(follows(&doc, target), one("Finish (2)", None), "{target}");
        command(&mut doc, json!({"cmd": "undo"}));
    }

    // Beside its original it follows the same profile.
    let pasted = command(
        &mut doc,
        json!({"cmd": "cam_operations_paste", "setup": "First", "operations": [finish]}),
    );
    assert_eq!(pasted["needs_picks"], json!([]), "{pasted}");
    assert_eq!(
        follows(&doc, "First"),
        [
            ("Finish".to_owned(), Some(1)),
            ("Finish (2)".to_owned(), Some(1))
        ]
    );
}

#[test]
fn an_operation_moved_into_another_setup_follows_no_points_profile_and_is_named() {
    let (mut doc, finish) = turned();
    for target in ["Second", "Bare"] {
        let depth = doc.undo_depth();
        let moved = command(
            &mut doc,
            json!({"cmd": "cam_operation_move", "operation": finish, "setup": target, "index": 0}),
        );
        assert_eq!(moved["needs_picks"], json!(["Finish"]), "{target}");
        assert!(follows(&doc, "First").is_empty(), "{target}");
        assert_eq!(follows(&doc, target), one("Finish", None), "{target}");
        // Back in one undo step, following Pin again.
        assert_eq!(doc.undo_depth(), depth + 1);
        command(&mut doc, json!({"cmd": "undo"}));
        assert_eq!(follows(&doc, "First"), one("Finish", Some(1)), "{target}");
        assert!(follows(&doc, target).is_empty(), "{target}");
    }

    // Within its setup it keeps its profile, the setup named or not.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_duplicate", "operation": finish}),
    );
    for (place, index) in [(json!({"setup": "First"}), 1), (json!({}), 0)] {
        let mut ask = json!({"cmd": "cam_operation_move", "operation": finish, "index": index});
        if let Some(setup) = place.get("setup") {
            ask["setup"] = setup.clone();
        }
        let moved = command(&mut doc, ask);
        assert_eq!(moved["needs_picks"], json!([]), "{place}");
        let now = follows(&doc, "First");
        assert_eq!(now[index], ("Finish".to_owned(), Some(1)), "{place}");
        assert_eq!(now.len(), 2, "{place}");
    }
}

#[test]
fn a_whole_setup_pasted_keeps_its_points_profiles_and_what_follows_them() {
    let (mut doc, _) = turned();
    let pasted = command(
        &mut doc,
        json!({"cmd": "cam_setup_paste", "setup": "First", "name": "Copy"}),
    );
    assert_eq!(pasted["needs_picks"], json!([]), "{pasted}");
    assert_eq!(follows(&doc, "Copy"), one("Finish (2)", Some(1)));
    let copied = setup(&doc, "First");
    assert_eq!(
        setup(&doc, "Copy")["lathe"]["profiles"],
        copied["lathe"]["profiles"]
    );

    // Into another design: the operation alone follows none, with its
    // setup it follows the setup's profile.
    let (mut other, own) = turned();
    command(
        &mut other,
        json!({"cmd": "cam_operation_delete", "operation": own}),
    );
    let pasted = command(
        &mut other,
        json!({"cmd": "cam_operations_paste", "setup": "Second", "copied": copied["operations"]}),
    );
    assert_eq!(pasted["needs_picks"], json!(["Finish"]), "{pasted}");
    assert_eq!(follows(&other, "Second"), one("Finish", None));
    let pasted = command(
        &mut other,
        json!({"cmd": "cam_setup_paste", "copied": copied, "name": "Brought"}),
    );
    assert_eq!(pasted["needs_picks"], json!([]), "{pasted}");
    assert_eq!(follows(&other, "Brought"), one("Finish (2)", Some(1)));
}
