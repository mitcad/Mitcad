// SPDX-License-Identifier: MIT
//! The values a milling operation's empty fields work out to before it is
//! generated (`cam_operation_auto`, mitcad#2813): the operation panels
//! show them as their Auto values. They are the toolpath's own: Generate
//! and the toolpath preview agree; they follow the tool, the picks and
//! the values set; what cannot be worked out is left out; regions at
//! different depths give no single Bottom; saved Contour and Drill
//! operations keep their stock-bottom rule.

use serde_json::{Value, json};

use mitcad_model::kernel::Plane;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FaceName};
use mitcad_model_api::DocumentApi;

use super::{
    FLOOR, POLICY, TOP, add, blind_hole, contour, drill, near, planar_face, plate, plate_kernel,
    rectangle,
};
use super::{command, query, router};

/// A second floor 2 mm below the plate's top, beside the recess.
const SHELF: &str = "F2:top";

fn auto(doc: &Document<MockKernel>, operation: Option<&Value>, changes: Value) -> Value {
    let mut asked = json!({"query": "cam_operation_auto", "setup": 1, "changes": changes});
    if let Some(id) = operation {
        asked["operation"] = id.clone();
    }
    query(doc, asked)["values"].clone()
}

fn value(values: &Value, key: &str, expected: f64, source: &str) {
    let entry = &values[key];
    assert_eq!(entry["source"], source, "{key}: {values}");
    near(
        entry["value"]
            .as_f64()
            .unwrap_or_else(|| panic!("{key}: {values}")),
        expected,
    );
}

fn pocket(inputs: Vec<Value>) -> Value {
    json!({"name": "Pocket", "kind": {"type": "pocket"}, "tool": 1, "inputs": inputs})
}

/// The setup's safe height (work Z), as `cam_setups` gives it.
fn safe_z(doc: &Document<MockKernel>) -> f64 {
    query(doc, json!({"query": "cam_setups"}))["setups"][0]["work"]["safe_z"]
        .as_f64()
        .unwrap()
}

#[test]
fn a_pocket_shows_its_floor_heights_cutting_values_and_stepover_from_the_tool() {
    let mut doc = plate();
    let values = auto(&doc, None, pocket(vec![planar_face(FLOOR)]));
    // The floor 4 mm below the stock's top, the work zero on that top.
    value(&values, "top", 0.0, "stock_top");
    value(&values, "bottom", -4.0, "picks");
    let safe = safe_z(&doc);
    value(&values, "clearance", safe, "safe_height");
    assert!(safe > 2.0, "{safe}");
    value(&values, "retract", 2.0, "above_top");
    near(values["retract"]["above"].as_f64().unwrap(), 2.0);
    // The 6 mm flat end mill: its diameter is shorter than its flutes.
    value(&values, "step_down", 6.0, "tool");
    assert_eq!(values["step_down"]["of"], "diameter");
    value(&values, "spindle_rpm", 18000.0, "tool");
    value(&values, "feed", 1200.0, "tool");
    value(&values, "plunge_feed", 300.0, "tool");
    assert_eq!(values["feed"]["of"], "cutting");
    // 40 % of the width its end cuts flat.
    value(&values, "stepover", 2.4, "tool");
    assert_eq!(values["stepover"]["of"], "flat");
    near(values["stepover"]["share"].as_f64().unwrap(), 0.4);
    value(&values, "stock_to_leave", 0.0, "none");
    assert!(values.get("helix_radius").is_none(), "{values}");

    // The toolpath takes the same values.
    add(&mut doc, pocket(vec![planar_face(FLOOR)]));
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let path = &paths["operations"][0];
    assert!(path.get("error").is_none(), "{path}");
    near(path["bounds"][0][2].as_f64().unwrap(), -4.0);
    near(path["spindle_rpm"].as_f64().unwrap(), 18000.0);
    // The saved operation edited shows the same.
    let id = paths["operations"][0]["id"].clone();
    assert_eq!(auto(&doc, Some(&id), json!({})), values);
}

#[test]
fn the_values_follow_the_tool_and_the_values_set() {
    let mut doc = plate();
    // A 10 mm flat end mill with 22 mm flutes and its own cutting values.
    let mut machine = router();
    machine["tools"]["tools"]
        .as_array_mut()
        .unwrap()
        .push(json!(
            {"number": 3, "name": "10 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 10,
             "flute_length": 22, "length": 40,
             "cutting": {"spindle_rpm": 12000, "feed": 1000, "plunge_feed": 300}}
        ));
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": machine}),
    );
    let mut asked = pocket(vec![planar_face(FLOOR)]);
    asked["tool"] = json!(3);
    let values = auto(&doc, None, asked.clone());
    value(&values, "step_down", 10.0, "tool");
    value(&values, "spindle_rpm", 12000.0, "tool");
    value(&values, "feed", 1000.0, "tool");
    value(&values, "stepover", 4.0, "tool");
    value(&values, "bottom", -4.0, "picks");

    // Values set are the operation's; Retract follows a Top set.
    asked["depths"] = json!({"top": -1, "step_down": 1.5});
    asked["cutting"] = json!({"feed": 900});
    asked["stepover"] = json!(3);
    let values = auto(&doc, None, asked);
    value(&values, "top", -1.0, "set");
    value(&values, "retract", 1.0, "above_top");
    value(&values, "step_down", 1.5, "set");
    value(&values, "feed", 900.0, "set");
    value(&values, "spindle_rpm", 12000.0, "tool");
    value(&values, "stepover", 3.0, "set");
    value(&values, "bottom", -4.0, "picks");
}

