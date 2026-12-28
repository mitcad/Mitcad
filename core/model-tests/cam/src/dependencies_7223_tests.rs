// SPDX-License-Identifier: MIT
//! The CAM in the design's dependencies (mitcad#7223), on the mock kernel:
//! a pocket on a sketch with a parameter in its depth, a rest machining
//! after it, a drilling by a Hole Selection and a clamp as a fixture, from
//! the sketch, the parameter and the clamp to the setup and its operations
//! and back, what a deletion of the sketch affects, a setup that machines
//! every body, and a V-Carve with its clearances, whose paths never come
//! back to where they began.

use std::collections::BTreeSet;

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

/// The block (F2 on F1), a pocket's profile (F3) and a clamp (F4) beside
/// it; a router with a 6 mm (1) and a 2 mm (3) end mill, a 5 mm drill (2)
/// and an engraver (4); the parameter `depth`; a setup of the block held by
/// the clamp (1).
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let tool = |number: u32, shape: Value, diameter: f64| {
        json!({"number": number, "shape": shape, "diameter": diameter,
               "flute_length": diameter * 2.0, "length": 25,
               "cutting": {"spindle_rpm": 18000, "feed": 1000, "plunge_feed": 250}})
    };
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "depth", "value": 5},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [10, 10], "width": 12, "height": 10},
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [60, 0],
             "length": 10, "width": 20, "height": 5, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {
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
                    tool(1, json!({"kind": "flat"}), 6.0),
                    tool(2, json!({"kind": "drill", "point_angle": 118}), 5.0),
                    tool(3, json!({"kind": "flat"}), 2.0),
                    tool(4, json!({"kind": "engraver", "angle": 90, "tip_diameter": 0}), 6.0),
                ]}
            }},
            {"cmd": "cam_setup_add", "setup": {"bodies": ["F2.b0"], "fixtures": ["F4.b0"],
                "stock": {"kind": "around_bodies", "top": 1}}},
        ]),
    );
    doc
}

fn add(doc: &mut Document<MockKernel>, operation: Value) -> u64 {
    let added = command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    );
    added["operation"].as_u64().unwrap()
}

/// The pocket of F3 as deep as `depth`, the rest machining after it and
/// the drilling of the 3 to 6 mm holes: their ids.
fn machined(doc: &mut Document<MockKernel>) -> [u64; 3] {
    let area = json!([{"kind": "region", "sketch": "F3", "region": R}]);
    let pocket = add(
        doc,
        json!({"name": "Pocket 1", "kind": {"type": "pocket"}, "tool": 1, "inputs": area,
               "depths": {"bottom": "-depth"}}),
    );
    let rest = add(
        doc,
        json!({"name": "Rest 1", "tool": 3, "inputs": area, "depths": {"bottom": -5},
               "kind": {"type": "rest", "source": {"kind": "operation", "operation": pocket}}}),
    );
    let drill = add(
        doc,
        json!({"name": "Drill 1", "tool": 2, "depths": {"bottom": -5},
               "kind": {"type": "drill", "holes": {"mode": "diameter_range", "min": 3, "max": 6}}}),
    );
    [pocket, rest, drill]
}

fn dependencies(doc: &Document<MockKernel>, of: Value) -> Value {
    query(
        doc,
        json!({"query": "dependencies", "of": of, "impact": "delete"}),
    )
}

/// A tree's own branches: `cam_operation:2 input`.
fn rows(tree: &Value) -> Vec<String> {
    tree.as_array()
        .unwrap()
        .iter()
        .map(|b| {
            assert_eq!(b["state"], json!("ok"), "{b}");
            format!(
                "{} {}",
                b["node"].as_str().unwrap(),
                b["reason"].as_str().unwrap()
            )
        })
        .collect()
}

/// Every node a tree reaches, none of it on a path back to itself.
fn reached(tree: &Value, out: &mut BTreeSet<String>) {
    for branch in tree.as_array().unwrap() {
        assert!(branch.get("cycle").is_none(), "{branch}");
        out.insert(branch["node"].as_str().unwrap().to_owned());
        reached(&branch["branches"], out);
    }
}

