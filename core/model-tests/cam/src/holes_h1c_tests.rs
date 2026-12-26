// SPDX-License-Identifier: MIT
//! Thread data of the holes found (H1c): the plate of `holes_h1a_tests`
//! without its boss and a Hole feature (F9) tapped M6x1 - 6H at two
//! places, 8 deep, beside a plain hole of the same bore (F10): each hole
//! names its feature and thread, and the tapped holes group apart.

use super::*;
use mitcad_model::notice::FeatureError;

fn tapped_plate() -> Document<MockKernel> {
    let mut doc = plate_with(false);
    doc.kernel().copies_by_bounds.set(true);
    // The plate's top is a plane the holes go into.
    doc.kernel().measures_selections.set(true);
    doc.kernel().side_planes.borrow_mut().insert(
        "F1:top".into(),
        mitcad_model::kernel::Plane {
            origin: [0.0, 0.0, 10.0],
            normal: [0.0, 0.0, 1.0],
        },
    );
    let up = [0.0, 0.0, 1.0];
    for (face, at) in [
        ("F9:hole0.wall", [20.0, 20.0]),
        ("F9:hole1.wall", [40.0, 25.0]),
        ("F10:hole0.wall", [20.0, 35.0]),
    ] {
        wall(
            doc.kernel(),
            face,
            [at[0], at[1], 2.0],
            up,
            5.0,
            8.0,
            true,
            1.0,
        );
    }
    let hole = |points: Value, thread: Option<Value>| {
        let mut def = json!({"type": "hole",
            "placement": {"type": "face", "body": "F1.b0", "face": "F1:top", "points": points},
            "diameter": 5, "extent": {"type": "distance", "depth": 8}});
        if let Some(thread) = thread {
            def["thread"] = thread;
        }
        json!({"cmd": "add_feature", "def": def})
    };
    command(
        &mut doc,
        hole(
            json!([[20, 20, 10], [40, 25, 10]]),
            Some(json!({"designation": "M6x1", "class": "6H"})),
        ),
    );
    command(&mut doc, hole(json!([[20, 35, 10]]), None));
    doc
}

#[test]
fn a_tapped_holes_thread_comes_from_its_hole_feature() {
    let answer = holes(&tapped_plate());
    let found: Vec<&Value> = answer["holes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|h| h["feature"].is_string())
        .collect();
    assert_eq!(found.len(), 3, "{answer:#}");
    let at = |x: f64, y: f64| {
        *found
            .iter()
            .find(|h| h["center"] == json!([x, y]))
            .unwrap_or_else(|| panic!("no hole at {x}, {y}: {answer:#}"))
    };
    let tapped = at(20.0, 20.0);
    assert_eq!(tapped["feature"], json!("F9"));
    assert_eq!(tapped["feature_hole"], json!(0));
    assert_eq!(at(40.0, 25.0)["feature_hole"], json!(1));
    let thread = &tapped["thread"];
    assert_eq!(thread["designation"], json!("M6x1 - 6H"), "{thread}");
    assert_eq!(thread["major"], json!(6.0));
    assert_eq!(thread["pitch"], json!(1.0));
    assert!(thread["minor"].as_f64().unwrap() < 5.0, "{thread}");
    assert_eq!(thread["hand"], json!("right"));
    assert_eq!(thread["modelled"], json!(false));
    assert_eq!(thread["depth"], json!(null), "the whole wall");
    let plain = at(20.0, 35.0);
    assert_eq!(plain["feature"], json!("F10"));
    assert_eq!(plain["thread"], json!(null));
    // The two tapped holes are one group, the plain one of the same bore
    // another.
    let groups = answer["groups"].as_array().unwrap();
    let tapped_group = groups
        .iter()
        .find(|g| g["thread"] == json!("M6x1 - 6H"))
        .unwrap_or_else(|| panic!("{answer:#}"));
    assert_eq!(tapped_group["count"], json!(2));
    assert!(
        groups.iter().any(|g| g["thread"].is_null()
            && g["diameter"] == json!(5.0)
            && g["count"] == json!(1)
            && g["depth"] == json!(8.0)),
        "{answer:#}"
    );
}

/// A left-handed thread, part of the wall from an offset: its words and
/// depth.
#[test]
fn a_left_handed_thread_along_part_of_the_wall() {
    let mut doc = tapped_plate();
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F9", "def": {"type": "hole",
               "placement": {"type": "face", "body": "F1.b0", "face": "F1:top",
                             "points": [[20, 20, 10], [40, 25, 10]]},
               "diameter": 5, "extent": {"type": "distance", "depth": 8},
               "thread": {"designation": "M6x1", "right_handed": false, "length": 5, "offset": 1}}}),
    );
    let answer = holes(&doc);
    let tapped = answer["holes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["feature"] == json!("F9"))
        .unwrap()
        .clone();
    assert_eq!(tapped["thread"]["designation"], json!("M6x1 LH"));
    assert_eq!(tapped["thread"]["hand"], json!("left"));
    assert_eq!(tapped["thread"]["depth"], json!(6.0));
}

