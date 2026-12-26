// SPDX-License-Identifier: MIT
//! Hole Selection on Drill (H1b): the plate of `holes_h1a_tests` without
//! its boss, the kernel testing points (so every hole is known open from
//! the top). Same Diameter as a picked hole, a Diameter Range without
//! picks, Only Same Hole Depth / Z Top, partial holes only when asked,
//! never a hole under material, found again when the model changes.

use super::*;

const SMALL_A: &str = "F2:side0";

fn open_plate() -> Document<MockKernel> {
    let doc = plate_with(false);
    doc.kernel().copies_by_bounds.set(true);
    doc
}

fn drill(inputs: &[&str], holes: Value) -> Value {
    let inputs: Vec<Value> = inputs
        .iter()
        .map(|f| json!({"kind": "point", "at": {"body": "F1.b0", "face": f}}))
        .collect();
    json!({"name": "Holes", "kind": {"type": "drill", "holes": holes}, "tool": 2,
           "inputs": inputs, "depths": {"bottom": -11}})
}

fn add(doc: &mut Document<MockKernel>, operation: Value) {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    );
}

/// The setup's first operation edited with `changes`.
fn edit(doc: &mut Document<MockKernel>, changes: Value) {
    let id = first(doc);
    command(
        doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": changes}),
    );
}

/// The setup's first operation's id.
fn first(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0]["id"].clone()
}

/// The ids (`cam_holes`' order) of the holes the setup's first operation
/// drills: picked, then added; or the refusal.
fn drilled(doc: &Document<MockKernel>) -> Value {
    let id =
        query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0]["id"].clone();
    query(
        doc,
        json!({"query": "cam_holes", "setup": 1, "operation": id}),
    )["drilled"]
        .clone()
}

/// The hole centres the post drills (the XY of each rapid down to the
/// retract height before a feed), sorted.
fn posted_holes(doc: &mut Document<MockKernel>) -> Vec<[i64; 2]> {
    command(doc, json!({"cmd": "cam_generate"}));
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let mut at: Vec<[i64; 2]> = Vec::new();
    for op in paths["operations"].as_array().unwrap() {
        assert!(op.get("error").is_none(), "{op}");
        for m in op["toolpath"]["moves"].as_array().unwrap() {
            if m["kind"] == json!("line") || m["type"] == json!("line") {
                let p = &m["to"];
                let xy = [
                    p[0].as_f64().unwrap().round() as i64,
                    p[1].as_f64().unwrap().round() as i64,
                ];
                if !at.contains(&xy) {
                    at.push(xy);
                }
            }
        }
    }
    at.sort();
    at
}

#[test]
fn same_diameter_adds_the_other_hole_of_the_picked_ones_diameter() {
    let mut doc = open_plate();
    add(
        &mut doc,
        drill(&[SMALL_A], json!({"mode": "same_diameter"})),
    );
    // 0 the half hole, 1 and 2 the Ø5 holes, 3 the counterbore, 4 the Ø8.
    assert_eq!(drilled(&doc), json!({"picked": [1], "added": [2]}));
    assert_eq!(posted_holes(&mut doc), [[10, 10], [50, 10]]);
}

#[test]
fn a_diameter_range_needs_no_pick_and_partial_holes_only_when_asked() {
    let mut doc = open_plate();
    add(
        &mut doc,
        drill(&[], json!({"mode": "diameter_range", "min": 3, "max": 6})),
    );
    assert_eq!(drilled(&doc), json!({"picked": [], "added": [1, 2, 3]}));
    edit(
        &mut doc,
        json!({"kind": {"type": "drill",
               "holes": {"mode": "diameter_range", "min": 3, "max": 6, "partial": true}}}),
    );
    assert_eq!(drilled(&doc), json!({"picked": [], "added": [0, 1, 2, 3]}));
    // A range in inches, as any length.
    edit(
        &mut doc,
        json!({"kind": {"type": "drill",
               "holes": {"mode": "diameter_range", "min": "0.3 in", "max": "0.32 in"}}}),
    );
    // The Ø8 is 6 deep (its drill point 1.5 below with the 5 mm drill):
    // Bottom -11 would drill it deeper; -7.5 is the drill's own point.
    let refusal = drilled(&doc)["error"].as_str().unwrap().to_owned();
    // The person reads no coordinates; the hole is the refusal's place and
    // its X and Y are in the detail for agents and the log (mitcad#6495).
    let refusal = mitcad_model::notice::FeatureError::from_text(&refusal);
    assert_eq!(
        refusal.message,
        "Hole Selection found a hole 6 mm deep: the drilling's Bottom goes deeper. Tick Only Same Hole Depth, or set the Bottom."
    );
    assert_eq!(
        refusal.agent_text(),
        "Hole Selection found a hole 6 mm deep at X45 Y30: the drilling's Bottom goes deeper. Tick Only Same Hole Depth, or set the Bottom."
    );
    assert_eq!(refusal.places.len(), 1, "{:?}", refusal.places);
    // Its fix (idea A1): the deepest Bottom the hole takes, -7.5.
    assert_eq!(drilled(&doc)["fix"], json!({"bottom": -7.5}));
    edit(&mut doc, json!({"depths": {"bottom": -7.5}}));
    assert_eq!(drilled(&doc), json!({"picked": [], "added": [4]}));
    edit(&mut doc, json!({"depths": {"bottom": -7.6}}));
    assert!(drilled(&doc)["error"].is_string());
}

