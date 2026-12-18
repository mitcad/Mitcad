// SPDX-License-Identifier: MIT
//! Make Hole Operations when the holes' top is under the stock top
//! (mitcad#5406): Generate measures a Spot's and a Drill's flutes from
//! the stock top (the operation sets no Top), so the plan does too. The
//! plate of `holes_h1a_tests` without its boss, its two Ø5 through holes
//! 10 deep; a stock 1 mm over the plate, so their top is at Z -1. A
//! 6 mm 90° spot drill with 3 mm of flute spots Ø5 2.5 deep: 3.5 mm from
//! the stock top. A 5 mm drill with 12 mm of flute drills them to 11.5 mm
//! from their top, 12.5 from the stock top.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;

use super::{command, plate_with, query};

fn plate(stock_top: f64) -> Document<MockKernel> {
    let mut doc = plate_with(false);
    command(
        &mut doc,
        json!([
            {"cmd": "cam_setup_edit", "setup": 1, "changes": {
                "stock": {"kind": "around_bodies", "top": stock_top},
                "stock_material": "aluminium_6061"}},
            {"cmd": "cam_tool_put", "machine": "router", "tool": {
                "number": 5, "name": "5 mm stub drill", "shape": {"kind": "drill", "point_angle": 118},
                "diameter": 5, "flute_length": 12, "length": 30,
                "cutting": {"spindle_rpm": 6000, "feed": 300, "plunge_feed": 300}}},
            {"cmd": "cam_tool_put", "machine": "router", "tool": {
                "number": 7, "name": "6 mm 90 spot drill", "shape": {"kind": "spot_drill", "point_angle": 90},
                "diameter": 6, "flute_length": 3, "length": 24,
                "cutting": {"spindle_rpm": 5000, "feed": 300, "plunge_feed": 300}}},
        ]),
    );
    doc
}

/// The plan for the Ø5 holes only.
fn plan(doc: &Document<MockKernel>, more: Value) -> Value {
    let mut ask = json!({"query": "cam_hole_plan", "setup": 1, "min": 5, "max": 5});
    if let (Some(ask), Some(more)) = (ask.as_object_mut(), more.as_object()) {
        ask.extend(more.clone());
    }
    query(doc, ask)
}

/// The plan's tools then its operations, added in one batch as Make
/// Operations does, then generated: each operation's name, state and
/// error.
fn add_and_generate(doc: &mut Document<MockKernel>, plan: &Value) -> Vec<(String, String, Value)> {
    let mut batch: Vec<Value> = plan["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| json!({"cmd": "cam_tool_put", "machine": t["machine"], "tool": t["tool"]}))
        .collect();
    batch.extend(
        plan["operations"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| json!({"cmd": "cam_operation_add", "setup": 1, "operation": o})),
    );
    command(doc, Value::Array(batch));
    command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let setups = query(doc, json!({"query": "cam_setups"}));
    setups["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            (
                o["name"].as_str().unwrap().to_owned(),
                o["state"].as_str().unwrap().to_owned(),
                o["error"].clone(),
            )
        })
        .collect()
}

fn op<'a>(plan: &'a Value, name: &str) -> &'a Value {
    plan["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["name"] == json!(name))
        .unwrap_or_else(|| panic!("no {name}: {plan:#}"))
}

/// Flush with the stock top, as before: the short spot drill and the
/// shortest drill that reaches are taken, and they generate.
#[test]
fn holes_at_the_stock_top_keep_their_plan() {
    let mut doc = plate(0.0);
    let plan = plan(&doc, json!({}));
    assert_eq!(plan["spot"]["number"], json!(7), "{plan:#}");
    assert_eq!(plan["spot"]["depth"], json!(2.5), "{plan:#}");
    assert_eq!(plan["spot"]["pick"]["flute_needed"], json!(2.5), "{plan:#}");
    assert!(plan["spot"].get("short").is_none(), "{plan:#}");
    assert!(plan["spot"].get("stock_above").is_none(), "{plan:#}");
    assert_eq!(
        op(&plan, "Spot")["depths"]["bottom"],
        json!(-2.5),
        "{plan:#}"
    );
    // 10 deep and a 118° point of 1.502: T5's 12 mm reach, the shortest.
    assert_eq!(op(&plan, "Drill Ø5")["tool"], json!(5), "{plan:#}");
    assert_eq!(
        plan["rows"][0]["tool"]["pick"]["flute_needed"],
        json!(11.502),
        "{plan:#}"
    );
    for (name, state, error) in add_and_generate(&mut doc, &plan) {
        assert_ne!(state, "failed", "{name}: {error}");
    }
}