/// The centres of the holes a first drilling picking `pick` with Hole
/// Selection `mode` adds, or its refusal.
fn added_by(pick: &str, mode: &str) -> Result<Vec<Value>, String> {
    let mut doc = tapped_plate();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "name": "Taps", "kind": {"type": "drill", "holes": {"mode": mode}}, "tool": 2,
            "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": pick}}],
            "depths": {"bottom": 2}}}),
    );
    let id =
        query(&doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0]["id"].clone();
    let answer = query(
        &doc,
        json!({"query": "cam_holes", "setup": 1, "operation": id}),
    );
    let drilled = &answer["drilled"];
    if let Some(e) = drilled["error"].as_str() {
        return Err(e.to_owned());
    }
    Ok(drilled["added"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| answer["holes"][i.as_u64().unwrap() as usize]["center"].clone())
        .collect())
}

#[test]
fn same_thread_adds_the_holes_tapped_alike_only() {
    // Idea C6: the other M6 hole, not the plain one of the same bore nor
    // the plate's other 5 mm holes, which Same Diameter takes.
    assert_eq!(
        added_by("F9:hole0.wall", "same_thread"),
        Ok(vec![json!([40.0, 25.0])])
    );
    let by_diameter = added_by("F9:hole0.wall", "same_diameter").unwrap();
    assert!(
        by_diameter.contains(&json!([20.0, 35.0])),
        "{by_diameter:?}"
    );
    // A plain hole picked has no thread to compare.
    let refused = added_by("F10:hole0.wall", "same_thread").unwrap_err();
    assert!(refused.contains("tapped hole"), "{refused}");
}

/// Hole recognition HR1: the drill for a drilling's holes. The M6x1
/// holes' wall is their 5 mm bore; their tap drill is 6 less 1: the
/// machine's 5 mm drill T2 (the shortest long enough of the two), not the
/// 5.5 (never larger for a tapped hole).
#[test]
fn a_drilling_of_tapped_holes_is_given_their_tap_drill() {
    let mut doc = tapped_plate();
    for (number, d) in [(5, 5.5), (6, 5.0)] {
        command(
            &mut doc,
            json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
                "number": number, "name": format!("{d} mm drill"),
                "shape": {"kind": "drill", "point_angle": 118},
                "diameter": d, "flute_length": 40, "length": 60}}),
        );
    }
    let answer = query(
        &doc,
        json!({"query": "cam_holes", "setup": 1, "tool_search": {},
               "changes": {"name": "Taps", "kind": {"type": "drill", "holes": {"mode": "same_thread"}}, "tool": 1,
                           "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": "F9:hole0.wall"}}],
                           "depths": {"bottom": 2}}}),
    );
    let tool = &answer["tool"];
    assert_eq!(tool["pick"]["number"], json!(2), "{answer:#}");
    assert_eq!(tool["threaded"], json!(true), "{tool:#}");
    assert!(
        tool.get("also").is_none() && tool.get("oversize").is_none(),
        "{tool:#}"
    );
    assert!(
        tool["message"]
            .as_str()
            .unwrap()
            .contains("M6x1 - 6H holes (tap drill Ø5)"),
        "{tool:#}"
    );
    // Without tool_search: no tool, as before.
    let plain = query(
        &doc,
        json!({"query": "cam_holes", "setup": 1,
               "changes": {"kind": {"type": "drill", "holes": {"mode": "same_thread"}}, "tool": 1,
                           "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": "F9:hole0.wall"}}]}}),
    );
    assert!(plain.get("tool").is_none(), "{plain:#}");
}