#[test]
fn what_cannot_be_worked_out_stays_out() {
    let doc = plate();
    // Nothing picked: no Bottom, the rest from the setup and the tool.
    let values = auto(&doc, None, pocket(vec![]));
    assert!(values.get("bottom").is_none(), "{values}");
    value(&values, "top", 0.0, "stock_top");
    value(&values, "feed", 1200.0, "tool");
    // The plate's top: no floor below the top.
    let values = auto(&doc, None, pocket(vec![planar_face(TOP)]));
    assert!(values.get("bottom").is_none(), "{values}");
    // Facing the stock whose top is the bodies' top: nothing to face.
    let values = auto(
        &doc,
        None,
        json!({"kind": {"type": "facing"}, "tool": 1, "inputs": [{"kind": "stock"}]}),
    );
    assert!(values.get("bottom").is_none(), "{values}");
    value(&values, "stepover", 3.6, "tool");
    assert_eq!(values["stepover"]["of"], "diameter");
    // A hole's wall without a clear bottom.
    doc.kernel().blind_hole_floor.set(None);
    let values = auto(&doc, None, drill(vec![blind_hole()]));
    assert!(values.get("bottom").is_none(), "{values}");
    // The drill's flutes; no stepover.
    value(&values, "step_down", 15.0, "tool");
    assert_eq!(values["step_down"]["of"], "flutes");
    assert!(values.get("stepover").is_none(), "{values}");
    // A tool the machine does not have: only the heights.
    let mut asked = pocket(vec![planar_face(FLOOR)]);
    asked["tool"] = json!(9);
    let values = auto(&doc, None, asked);
    assert!(values.get("feed").is_none(), "{values}");
    assert!(values.get("step_down").is_none(), "{values}");
    value(&values, "bottom", -4.0, "picks");
    // Refused only for a setup that is not there.
    assert!(
        doc.query(
            &json!({"query": "cam_operation_auto", "setup": 7,
                    "changes": pocket(vec![])})
            .to_string()
        )
        .is_err()
    );
}

#[test]
fn regions_at_different_depths_show_no_shared_bottom() {
    let doc = plate();
    let face: FaceName = SHELF.parse().unwrap();
    doc.kernel().side_planes.borrow_mut().insert(
        face.to_string(),
        Plane {
            origin: [0.0, 0.0, 8.0],
            normal: [0.0, 0.0, 1.0],
        },
    );
    doc.kernel().face_boundaries.borrow_mut().insert(
        SHELF.into(),
        rectangle(SHELF, [30.0, 4.0], [42.0, 24.0], 8.0),
    );
    let values = auto(
        &doc,
        None,
        pocket(vec![planar_face(FLOOR), planar_face(SHELF)]),
    );
    let bottom = &values["bottom"];
    assert_eq!(bottom["source"], "picks_by_region", "{values}");
    assert!(bottom.get("value").is_none(), "{bottom}");
    near(bottom["min"].as_f64().unwrap(), -4.0);
    near(bottom["max"].as_f64().unwrap(), -2.0);
    // Each alone has its own.
    let values = auto(&doc, None, pocket(vec![planar_face(SHELF)]));
    value(&values, "bottom", -2.0, "picks");
}

#[test]
fn contours_and_drills_show_their_resolved_bottom_and_saved_ones_keep_theirs() {
    let mut doc = plate();
    let values = auto(
        &doc,
        None,
        contour("Floor contour", "inside", vec![planar_face(FLOOR)]),
    );
    value(&values, "bottom", -4.0, "picked_floor");
    value(&values, "stock_to_leave", 0.0, "none");
    let values = auto(&doc, None, drill(vec![blind_hole()]));
    value(&values, "bottom", -5.0, "blind_hole");
    let values = auto(
        &doc,
        None,
        contour("Cutout", "outside", vec![planar_face(TOP)]),
    );
    value(&values, "bottom", -10.0, "stock_cutout");

    // Saved without the policy: the stock's bottom, as Generate cuts it,
    // until the edit opts in.
    add(
        &mut doc,
        contour("Floor contour", "inside", vec![planar_face(FLOOR)]),
    );
    add(&mut doc, drill(vec![blind_hole()]));
    let mut older: Value = serde_json::from_str(&doc.to_json()).unwrap();
    for operation in older["cam"]["setups"][0]["operations"]
        .as_array_mut()
        .unwrap()
    {
        operation.as_object_mut().unwrap().remove(POLICY);
    }
    let mut doc = Document::from_json(&older.to_string(), plate_kernel()).unwrap();
    doc.recompute();
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    for (op, opted) in generated["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .zip([-4.0, -5.0])
    {
        let id = op["id"].clone();
        let values = auto(&doc, Some(&id), json!({}));
        value(&values, "bottom", -10.0, "legacy_stock_bottom");
        near(op["resolved_bottom"].as_f64().unwrap(), -10.0);
        let values = auto(&doc, Some(&id), json!({"auto_bottom_from_selection": true}));
        near(values["bottom"]["value"].as_f64().unwrap(), opted);
        // A Bottom set wins.
        let values = auto(&doc, Some(&id), json!({"depths": {"bottom": -3}}));
        value(&values, "bottom", -3.0, "set");
    }
}