#[test]
fn only_same_depth_and_top_compare_with_a_picked_hole() {
    let mut doc = open_plate();
    add(
        &mut doc,
        drill(
            &[],
            json!({"mode": "diameter_range", "max": 10, "same_depth": true}),
        ),
    );
    assert!(
        drilled(&doc)["error"]
            .as_str()
            .unwrap()
            .contains("pick a hole's wall"),
        "{}",
        drilled(&doc)
    );
    edit(
        &mut doc,
        json!({"inputs": [
               {"kind": "point", "at": {"body": "F1.b0", "face": "F6:side0"}}]}),
    );
    // Only the Ø8 is 6 deep.
    assert_eq!(drilled(&doc), json!({"picked": [4], "added": []}));
    edit(
        &mut doc,
        json!({
               "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": SMALL_A}}],
               "kind": {"type": "drill", "holes": {"mode": "diameter_range", "max": 10, "same_top": true}}}),
    );
    // With the Ø8 blind hole: Bottom -11 refused, -6 drills them all
    // (the through holes not through: the user's Bottom).
    assert!(drilled(&doc)["error"].as_str().unwrap().contains("X45 Y30"));
    edit(&mut doc, json!({"depths": {"bottom": -6}}));
    assert_eq!(drilled(&doc), json!({"picked": [1], "added": [2, 3, 4]}));
    // Generate refuses Same Diameter with nothing picked, saying why.
    edit(
        &mut doc,
        json!({"inputs": [],
               "kind": {"type": "drill", "holes": {"mode": "same_diameter"}}}),
    );
    command(&mut doc, json!({"cmd": "cam_generate"}));
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    assert!(
        paths["operations"][0]["error"]
            .as_str()
            .unwrap()
            .contains("Same Diameter takes"),
        "{paths:#}"
    );
}

/// From below the Ø8 hole is under material, and without the point test
/// no hole under the boss's top is known to be open: neither is added.
#[test]
fn never_a_hole_under_material_or_not_known_open() {
    let mut doc = open_plate();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"wcs": {"flip_z": true}}}),
    );
    add(
        &mut doc,
        drill(&[], json!({"mode": "diameter_range", "min": 7, "max": 9})),
    );
    assert_eq!(drilled(&doc), json!({"picked": [], "added": []}));
    let mut doc = plate();
    add(
        &mut doc,
        drill(&[], json!({"mode": "diameter_range", "min": 3, "max": 9})),
    );
    assert_eq!(drilled(&doc), json!({"picked": [], "added": []}));
}

/// A new hole of the diameter is found: the drilling is out of date and
/// drills it when generated again.
#[test]
fn a_new_hole_in_the_model_is_found_again() {
    let mut doc = open_plate();
    add(
        &mut doc,
        drill(&[SMALL_A], json!({"mode": "same_diameter"})),
    );
    assert_eq!(posted_holes(&mut doc), [[10, 10], [50, 10]]);
    assert_eq!(states(&doc), ["up_to_date"]);
    wall(
        doc.kernel(),
        "F9:side0",
        [30.0, 10.0, 0.0],
        [0.0, 0.0, 1.0],
        5.0,
        10.0,
        true,
        1.0,
    );
    command(&mut doc, cut([30.0, 10.0], 0.0, 5.0, 10.0, "cut"));
    assert_eq!(states(&doc), ["out_of_date"]);
    assert_eq!(posted_holes(&mut doc), [[10, 10], [30, 10], [50, 10]]);
}

#[test]
fn checks_of_the_rule() {
    let mut doc = open_plate();
    let refused = |doc: &mut Document<MockKernel>, holes: Value| {
        super::super::refused(
            doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": drill(&[SMALL_A], holes)}),
        )
    };
    assert!(
        refused(&mut doc, json!({"mode": "same_diameter", "min": 3}))
            .contains("leave the diameters out")
    );
    assert!(
        refused(&mut doc, json!({"mode": "diameter_range"}))
            .contains("needs a smallest or a largest")
    );
    assert!(
        refused(
            &mut doc,
            json!({"mode": "diameter_range", "max": 5, "colour": 1})
        )
        .contains("unknown field")
    );
    add(
        &mut doc,
        drill(&[], json!({"mode": "diameter_range", "min": 6, "max": 5})),
    );
    assert!(
        drilled(&doc)["error"]
            .as_str()
            .unwrap()
            .contains("larger than its largest")
    );
    // Kept in the file as given; a drilling without it keeps none.
    let ops = query(&doc, json!({"query": "cam_operations", "setup": 1}));
    assert_eq!(
        ops["operations"][0]["kind"]["holes"],
        json!({"mode": "diameter_range", "min": 6.0, "max": 5.0}),
        "{ops:#}"
    );
}

/// A parameter's rename rewrites the Hole Selection's diameters and the
/// cycle's values (H2a) too.
#[test]
fn a_renamed_parameter_is_renamed_in_the_drilling() {
    let mut doc = open_plate();
    command(
        &mut doc,
        json!([{"cmd": "add_parameter", "name": "d", "value": 5},
               {"cmd": "add_parameter", "name": "t", "expression": "0.5", "unit": ""}]),
    );
    let mut op = drill(
        &[],
        json!({"mode": "diameter_range", "min": "d", "max": "d + 1"}),
    );
    op["kind"]["cycle"] = json!("dwell");
    op["kind"]["dwell"] = json!("t");
    add(&mut doc, op);
    assert_eq!(drilled(&doc), json!({"picked": [], "added": [1, 2, 3]}));
    command(
        &mut doc,
        json!([{"cmd": "rename_parameter", "name": "d", "new_name": "dia"},
               {"cmd": "rename_parameter", "name": "t", "new_name": "pause"}]),
    );
    let kind =
        &query(&doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0]["kind"];
    assert_eq!(
        kind["holes"],
        json!({"mode": "diameter_range", "min": "dia", "max": "dia + 1"})
    );
    assert_eq!(kind["dwell"], json!("pause"));
    assert_eq!(drilled(&doc), json!({"picked": [], "added": [1, 2, 3]}));
}