/// Hole recognition HR1b: a drill larger than its holes is a Post Process
/// warning (the program is written as before) until Accept Oversize is
/// ticked; over a tapped hole's tap drill it says the thread would be
/// shallow.
#[test]
fn an_oversize_drill_is_a_post_warning_until_accepted() {
    let mut doc = tapped_plate();
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
            "number": 5, "name": "5.5 mm drill", "shape": {"kind": "drill", "point_angle": 118},
            "diameter": 5.5, "flute_length": 40, "length": 60,
            "cutting": {"spindle_rpm": 3000, "feed": 300, "plunge_feed": 150}}}),
    );
    let drill = |face: &str| {
        json!({"name": "Holes", "kind": {"type": "drill"}, "tool": 5,
               "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": face}}],
               "depths": {"bottom": -5}})
    };
    let id = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": drill("F10:hole0.wall")}),
    )["operation"]
        .clone();
    let posted = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let text = posted["text"].as_str().unwrap().to_owned();
    assert_eq!(
        posted["warnings"],
        json!([
            "Holes: Ø5.5 drill for Ø5 holes: 0.5 mm oversize. Tick Accept Oversize in the drilling \
                if it is meant (clearance holes)."
        ]),
        "{posted:#}"
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id,
               "changes": {"kind": {"type": "drill", "oversize_ok": true}}}),
    );
    let posted = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert!(posted.get("warnings").is_none(), "{posted:#}");
    assert_eq!(
        posted["text"].as_str().unwrap(),
        text,
        "the program is the same"
    );
    // A tapped hole: over its tap drill (6 less 1).
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": drill("F9:hole0.wall")}),
    );
    let posted = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let warned = posted["warnings"][0].as_str().unwrap_or_default();
    assert!(
        warned.contains("over the tap drill Ø5 of its M6x1 - 6H holes"),
        "{posted:#}"
    );
}
/// A drilling drills at its plunge feed and its panel hides the feed: a
/// Spot with a spindle speed and a plunge feed, its tool without speeds,
/// posts.
#[test]
fn a_drilling_needs_no_feed_only_its_plunge_feed() {
    let mut doc = tapped_plate();
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
            "number": 9, "name": "4 mm chamfer mill", "shape": {"kind": "chamfer", "angle": 90},
            "diameter": 4, "flute_length": 6, "length": 50}}),
    );
    let id = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "name": "Spot", "kind": {"type": "drill", "cycle": "spot"}, "tool": 9,
            "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": "F10:hole0.wall"}}],
            "depths": {"bottom": -1},
            "cutting": {"spindle_rpm": 1000, "plunge_feed": 39}}}),
    )["operation"]
        .clone();
    let posted = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let text = posted["text"].as_str().unwrap_or_default();
    assert!(text.contains("F39"), "{posted:#}");
    // Every cycle, with a twist drill without speeds too.
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
            "number": 10, "name": "5 mm drill", "shape": {"kind": "drill", "point_angle": 118},
            "diameter": 5, "flute_length": 40, "length": 60}}),
    );
    for cycle in ["auto", "drill", "spot", "dwell", "peck", "chip_break"] {
        for tool in [9, 10] {
            command(
                &mut doc,
                json!({"cmd": "cam_operation_edit", "operation": id, "changes": {
                    "kind": {"type": "drill", "cycle": cycle, "dwell": 1}, "tool": tool}}),
            );
            let posted = query(&doc, json!({"query": "cam_post", "setup": 1}));
            let text = posted["text"].as_str().unwrap_or_default();
            assert!(text.contains("F39"), "{cycle} T{tool}: {posted:#}");
        }
    }
}

