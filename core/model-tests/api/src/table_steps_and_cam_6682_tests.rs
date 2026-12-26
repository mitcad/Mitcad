// SPDX-License-Identifier: MIT
//! Explode steps and CAM values that look values up in a table of the
//! design (mitcad#6682), with the mock kernel: a rename of the table or of
//! a column is followed in the rename's undo step, and the delete of a
//! table, or of a column, that only such a value reads is refused naming
//! the explode view, the setup or the operation.
//!
//! The design: a 10 x 10 x 5 block in a component Lid (F1, F2), a 40 x 30
//! x 10 block of the design's own (F3, F4) with a 12 x 10 pocket's outline
//! (F5), and tables with one row, `Rise` 20 mm and `Turn` 45 deg. Explode1
//! moves the lid up by twice the rise and turns it by the turn; Pocket 1 of
//! Setup 1 goes an eighth of the rise deep.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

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

fn table(name: &str, rise_column: &str, rise: f64) -> Value {
    json!({"cmd": "set_table", "name": name, "table": {
        "columns": [{"name": rise_column, "unit": "mm"}, {"name": "Turn", "unit": "deg"}],
        "rows": [[rise, 45]]}})
}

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

/// The design with the step's values read from the table `step_table` and
/// the operation's from `cam_table`: the document and the operation's id.
fn design(step_table: &str, cam_table: &str) -> (Document<MockKernel>, Value) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "create_component", "name": "Lid", "activate": true},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 10, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude",
                "profiles": [{"sketch": "F1", "region": REGION}],
                "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
            {"cmd": "activate_component", "component": "C0"},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude",
                "profiles": [{"sketch": "F3", "region": REGION}],
                "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [10, 10], "width": 12, "height": 10},
            table(step_table, "Rise", 20.0),
            table(cam_table, "Rise", 20.0),
            {"cmd": "add_explode_view", "steps": [
                {"occurrences": ["Lid:1"], "direction": "z",
                 "distance": format!("2 * INDEX({step_table}.Rise; 1)")},
                {"occurrences": ["Lid:1"], "axis": "z",
                 "angle": format!("INDEX({step_table}.Turn; 1)")},
            ]},
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {"bodies": ["F4.b0"],
                "stock": {"kind": "around_bodies", "top": 1}}},
        ]),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "pocket"}, "tool": 1,
            "inputs": [{"kind": "region", "sketch": "F5", "region": REGION}],
            "depths": {"bottom": format!("-INDEX({cam_table}.Rise; 1) / 8")}}}),
    );
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    (doc, added["operation"].clone())
}

/// The distance, the angle and the pocket's floor as they are typed.
fn typed(doc: &Document<MockKernel>) -> [Value; 3] {
    let views = query(doc, json!({"query": "explode_views"}));
    let steps = &views[0]["steps"];
    [
        steps[0]["distance"].clone(),
        steps[1]["angle"].clone(),
        operation(doc)["depths"]["bottom"].clone(),
    ]
}

fn operation(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0].clone()
}

/// The steps move the lid 40 mm and turn it 45 degrees, and the pocket goes
/// 2.5 mm deep, its toolpath up to date.
fn assert_works(doc: &Document<MockKernel>) {
    assert_moves(doc, 40.0);
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let floor = paths["operations"][0]["bounds"][0][2].as_f64();
    assert!(floor.is_some_and(|z| (z + 2.5).abs() < 1e-9), "{paths}");
    assert_eq!(operation(doc)["state"], json!("up_to_date"));
}

fn assert_moves(doc: &Document<MockKernel>, distance: f64) {
    let state = query(doc, json!({"query": "explode_view", "name": "Explode1"}));
    assert_eq!(state["warnings"], json!([]), "{state}");
    let moved = state["steps"][0]["distance"].as_f64().unwrap();
    let turned = state["steps"][1]["angle_degrees"].as_f64().unwrap();
    assert!(
        (moved - distance).abs() < 1e-9 && (turned - 45.0).abs() < 1e-9,
        "{state}"
    );
}