#[test]
fn a_sketch_leads_to_the_operations_that_cut_it() {
    let mut doc = design();
    let [pocket, rest, drill] = machined(&mut doc);
    let answer = dependencies(&doc, json!({"feature": "F3"}));
    assert_eq!(
        rows(&answer["children"]),
        [
            format!("cam_operation:{pocket} input"),
            format!("cam_operation:{rest} input"),
        ]
    );
    // Named, with the setup they are in and no id among the words.
    let node = &answer["nodes"][format!("cam_operation:{pocket}")];
    assert_eq!(
        *node,
        json!({"kind": "cam_operation", "id": pocket, "name": "Pocket 1", "type": "pocket",
               "setup": 1, "setup_name": "Setup 1"})
    );
    // The deletion's impact: the operations that lose the sketch, and the
    // drilling, whose Top is where they cut the stock down to.
    let items: Vec<(String, bool)> = answer["impact"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            (
                i["node"].as_str().unwrap().to_owned(),
                i["loses_input"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        items,
        [
            (format!("cam_operation:{pocket}"), true),
            (format!("cam_operation:{rest}"), true),
            (format!("cam_operation:{drill}"), false),
        ]
    );
    assert_eq!(
        query(&doc, json!({"query": "dependents", "uid": "F3"})),
        json!({"dependents": [], "cam": [
            {"cam_operation": pocket, "name": "Pocket 1", "setup": 1, "setup_name": "Setup 1"},
            {"cam_operation": rest, "name": "Rest 1", "setup": 1, "setup_name": "Setup 1"},
        ]})
    );
}

#[test]
fn an_operation_names_its_setup_and_what_it_goes_by() {
    let mut doc = design();
    let [pocket, rest, drill] = machined(&mut doc);
    let parents = |id: u64| {
        rows(&dependencies(&doc, json!({"cam_operation": id}))["parents"])
            .into_iter()
            .collect::<BTreeSet<_>>()
    };
    let set = |rows: &[&str]| {
        rows.iter()
            .map(ToString::to_string)
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(
        parents(pocket),
        set(&[
            "feature:F3 input",
            "parameter:depth parameter",
            "cam_setup:1 setup"
        ])
    );
    let after_pocket = format!("cam_operation:{pocket} operation");
    assert_eq!(
        parents(rest),
        set(&["feature:F3 input", "cam_setup:1 setup", &after_pocket])
    );
    // A Hole Selection picks nothing: the holes are the setup's bodies'.
    let after_rest = format!("cam_operation:{rest} operation");
    assert_eq!(
        parents(drill),
        set(&["cam_setup:1 setup", &after_pocket, &after_rest])
    );
    // The parameter's name with the pocket's edge.
    let answer = dependencies(&doc, json!({"parameter": "depth"}));
    assert_eq!(
        rows(&answer["children"]),
        [format!("cam_operation:{pocket} parameter")]
    );
    assert_eq!(answer["children"][0]["detail"], json!("depth"));

    // Suppressed, the pocket is still the operation the rest machining is
    // set to follow, and cuts nothing for the drilling to start from.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": pocket, "changes": {"suppressed": true}}),
    );
    let answer = dependencies(&doc, json!({"cam_operation": rest}));
    assert!(rows(&answer["parents"]).contains(&after_pocket));
    let answer = dependencies(&doc, json!({"cam_operation": drill}));
    assert!(!rows(&answer["parents"]).contains(&after_pocket));
}

#[test]
fn a_setup_names_its_body_and_its_fixture() {
    let mut doc = design();
    let [pocket, ..] = machined(&mut doc);
    let answer = dependencies(&doc, json!({"cam_setup": 1}));
    assert_eq!(
        rows(&answer["parents"]),
        ["feature:F2 input", "feature:F4 fixture"]
    );
    assert_eq!(answer["parents"][0]["body"], json!("F2.b0"));
    // From the block's sketch through the block to the operations.
    let mut below = BTreeSet::new();
    let answer = dependencies(&doc, json!({"feature": "F1"}));
    reached(&answer["children"], &mut below);
    assert!(below.contains("cam_setup:1") && below.contains(&format!("cam_operation:{pocket}")));
    // The clamp's feature: the setup it holds, and nothing of the timeline.
    let answer = dependencies(&doc, json!({"feature": "F4"}));
    assert_eq!(rows(&answer["children"]), ["cam_setup:1 fixture"]);
    let clamp = query(&doc, json!({"query": "dependents", "uid": "F4"}));
    assert_eq!(clamp["cam"], json!([{"cam_setup": 1, "name": "Setup 1"}]));
}

#[test]
fn a_setup_without_chosen_bodies_goes_by_every_body_but_its_fixtures() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"bodies": []}}),
    );
    let answer = dependencies(&doc, json!({"cam_setup": 1}));
    assert_eq!(
        rows(&answer["parents"]),
        ["feature:F2 input", "feature:F4 fixture"]
    );
}