/// Make Hole Operations (HR2a): the tapped plate's holes in groups, each
/// with its drill (the M6 holes their 5 mm tap drill), and the
/// operations that drill them: one Spot for all (a spot drill at hand,
/// to the smallest drill's diameter) before one Drill a group, each kept
/// to its group by its Hole Selection. They add and post as they are.
#[test]
fn make_hole_operations_plans_a_spot_and_a_drill_a_group() {
    let mut doc = tapped_plate();
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
            "number": 7, "name": "6 mm spot drill", "shape": {"kind": "spot_drill", "point_angle": 90},
            "diameter": 6, "flute_length": 10, "length": 50,
            "cutting": {"spindle_rpm": 3000, "feed": 300, "plunge_feed": 150}}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"stock_material": "aluminium_6061"}}),
    );
    // Not tapped here (that is the next test's: this machine is too fast
    // for a tap).
    let plan = query(
        &doc,
        json!({"query": "cam_hole_plan", "setup": 1, "tap": false}),
    );
    let rows = plan["rows"].as_array().unwrap();
    assert!(!rows.is_empty(), "{plan:#}");
    let ops = plan["operations"].as_array().unwrap();
    assert_eq!(ops[0]["name"], json!("Spot"), "{plan:#}");
    assert_eq!(ops[0]["tool"], json!(7), "{plan:#}");
    assert_eq!(ops[0]["kind"]["cycle"], json!("spot"), "{plan:#}");
    let ticked = rows.iter().filter(|r| r["ticked"] == json!(true)).count();
    assert_eq!(ops.len(), ticked + 1, "{plan:#}");
    // The tapped group: Same Thread and its tap drill (T2, 5 mm).
    let tapped = ops
        .iter()
        .find(|o| o["kind"]["holes"]["mode"] == json!("same_thread"))
        .unwrap_or_else(|| panic!("{plan:#}"));
    assert_eq!(tapped["tool"], json!(2), "{plan:#}");
    assert!(
        tapped["name"].as_str().unwrap().starts_with("Drill M6x1"),
        "{plan:#}"
    );
    // Unticked: left out, and the Spot's range keeps off its holes.
    let first = rows.iter().find(|r| r["ticked"] == json!(true)).unwrap()["group"].clone();
    let fewer = query(
        &doc,
        json!({"query": "cam_hole_plan", "setup": 1, "skip_groups": [first], "tap": false}),
    );
    assert_eq!(
        fewer["operations"].as_array().unwrap().len(),
        ops.len() - 1,
        "{fewer:#}"
    );
    // Drill only: no Spot.
    let plain = query(
        &doc,
        json!({"query": "cam_hole_plan", "setup": 1, "spot": false}),
    );
    assert!(
        plain["operations"]
            .as_array()
            .unwrap()
            .iter()
            .all(|o| o["kind"]["cycle"] != json!("spot")),
        "{plain:#}"
    );
    // Added as planned (one batch: the tools not at hand, then the
    // operations) and posted; the made tools have the calculator's speeds.
    let mut batch: Vec<Value> = plan["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| json!({"cmd": "cam_tool_put", "machine": t["machine"], "tool": t["tool"]}))
        .collect();
    batch.extend(
        ops.iter()
            .map(|o| json!({"cmd": "cam_operation_add", "setup": 1, "operation": o})),
    );
    command(&mut doc, Value::Array(batch));
    let posted = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert!(
        posted["text"].as_str().unwrap().contains("T7"),
        "{posted:#}"
    );
}