#[test]
fn a_renamed_table_and_column_are_renamed_in_the_values() {
    let (mut doc, _) = design("Gaps", "Gaps");
    assert_works(&doc);
    let before = doc.to_json();

    command(
        &mut doc,
        json!({"cmd": "rename_table", "name": "Gaps", "new_name": "Clearances"}),
    );
    assert_eq!(
        typed(&doc),
        [
            json!("2 * INDEX(Clearances.Rise; 1)"),
            json!("INDEX(Clearances.Turn; 1)"),
            json!("-INDEX(Clearances.Rise; 1) / 8"),
        ]
    );
    assert_works(&doc);
    let table_renamed = doc.to_json();

    command(
        &mut doc,
        json!({"cmd": "rename_table_column", "table": "Clearances", "name": "Rise", "new_name": "Lift"}),
    );
    assert_eq!(
        typed(&doc),
        [
            json!("2 * INDEX(Clearances.Lift; 1)"),
            json!("INDEX(Clearances.Turn; 1)"),
            json!("-INDEX(Clearances.Lift; 1) / 8"),
        ]
    );
    assert_works(&doc);

    // The step still follows the table.
    command(&mut doc, table("Clearances", "Lift", 15.0));
    assert_moves(&doc, 30.0);
    command(&mut doc, json!({"cmd": "undo"}));

    // Each rename is one undo step with its values.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), table_renamed);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);
    assert_eq!(
        typed(&doc),
        [
            json!("2 * INDEX(Gaps.Rise; 1)"),
            json!("INDEX(Gaps.Turn; 1)"),
            json!("-INDEX(Gaps.Rise; 1) / 8"),
        ]
    );
    assert_works(&doc);
}

#[test]
fn a_table_only_a_step_or_an_operation_reads_is_not_deleted() {
    let (mut doc, operation) = design("Gaps", "Cuts");
    let delete = |name: &str| json!({"cmd": "delete_table", "name": name});
    let message = refused(&mut doc, delete("Gaps"));
    assert!(
        message.ends_with("table Gaps is used by the explode view Explode1"),
        "{message}"
    );
    let message = refused(&mut doc, delete("Cuts"));
    assert!(
        message.ends_with("table Cuts is used by the CAM operation Pocket 1 of Setup 1"),
        "{message}"
    );

    // Nor is a column they read left out of its table.
    let without_rise = |name: &str| {
        json!({"cmd": "set_table", "name": name, "table": {
            "columns": [{"name": "Turn", "unit": "deg"}], "rows": [[45]]}})
    };
    let message = refused(&mut doc, without_rise("Gaps"));
    assert!(
        message.ends_with("column Gaps.Rise is used by the explode view Explode1"),
        "{message}"
    );
    let message = refused(&mut doc, without_rise("Cuts"));
    assert!(
        message.ends_with("column Cuts.Rise is used by the CAM operation Pocket 1 of Setup 1"),
        "{message}"
    );
    assert_works(&doc);

    // Once nothing reads them, both go.
    command(
        &mut doc,
        json!([
            {"cmd": "edit_explode_view", "name": "Explode1", "step": 0, "set": {"distance": "40 mm"}},
            {"cmd": "edit_explode_view", "name": "Explode1", "step": 1, "set": {"angle": "45 deg"}},
            {"cmd": "cam_operation_edit", "operation": operation, "changes": {"depths": {"bottom": -2.5}}},
        ]),
    );
    command(&mut doc, delete("Gaps"));
    command(&mut doc, delete("Cuts"));
    assert_works(&doc);
}

#[test]
fn a_setup_s_own_values_and_pattern_spacings_count_too() {
    let (mut doc, operation) = design("Gaps", "Cuts");
    command(
        &mut doc,
        json!([
            {"cmd": "set_table", "name": "Plates", "table": {
                "columns": [{"name": "Pitch", "unit": "mm"}], "rows": [[60]]}},
            {"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": [
                {"name": "Row", "operations": [operation],
                 "kind": {"type": "linear", "count": 2, "spacing": "INDEX(Plates.Pitch; 1)"}}]}},
            {"cmd": "cam_generate", "setup": 1},
        ]),
    );
    let setup = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "cam_setups"}))["setups"][0].clone()
    };
    assert_eq!(setup(&doc)["patterns"][0]["spacings"], json!([60.0]));
    let message = refused(&mut doc, json!({"cmd": "delete_table", "name": "Plates"}));
    assert!(
        message.ends_with("table Plates is used by the CAM setup Setup 1"),
        "{message}"
    );
    command(
        &mut doc,
        json!([
            {"cmd": "rename_table", "name": "Plates", "new_name": "Sheets"},
            {"cmd": "rename_table_column", "table": "Sheets", "name": "Pitch", "new_name": "Step"},
        ]),
    );
    let pattern = &setup(&doc)["patterns"][0];
    assert_eq!(
        pattern["kind"]["spacing"],
        json!("INDEX(Sheets.Step; 1)"),
        "{pattern}"
    );
    assert_eq!(pattern["spacings"], json!([60.0]), "{pattern}");
    assert_works(&doc);

    command(
        &mut doc,
        json!([
            {"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": [],
                "safe_height": "INDEX(Sheets.Step; 1) / 4"}},
            {"cmd": "rename_table", "name": "Sheets", "new_name": "Plates"},
        ]),
    );
    assert_eq!(
        setup(&doc)["safe_height"],
        json!("INDEX(Plates.Step; 1) / 4")
    );
    let message = refused(&mut doc, json!({"cmd": "delete_table", "name": "Plates"}));
    assert!(
        message.ends_with("table Plates is used by the CAM setup Setup 1"),
        "{message}"
    );
}
