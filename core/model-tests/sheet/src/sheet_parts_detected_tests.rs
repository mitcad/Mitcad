// SPDX-License-Identifier: MIT
//! Solids that are plates found and made sheet parts (`detect_sheet_parts`
//! and `convert_sheet_parts`), and the saw plan of them (`plan_saw_cuts`),
//! with the mock kernel's boxes: what is a plate and what a bar, the limits,
//! rules shared by thickness and bound to a parameter, one undo step, a
//! second run with nothing to do, a plan's part larger than every sheet
//! named and an out-of-date plan. The OCCT geometry (through holes, a blind
//! groove, the cabinet's counts) runs in `tools/cli/tests/saw_plan.json`.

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

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// Boxes from (length, width, height), the height text a parameter may be
/// in; their bodies in order.
fn boxes(sizes: &[(f64, f64, Value)]) -> (Document<MockKernel>, Vec<String>) {
    let mut doc = Document::new(MockKernel::default());
    let kernel = doc.kernel();
    kernel.box_faces.set(true);
    kernel.box_booleans.set(true);
    kernel.box_face_outlines.set(true);
    kernel.measures.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "t", "expression": "12 mm", "unit": "mm"}),
    );
    let mut bodies = Vec::new();
    for (i, (length, width, height)) in sizes.iter().enumerate() {
        let reply = command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy",
                   "corner": [0, 3000 * i], "length": length, "width": width,
                   "height": height, "operation": "new_body"}}),
        );
        let uid = reply["uid"].as_str().unwrap();
        // The mock gives a face no area of its own.
        let high = height.as_f64().unwrap_or(12.0);
        for (role, area) in [
            ("bottom", length * width),
            ("top", length * width),
            ("side0", length * high),
            ("side1", width * high),
            ("side2", length * high),
            ("side3", width * high),
        ] {
            let areas = &doc.kernel().face_areas;
            areas.borrow_mut().insert(format!("{uid}:{role}"), area);
        }
        bodies.push(format!("{uid}.b0"));
    }
    (doc, bodies)
}

fn detected(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "detect_sheet_parts"}))
}