/// Make Hole Operations without a fitting drill (HR2a): the plan puts one
/// in the machine, made to the holes and named to be checked, under the
/// next free number; the batch of tools then operations adds as it is.
#[test]
fn make_hole_operations_makes_a_drill_none_fits() {
    let mut doc = tapped_plate();
    let plan = query(
        &doc,
        json!({"query": "cam_hole_plan", "setup": 1,
               "tool_search": {"skip": ["setup", "machine", "crib"]}}),
    );
    assert!(
        plan["message"]
            .as_str()
            .unwrap()
            .contains("no Stock Material"),
        "{plan:#}"
    );
    // The user's default material when the setup has none: speeds for
    // it, the setup unchanged.
    let plan = query(
        &doc,
        json!({"query": "cam_hole_plan", "setup": 1, "material": "steel_1040",
               "tool_search": {"skip": ["setup", "machine", "crib"]}}),
    );
    assert!(
        plan["message"].as_str().unwrap().contains("your default"),
        "{plan:#}"
    );
    assert!(
        plan["tools"][0]["tool"]["cutting"]["spindle_rpm"]
            .as_f64()
            .unwrap_or(0.0)
            > 0.0,
        "{plan:#}"
    );
    // With a material, a made tool has the calculator's speeds.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"stock_material": "aluminium_6061"}}),
    );
    let plan = query(
        &doc,
        json!({"query": "cam_hole_plan", "setup": 1,
               "tool_search": {"skip": ["setup", "machine", "crib"]}}),
    );
    let tools = plan["tools"].as_array().unwrap();
    let made = tools
        .iter()
        .find(|t| t["tool"]["shape"]["kind"] == json!("drill"))
        .unwrap_or_else(|| panic!("{plan:#}"));
    assert!(
        made["tool"]["name"]
            .as_str()
            .unwrap()
            .contains("(made, check)"),
        "{plan:#}"
    );
    assert!(
        made["tool"]["cutting"]["spindle_rpm"]
            .as_f64()
            .unwrap_or(0.0)
            > 0.0,
        "{plan:#}"
    );
    let number = made["tool"]["number"].clone();
    assert!(
        plan["operations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["tool"] == number),
        "{plan:#}"
    );
    let mut batch: Vec<Value> = tools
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
    command(&mut doc, Value::Array(batch));
}

/// Make Hole Operations' spot tool (HR2a): a spot drill at hand before a
/// chamfer mill at hand; a chamfer mill at hand before a library's spot
/// drill; its depth from its cone.
#[test]
fn the_spot_tool_is_a_spot_drill_at_hand_first() {
    let mut doc = tapped_plate();
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
            "number": 8, "name": "10 mm chamfer mill", "shape": {"kind": "chamfer", "angle": 90, "tip_diameter": 0.5},
            "diameter": 10, "flute_length": 10, "length": 50}}),
    );
    let plan = query(
        &doc,
        json!({"query": "cam_hole_plan", "setup": 1, "spot_diameter": 4.5}),
    );
    assert_eq!(plan["spot"]["number"], json!(8), "{plan:#}");
    // (4.5 - 0.5) / 2 / tan 45°.
    assert_eq!(plan["spot"]["depth"], json!(2.0), "{plan:#}");
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
            "number": 9, "name": "8 mm spot drill", "shape": {"kind": "spot_drill", "point_angle": 90},
            "diameter": 8, "flute_length": 10, "length": 50}}),
    );
    let plan = query(
        &doc,
        json!({"query": "cam_hole_plan", "setup": 1, "spot_diameter": 4.5}),
    );
    assert_eq!(plan["spot"]["number"], json!(9), "{plan:#}");
    assert_eq!(plan["spot"]["depth"], json!(2.25), "{plan:#}");
}