/// GitHub #1733: the holes' top 1 mm under the stock top. The plan's
/// spot drill and drill reach from the stock top, so its Spot and Drill
/// generate as given; the tools too short are named and passed over.
#[test]
fn holes_under_the_stock_top_get_tools_that_reach_from_it() {
    let mut doc = plate(1.0);
    let holes = query(&doc, json!({"query": "cam_holes", "setup": 1}));
    let five = holes["holes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["diameter"] == json!(5.0))
        .unwrap_or_else(|| panic!("{holes:#}"));
    assert_eq!(five["top"], json!(-1.0), "{holes:#}");
    let plan = plan(&doc, json!({}));
    // The spot needs 1 + 2.5 mm: T7's 3 mm is passed over, in words.
    let spot = &plan["spot"];
    assert_eq!(spot["stock_above"], json!(1.0), "{plan:#}");
    assert_eq!(spot["short"]["number"], json!(7), "{plan:#}");
    assert_eq!(spot["short"]["flute_needed"], json!(3.5), "{plan:#}");
    assert!(
        spot["message"].as_str().unwrap().contains(
            "T7 has 3 mm of flute, the spot needs 3.5 mm from the stock top, 1 mm over the holes' top."
        ),
        "{plan:#}"
    );
    assert_ne!(spot["number"], json!(7), "{plan:#}");
    // Whatever spots instead (a library's or one made) reaches 3.5 mm.
    let number = spot["number"].clone();
    let tool = plan["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["tool"]["number"] == number)
        .unwrap_or_else(|| panic!("{plan:#}"));
    let depth = spot["depth"].as_f64().unwrap();
    assert!(
        tool["tool"]["flute_length"].as_f64().unwrap() + 1e-9 >= 1.0 + depth,
        "{plan:#}"
    );
    assert_eq!(
        op(&plan, "Spot")["depths"]["bottom"],
        json!(-1.0 - depth),
        "the Spot Diameter and its depth are as before: {plan:#}"
    );
    // The drill needs 11 + 1.502 mm: T5's 12 mm is too short, T2's 15
    // reach.
    assert_eq!(op(&plan, "Drill Ø5")["tool"], json!(2), "{plan:#}");
    assert_eq!(
        plan["rows"][0]["tool"]["pick"]["flute_needed"],
        json!(12.502),
        "{plan:#}"
    );
    assert_eq!(op(&plan, "Drill Ø5")["depths"]["bottom"], json!(-11.0));
    let states = add_and_generate(&mut doc, &plan);
    assert!(states.iter().any(|(n, _, _)| n == "Spot"), "{states:?}");
    for (name, state, error) in states {
        assert_ne!(state, "failed", "{name}: {error}");
    }
}

/// The short spot drill chosen anyway: the plan leaves the Spot out and
/// says why, instead of a Spot that fails Generate.
#[test]
fn a_spot_tool_chosen_too_short_leaves_the_spot_out() {
    let mut doc = plate(1.0);
    let plan = plan(&doc, json!({"spot_tool": 7}));
    assert_eq!(plan["spot"]["left_out"], json!(1), "{plan:#}");
    assert_eq!(plan["spot"]["flute_needed"], json!(3.5), "{plan:#}");
    assert_eq!(
        plan["spot"]["message"],
        json!(
            "The Spot is left out: T7 has 3 mm of flute, the spot needs 3.5 mm from the stock top. Choose a spot tool with longer flutes."
        ),
        "{plan:#}"
    );
    assert!(
        plan["operations"]
            .as_array()
            .unwrap()
            .iter()
            .all(|o| o["kind"]["cycle"] != json!("spot")),
        "{plan:#}"
    );
    for (name, state, error) in add_and_generate(&mut doc, &plan) {
        assert_ne!(state, "failed", "{name}: {error}");
    }
}