fn state(answer: &Value, body: &str) -> String {
    answer["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["body"] == json!(body))
        .unwrap_or_else(|| panic!("{body} is not listed: {answer}"))["state"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn a_plate_is_told_from_a_bar_and_a_block() {
    let (doc, bodies) = boxes(&[
        (605.0, 405.0, json!(12)),
        (400.0, 12.0, json!(12)),
        (400.0, 300.0, json!(200)),
        (400.0, 300.0, json!(1)),
        (400.0, 300.0, json!(0.5)),
    ]);
    let answer = detected(&doc);
    assert_eq!(state(&answer, &bodies[0]), "plate");
    // A 12 x 12 bar, a block, and thinner than the limit.
    assert_ne!(state(&answer, &bodies[1]), "plate");
    assert_ne!(state(&answer, &bodies[2]), "plate");
    assert_eq!(state(&answer, &bodies[3]), "plate", "1 mm is a plate");
    assert_ne!(state(&answer, &bodies[4]), "plate");
    assert_eq!(answer["to_convert"], json!(2));
    let row = &answer["rows"].as_array().unwrap()[0];
    assert_eq!(row["thickness"], json!(12.0));
    // The limits asked for.
    let thick = query(
        &doc,
        json!({"query": "detect_sheet_parts", "limits": {"min_thickness": 3}}),
    );
    assert_eq!(thick["to_convert"], json!(1));
}

#[test]
fn plates_become_sheet_parts_in_one_step_and_only_once() {
    let (mut doc, bodies) = boxes(&[
        (605.0, 405.0, json!("t")),
        (605.0, 300.0, json!("t")),
        (400.0, 12.0, json!(12)),
    ]);
    let before = query(&doc, json!({"query": "timeline"}));
    let done = command(
        &mut doc,
        json!({"cmd": "convert_sheet_parts", "bodies": [bodies[0], bodies[1]]}),
    );
    assert_eq!(done["converted"].as_array().unwrap().len(), 2, "{done}");
    assert!(done["failed"].as_array().unwrap().is_empty(), "{done}");
    // One thickness: one set of rules, following the parameter.
    assert_eq!(done["rules"].as_array().unwrap().len(), 1, "{done}");
    let answer = detected(&doc);
    assert_eq!(state(&answer, &bodies[0]), "sheet_part");
    assert_eq!(answer["to_convert"], json!(0));
    let rows = query(&doc, json!({"query": "sheet_metal_list"}));
    assert_eq!(rows["rows"].as_array().unwrap().len(), 2, "{rows}");
    // Again: nothing converted twice.
    let again = command(
        &mut doc,
        json!({"cmd": "convert_sheet_parts", "bodies": [bodies[0]]}),
    );
    assert!(again["converted"].as_array().unwrap().is_empty(), "{again}");
    assert_eq!(again["already"][0]["body"], json!(bodies[0]), "{again}");
    // The parameter moves the plate and its rules together.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "t", "expression": "15 mm"}),
    );
    let rows = query(&doc, json!({"query": "sheet_metal_list"}));
    assert_eq!(rows["rows"][0]["thickness"], json!(15.0), "{rows}");
    command(&mut doc, json!({"cmd": "undo"}));
    // One undo step takes the whole conversion back.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(query(&doc, json!({"query": "timeline"})), before);
}

#[test]
fn a_part_too_large_is_named_and_a_changed_one_makes_the_plan_out_of_date() {
    let (mut doc, bodies) = boxes(&[(2145.0, 605.0, json!(12)), (405.0, 605.0, json!("t"))]);
    command(
        &mut doc,
        json!({"cmd": "convert_sheet_parts", "bodies": bodies}),
    );
    let name = query(&doc, json!({"query": "bodies"}))[0]["name"]
        .as_str()
        .unwrap()
        .to_owned();
    let refused = doc
        .command(
            &json!({"cmd": "plan_saw_cuts", "kerf": 4, "trim": 0,
                    "stocks": [{"width": 1220, "height": 2076}]})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(refused.contains(&name), "{refused}");
    let plan = command(
        &mut doc,
        json!({"cmd": "plan_saw_cuts", "kerf": 4, "trim": 0,
               "stocks": [{"width": 1220, "height": 2215}]}),
    );
    assert_eq!(plan["count"], json!(1), "{plan}");
    let ask = json!({"query": "saw_plan", "drawing": plan["drawing"]});
    assert_eq!(query(&doc, ask.clone())["out_of_date"], json!([]));
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "t", "expression": "13 mm"}),
    );
    let late = query(&doc, ask);
    assert!(
        !late["out_of_date"].as_array().unwrap().is_empty(),
        "{late}"
    );
    let again = command(
        &mut doc,
        json!({"cmd": "plan_saw_cuts", "drawing": plan["drawing"]}),
    );
    assert_eq!(
        again["out_of_date"].as_array().map_or(0, Vec::len),
        0,
        "{again}"
    );
}

#[test]
fn alike_parts_are_named_together_and_a_warning_is_said_once() {
    let side = (1996.0, 605.0, json!(12));
    let (mut doc, bodies) = boxes(&[side.clone(), side.clone(), side.clone(), side]);
    command(
        &mut doc,
        json!({"cmd": "convert_sheet_parts", "bodies": bodies}),
    );
    // Two beside each other on each sheet: 1220 - 2 x 605 - 4.
    let plan = command(
        &mut doc,
        json!({"cmd": "plan_saw_cuts", "stocks": [{"width": 1220, "height": 2076}]}),
    );
    assert_eq!(plan["count"], json!(2), "{plan}");
    let sheet = &plan["groups"][0]["sheets"][0];
    assert_eq!(sheet["parts"][0]["name"], json!("Body1–4"), "{plan}");
    assert_eq!(plan["warnings"].as_array().unwrap().len(), 1, "{plan}");
}