/// Make Hole Operations taps the tapped groups after their drills (H7a): a Tap
/// of the same holes (Same Thread) to the thread's
/// depth, with a cutting tap of the thread at hand, else one made to it
/// (its tap drill the plan's drill, named to be checked); off with
/// `tap: false`. Added and generated, the drilled-first check passes and
/// the program taps.
#[test]
fn make_hole_operations_taps_the_tapped_holes() {
    let mut doc = tapped_plate();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"stock_material": "aluminium_6061"}}),
    );
    let plan = query(&doc, json!({"query": "cam_hole_plan", "setup": 1}));
    let ops = plan["operations"].as_array().unwrap();
    let tap = ops.last().unwrap();
    assert_eq!(tap["name"], json!("Tap M6x1 - 6H"), "{plan:#}");
    assert_eq!(tap["kind"]["cycle"], json!("tapping"), "{plan:#}");
    assert_eq!(
        tap["kind"]["holes"]["mode"],
        json!("same_thread"),
        "{plan:#}"
    );
    let drill = ops
        .iter()
        .find(|o| {
            o["kind"]["holes"]["mode"] == json!("same_thread") && o["kind"]["cycle"].is_null()
        })
        .unwrap_or_else(|| panic!("{plan:#}"));
    // The blind hole's drill ends in its point at the floor (Z-8): a tap
    // could go to where the 118° drill is still 5 mm wide.
    assert_eq!(drill["depths"]["bottom"], json!(-8.0), "{plan:#}");
    let wide = -8.0 + 2.5 / 59f64.to_radians().tan();
    let cleared = |clearance: f64| {
        let clear = query(
            &doc,
            json!({"query": "cam_hole_plan", "setup": 1, "tap_clearance": clearance}),
        );
        clear["operations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["kind"]["cycle"] == json!("tapping"))
            .unwrap_or_else(|| panic!("{clear:#}"))["depths"]["bottom"]
            .as_f64()
            .unwrap()
    };
    // Tap Clear of Blind Bottom keeps it that much higher (a blind hole).
    assert!((cleared(0.0) - wide).abs() < 2e-3, "{}", cleared(0.0));
    assert!((cleared(1.0) - wide - 1.0).abs() < 2e-3);
    // Left out, the program had `G33.1 Z-6.498 K1`, down to that width,
    // though a rigid tap runs on past it (mitcad#6477): three pitches now.
    let bottom = tap["depths"]["bottom"].as_f64().unwrap();
    assert!((bottom - wide - 3.0).abs() < 2e-3, "{plan:#}");
    assert!(
        plan["rows"]
            .to_string()
            .contains("The tap stops three pitches above the blind bottom"),
        "{plan:#}"
    );
    // No tap anywhere: one made to the thread.
    let made = plan["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["tool"]["shape"]["kind"] == json!("tap"))
        .unwrap_or_else(|| panic!("{plan:#}"));
    assert_eq!(
        made["tool"]["name"],
        json!("M6x1 tap (made, check)"),
        "{plan:#}"
    );
    assert_eq!(made["tool"]["shape"]["pitch"], json!(1.0), "{plan:#}");
    assert_eq!(made["tool"]["shape"]["tap_drill"], json!(5.0), "{plan:#}");
    assert_eq!(made["tool"]["number"], tap["tool"], "{plan:#}");
    let row = plan["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["tap"].is_object())
        .unwrap_or_else(|| panic!("{plan:#}"));
    assert!(
        row["note"]
            .as_str()
            .unwrap()
            .contains("tap drill, then tapped"),
        "{plan:#}"
    );
    // This machine's slowest speed is too fast for the tap: said.
    let message = plan["message"].as_str().unwrap();
    assert!(
        message.contains("gets no speeds: This tap should run at"),
        "{plan:#}"
    );
    // Off: no Tap, and the row says so.
    let off = query(
        &doc,
        json!({"query": "cam_hole_plan", "setup": 1, "tap": false}),
    );
    assert!(
        off["operations"]
            .as_array()
            .unwrap()
            .iter()
            .all(|o| o["kind"]["cycle"] != json!("tapping")),
        "{off:#}"
    );
    assert!(
        off.to_string().contains("Tap Threaded Holes is off"),
        "{off:#}"
    );
    // Added, generated (the drilled-first check passes) and posted.
    // The tap's speeds by hand, as on this machine (its slowest speed).
    let mut batch: Vec<Value> = plan["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            let mut tool = t["tool"].clone();
            if tool["shape"]["kind"] == json!("tap") {
                tool["cutting"] = json!({"spindle_rpm": 8000, "feed": 8000, "plunge_feed": 8000});
            }
            json!({"cmd": "cam_tool_put", "machine": t["machine"], "tool": tool})
        })
        .collect();
    batch.extend(
        ops.iter()
            .map(|o| json!({"cmd": "cam_operation_add", "setup": 1, "operation": o})),
    );
    command(&mut doc, Value::Array(batch));
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let states: Vec<&Value> = generated["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| &o["state"])
        .collect();
    assert!(
        states.iter().all(|s| **s == json!("up_to_date")),
        "{generated:#}"
    );
    // On a fresh plate, a tap of the thread in the machine is taken.
    let machine = made["machine"].clone();
    let mut doc = tapped_plate();
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": machine, "tool": {
            "number": 40, "name": "M6 spiral flute tap", "shape": {"kind": "tap", "pitch": 1.0},
            "diameter": 6, "flute_length": 20, "length": 60}}),
    );
    let again = query(&doc, json!({"query": "cam_hole_plan", "setup": 1}));
    let tap = again["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["kind"]["cycle"] == json!("tapping"))
        .unwrap_or_else(|| panic!("{again:#}"));
    assert_eq!(tap["tool"], json!(40), "{again:#}");
}