#[test]
fn a_work_zero_on_a_sketch_and_a_stock_body_are_told_apart() {
    let mut doc = design();
    // A rectangle's corners come after its four lines: p5 is the first.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {
            "fixtures": [],
            "stock": {"kind": "body", "body": "F4.b0"},
            "wcs": {"origin": {"kind": "point", "at": {"sketch": "F3", "point": "p5"}}}}}),
    );
    let answer = dependencies(&doc, json!({"cam_setup": 1}));
    assert_eq!(
        rows(&answer["parents"]),
        [
            "feature:F2 input",
            "feature:F4 stock",
            "feature:F3 work_zero"
        ]
    );
}

/// What a toolpath pattern goes along is told apart, and so is a quantity's
/// parameter (mitcad#7227).
#[test]
fn a_setup_names_what_its_toolpath_pattern_goes_along() {
    let mut doc = design();
    let [pocket, ..] = machined(&mut doc);
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "parts", "expression": "3", "unit": ""},
            {"cmd": "cam_setup_edit", "setup": 1, "changes": {"fixtures": [], "patterns": [
                {"name": "Row", "operations": [pocket], "kind": {"type": "linear", "count": "parts",
                 "spacing": 60, "direction": {"at": {"sketch": "F3", "curve": "c1"}}}}]}},
        ]),
    );
    let answer = dependencies(&doc, json!({"cam_setup": 1}));
    assert_eq!(
        rows(&answer["parents"])
            .into_iter()
            .collect::<BTreeSet<_>>(),
        BTreeSet::from([
            "feature:F2 input".to_owned(),
            "feature:F3 toolpath_pattern".to_owned(),
            "parameter:parts parameter".to_owned(),
        ])
    );
    // Deleting the sketch is asked about with the setup named.
    let sketch = query(&doc, json!({"query": "dependents", "uid": "F3"}));
    assert!(
        sketch["cam"]
            .as_array()
            .unwrap()
            .contains(&json!({"cam_setup": 1, "name": "Setup 1"})),
        "{sketch}"
    );
}

#[test]
fn no_path_comes_back_to_where_it_began() {
    let mut doc = design();
    let [pocket, rest, drill] = machined(&mut doc);
    let area = json!([{"kind": "region", "sketch": "F3", "region": R}]);
    let carve = add(
        &mut doc,
        json!({"kind": {"type": "v_carve", "flat_depth": 1}, "tool": 4, "inputs": area,
               "depths": {"top": 0}}),
    );
    // Its clearances run before it and go by it.
    let mut clearance = |tool: u32, index: usize| {
        let added = command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "index": index, "operation": {
                "kind": {"type": "v_carve_clearance", "v_carve": carve}, "tool": tool}}),
        );
        added["operation"].as_u64().unwrap()
    };
    let (first, second) = (clearance(1, 0), clearance(3, 1));
    let answer = dependencies(&doc, json!({"cam_operation": second}));
    let parents = rows(&answer["parents"]);
    assert!(parents.contains(&format!("cam_operation:{carve} operation")));
    assert!(parents.contains(&format!("cam_operation:{first} operation")));
    for operation in [pocket, rest, drill, carve, first, second] {
        let answer = dependencies(&doc, json!({"cam_operation": operation}));
        let (mut above, mut below) = (BTreeSet::new(), BTreeSet::new());
        reached(&answer["parents"], &mut above);
        reached(&answer["children"], &mut below);
        assert!(above.is_disjoint(&below), "{above:?} {below:?}");
    }
}

#[test]
fn what_the_design_does_not_have_is_refused() {
    let mut doc = design();
    let [pocket, ..] = machined(&mut doc);
    let ask = |doc: &Document<MockKernel>, of: Value| {
        doc.query(&json!({"query": "dependencies", "of": of}).to_string())
    };
    assert!(ask(&doc, json!({"cam_operation": pocket})).is_ok());
    command(
        &mut doc,
        json!({"cmd": "cam_operation_delete", "operation": pocket}),
    );
    assert!(ask(&doc, json!({"cam_operation": pocket})).is_err());
    assert!(ask(&doc, json!({"cam_setup": 9})).is_err());
    assert!(ask(&doc, json!({"cam_setup": 1, "cam_operation": 3})).is_err());
}

#[test]
fn a_design_without_cam_answers_as_before() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
        ]),
    );
    assert_eq!(
        query(&doc, json!({"query": "dependents", "uid": "F1"})),
        json!({"dependents": []})
    );
}