/// A drilling with Auto Top starts where the earlier operations cut the
/// stock down about its holes: after a
/// Facing to Z-2 at Z-2, with its Retract 2 above; without the Facing
/// (suppressed), at the stock's top; with a Top of its own, there.
#[test]
fn a_drilling_starts_where_the_stock_is_cut_down() {
    let mut doc = tapped_plate();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"post": {"canned_cycles": true}}}),
    );
    let face = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "facing"}, "tool": 1, "depths": {"bottom": -2}}}),
    )["operation"]
        .clone();
    let plan = query(
        &doc,
        json!({"query": "cam_hole_plan", "setup": 1, "spot": false, "tap": false}),
    );
    let mut batch: Vec<Value> = plan["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            let mut tool = t["tool"].clone();
            if tool.get("cutting").is_none_or(Value::is_null) {
                tool["cutting"] = json!({"spindle_rpm": 8000, "feed": 500, "plunge_feed": 300});
            }
            json!({"cmd": "cam_tool_put", "machine": t["machine"], "tool": tool})
        })
        .collect();
    batch.extend(
        plan["operations"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| json!({"cmd": "cam_operation_add", "setup": 1, "operation": o})),
    );
    command(&mut doc, Value::Array(batch));
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let drills: Vec<&Value> = generated["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["name"].as_str().unwrap_or("").starts_with("Drill"))
        .collect();
    assert!(!drills.is_empty(), "{generated:#}");
    for d in &drills {
        assert_eq!(d["state"], json!("up_to_date"), "{generated:#}");
        // The height with its unit for the person, for agents and the log
        // as before (mitcad#6648).
        assert!(
            notes_of(d).iter().any(|n| n.message
                == "Starts at Z-2 mm, where the earlier operations cut the stock down to (Auto Top)."
                && n.agent_text().starts_with("Starts at Z-2, where")),
            "{generated:#}"
        );
    }
    let text = query(&doc, json!({"query": "cam_post", "setup": 1}))["text"]
        .as_str()
        .unwrap()
        .to_owned();
    // Plain moves on this machine: down to the Retract, 2 above.
    assert!(text.contains("G0 Z0\n"), "{text}");
    // A drilling the Facing already cut below (to Z-1, the Facing at Z-2):
    // the stock's top as before, with a note, no failure.
    let shallow = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "drill", "cycle": "spot"}, "tool": drills_tool(&plan),
            "inputs": [{"kind": "point", "at": {"point": [20, 20, 10]}}],
            "depths": {"bottom": -1}}}),
    )["operation"]
        .clone();
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let spot = generated["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == shallow)
        .unwrap();
    assert_eq!(spot["state"], json!("up_to_date"), "{generated:#}");
    assert!(
        notes_of(spot).iter().any(|n| n.message
            == "The earlier operations already cut the stock down to Z-2 mm here, below this drilling's Bottom: it only drills air."
            && n.agent_text().contains(" down to Z-2 here,")),
        "{generated:#}"
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_delete", "operation": shallow}),
    );
    // Without the Facing: the stock's top, as before.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": face, "changes": {"suppressed": true}}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    for d in generated["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["name"].as_str().unwrap_or("").starts_with("Drill"))
    {
        assert!(
            !d["notes"].to_string().contains("Starts at"),
            "{generated:#}"
        );
    }
    let text = query(&doc, json!({"query": "cam_post", "setup": 1}))["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(!text.contains("G0 Z0\n"), "{text}");
}

/// A generated operation's notes, read back.
fn notes_of(operation: &Value) -> Vec<FeatureError> {
    operation["notes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|n| FeatureError::from_text(n.as_str().unwrap()))
        .collect()
}

/// The tool of a plan's first operation.
fn drills_tool(plan: &Value) -> Value {
    plan["operations"][0]["tool"].clone()
}
