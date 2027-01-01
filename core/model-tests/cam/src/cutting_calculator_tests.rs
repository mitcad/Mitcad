// SPDX-License-Identifier: MIT
//! The speeds and feeds calculator (docs/cam.md "Speeds and feeds
//! calculator"): a setup's Stock Material, a tool's speeds per material
//! (kept by an edit that does not send them), the operations taking the
//! row for their setup's material (Auto values and the program), the
//! machine's spindle power and rigidity, and `cam_cutting_calculate` for a
//! tool's row and for an operation. On the mock kernel's box (40 x 30 x 10).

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

fn refused(doc: &Document<MockKernel>, asked: Value) -> String {
    doc.query(&asked.to_string())
        .expect_err("refused")
        .to_string()
}

/// A Haas-size mill (medium, 10,000 rpm, 7.5 kW) with a 10 mm 3-flute
/// carbide end mill (1) that has plain speeds and a row for 6061, and a
/// 10 mm carbide drill (2).
fn haas() -> Value {
    json!({
        "id": "vf3",
        "machine": {
            "name": "VF3",
            "controller": "linuxcnc",
            "travel": {"min": [0, 0, -500], "max": [1000, 500, 0]},
            "spindle": {"min_rpm": 0, "max_rpm": 10000, "spin_up_seconds": 2,
                        "nose_diameter": 60, "nose_length": 80, "power_kw": 7.5},
            "max_feed": 15000,
            "rapid_feed": 15000,
            "rigidity": "medium",
            "tool_changer": {"kind": "controller"}
        },
        "tools": {"tools": [
            {"number": 1, "name": "10 mm end mill", "shape": {"kind": "flat"}, "diameter": 10,
             "flute_length": 25, "length": 40, "flutes": 3, "tool_material": "carbide",
             "cutting": {"spindle_rpm": 5000, "feed": 800, "plunge_feed": 200},
             "cutting_data": [{"material": "aluminium_6061", "spindle_rpm": 9540,
                               "feed": 2003, "plunge_feed": 600}]},
            {"number": 2, "name": "10 mm drill", "shape": {"kind": "drill", "point_angle": 140},
             "diameter": 10, "flute_length": 40, "length": 60, "tool_material": "carbide",
             "cutting": {"spindle_rpm": 2000, "feed": 300, "plunge_feed": 300}}
        ]}
    })
}

fn part() -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": haas()},
            {"cmd": "cam_setup_add", "setup": {"machine": "vf3"}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "facing"}, "tool": 1, "depths": {"bottom": -1}}},
        ]),
    );
    doc
}

fn setup(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_setups"}))["setups"][0].clone()
}

fn machine(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_machines"}))["machines"][0].clone()
}

fn auto(doc: &Document<MockKernel>, key: &str) -> Value {
    let op = setup(doc)["operations"][0]["id"].as_u64().unwrap();
    query(
        doc,
        json!({"query": "cam_operation_auto", "setup": 1, "operation": op}),
    )["values"][key]
        .clone()
}

#[test]
fn the_stock_material_chooses_the_tools_row() {
    let mut doc = part();
    // From Body, and the body has no material: the tool's plain speeds.
    assert_eq!(setup(&doc)["stock_material"], json!({"from": "body"}));
    let rpm = auto(&doc, "spindle_rpm");
    assert_eq!(
        rpm,
        json!({"value": 5000.0, "source": "tool", "of": "cutting", "uncalculated": "no_material"})
    );
    // 6061: its row.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"stock_material": "aluminium_6061"}}),
    );
    // A cutting group's word means its built-in material (mitcad#7215).
    assert_eq!(
        setup(&doc)["stock_material"],
        json!({"material": "aluminum"})
    );
    let rpm = auto(&doc, "spindle_rpm");
    assert_eq!(rpm["value"], json!(9540.0), "{rpm}");
    assert_eq!(rpm["of"], json!("cutting_data"));
    assert_eq!(rpm["material"], json!("aluminum"));
    assert_eq!(rpm["material_name"], json!("Aluminum"));
    assert_eq!(auto(&doc, "feed")["value"], json!(2003.0));
    // The program runs the row's speed.
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let posted = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let text = posted["text"].as_str().unwrap();
    assert!(text.contains("S9540"), "{text}");
    assert!(!text.contains("S5000"), "{text}");
    // 4140, which the tool has no row for: worked out for it (104 m/min
    // without coolant), not the plain speeds.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"stock_material": "steel_4140"}}),
    );
    let rpm = auto(&doc, "spindle_rpm");
    assert_eq!(rpm["value"], json!(3310.0));
    assert_eq!(rpm["source"], json!("calculator"));
    assert_eq!(rpm["material"], json!("steel_4140"));
    assert_eq!(rpm["material_name"], json!("Alloy Steel 4140"));
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let posted = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert!(
        posted["text"].as_str().unwrap().contains("S3310"),
        "{posted}"
    );
    // Null clears it.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"stock_material": null}}),
    );
    assert!(setup(&doc).get("stock_material").is_none());
}

#[test]
fn an_edit_without_the_rows_keeps_them() {
    let mut doc = part();
    let edit = json!({"cmd": "cam_tool_put", "machine": "vf3", "tool": {
        "number": 1, "name": "10 mm end mill (renamed)", "shape": {"kind": "flat"},
        "diameter": 10, "flute_length": 25, "length": 40, "flutes": 3,
        "tool_material": "carbide",
        "cutting": {"spindle_rpm": 5000, "feed": 800, "plunge_feed": 200}}});
    command(&mut doc, edit.clone());
    let tool = machine(&doc)["tools"]["tools"][0].clone();
    assert_eq!(tool["name"], json!("10 mm end mill (renamed)"));
    assert_eq!(
        tool["cutting_data"][0]["spindle_rpm"],
        json!(9540.0),
        "{tool}"
    );
    // An empty list clears them; rows given replace them.
    let mut cleared = edit.clone();
    cleared["tool"]["cutting_data"] = json!([]);
    command(&mut doc, cleared);
    assert!(
        machine(&doc)["tools"]["tools"][0]
            .get("cutting_data")
            .is_none()
    );
    let mut rows = edit;
    rows["tool"]["cutting_data"] = json!([
        {"material": "steel_1040", "spindle_rpm": 3810, "feed": 571, "plunge_feed": 171}]);
    command(&mut doc, rows.clone());
    let tool = machine(&doc)["tools"]["tools"][0].clone();
    assert_eq!(tool["cutting_data"][0]["material"], json!("steel_1040"));
    // One row per material, each with sound speeds.
    let mut twice = rows.clone();
    twice["tool"]["cutting_data"] = json!([
        {"material": "steel_1040", "spindle_rpm": 3810, "feed": 571, "plunge_feed": 171},
        {"material": "steel_1040", "spindle_rpm": 3000, "feed": 500, "plunge_feed": 150}]);
    let e = doc.command(&twice.to_string()).unwrap_err().to_string();
    assert!(e.contains("Tool 1 has speeds for Steel 1040 twice."), "{e}");
    let mut bad = rows;
    bad["tool"]["cutting_data"] = json!([
        {"material": "steel_1040", "spindle_rpm": 3810, "feed": 0, "plunge_feed": 171}]);
    let e = doc.command(&bad.to_string()).unwrap_err().to_string();
    assert!(
        e.contains("Tool 1 in Steel 1040: The feed must be more than zero."),
        "{e}"
    );
}

#[test]
fn a_tools_row_is_safe_in_a_full_width_cut() {
    let doc = part();
    let tool = json!({"number": 1, "shape": {"kind": "flat"}, "diameter": 10,
        "flute_length": 25, "length": 40, "flutes": 3, "tool_material": "carbide"});
    let answer = query(
        &doc,
        json!({"query": "cam_cutting_calculate", "material": "aluminium_6061",
               "tool": tool, "machine": "vf3"}),
    );
    // Worked out as a slot: the table's chip load, no light-stepover raise.
    assert_eq!(answer["cut"], json!("slot"), "{answer}");
    assert_eq!(answer["row"]["spindle_rpm"], json!(9540.0));
    assert_eq!(answer["row"]["feed"], json!(2003.0)); // 0.07 x 3 x 9540
    assert_eq!(answer["row"]["material"], json!("aluminium_6061"));
    assert!(answer.get("changes").is_none());
    // A crib's machine the design does not have: its limits.
    let slow = query(
        &doc,
        json!({"query": "cam_cutting_calculate", "material": "steel_1040", "tool": tool,
               "machine": {"max_rpm": 1500, "max_feed": 10000, "power_kw": 11, "rigidity": "heavy"}}),
    );
    assert_eq!(slow["row"]["spindle_rpm"], json!(1500.0));
    assert_eq!(slow["row"]["feed"], json!(225.0)); // 0.05 x 3 x 1500
    assert!(
        slow["notes"][0]
            .as_str()
            .unwrap()
            .starts_with("1,500 rpm is the machine's top speed"),
        "{slow}"
    );
    // What it cannot do is said.
    let probe = json!({"number": 1, "shape": {"kind": "probe"}, "diameter": 4,
        "flute_length": 30, "length": 50});
    let e = refused(
        &doc,
        json!({"query": "cam_cutting_calculate", "material": "steel_1040", "tool": probe, "machine": "vf3"}),
    );
    assert!(
        e.contains("The calculator does not work out speeds for a probe: give them by hand."),
        "{e}"
    );
    let e = refused(
        &doc,
        json!({"query": "cam_cutting_calculate", "material": "steel_1040", "tool": tool}),
    );
    assert!(e.contains("Choose the machine the tool runs on."), "{e}");
}

#[test]
fn an_operations_values_for_its_cut() {
    let mut doc = part();
    let op = setup(&doc)["operations"][0]["id"].as_u64().unwrap();
    let e = refused(
        &doc,
        json!({"query": "cam_cutting_calculate", "setup": 1, "operation": op}),
    );
    assert!(e.contains("Choose the setup's Stock Material first"), "{e}");
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"stock_material": "aluminium_6061"}}),
    );
    let answer = query(
        &doc,
        json!({"query": "cam_cutting_calculate", "setup": 1, "operation": op}),
    );
    assert_eq!(answer["cut"], json!("face"), "{answer}");
    let changes = &answer["changes"];
    assert_eq!(changes["cutting"]["spindle_rpm"], json!(9540.0));
    // An end mill facing on a medium machine: 60 % of D across, 2 mm deep.
    assert_eq!(changes["stepover"], json!(6.0));
    assert_eq!(changes["depths"]["step_down"], json!(2.0));
    // The whole depths, so that the edit keeps the bottom.
    assert_eq!(changes["depths"]["bottom"], json!(-1.0));
    // Accepted, it is the operation's own and generates.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": op, "changes": changes.clone()}),
    );
    assert_eq!(
        auto(&doc, "stepover"),
        json!({"value": 6.0, "source": "set"})
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert_eq!(
        generated["setups"][0]["operations"][0]["state"],
        json!("up_to_date"),
        "{generated}"
    );
    // A Pocket asked before it is added: stepover 45 % of D, step down
    // half of D.
    let pocket = query(
        &doc,
        json!({"query": "cam_cutting_calculate", "setup": 1,
               "changes": {"kind": {"type": "pocket"}, "tool": 1, "depths": {"bottom": -5}}}),
    );
    assert_eq!(pocket["cut"], json!("pocket"), "{pocket}");
    assert_eq!(pocket["changes"]["stepover"], json!(4.5));
    assert_eq!(pocket["changes"]["depths"]["step_down"], json!(5.0));
    assert_eq!(pocket["changes"]["depths"]["bottom"], json!(-5.0));
    // An Adaptive asked before it is added: deep and light, the feed
    // raised for the light stepover.
    let adaptive = query(
        &doc,
        json!({"query": "cam_cutting_calculate", "setup": 1,
               "changes": {"kind": {"type": "adaptive"}, "tool": 1, "depths": {"bottom": 0}}}),
    );
    assert_eq!(adaptive["cut"], json!("adaptive"), "{adaptive}");
    assert_eq!(adaptive["changes"]["stepover"], json!(1.2));
    assert_eq!(adaptive["changes"]["depths"]["step_down"], json!(25.0)); // the whole flute
    assert!(adaptive["changes"]["cutting"]["feed"].as_f64().unwrap() > 3000.0);
    // A drill with flood coolant: its speeds, no stepover and no levels.
    let drill = query(
        &doc,
        json!({"query": "cam_cutting_calculate", "setup": 1, "material": "steel_1040",
               "changes": {"kind": {"type": "drill"}, "tool": 2, "coolant": "flood"}}),
    );
    assert_eq!(drill["cut"], json!("hole"), "{drill}");
    assert_eq!(drill["changes"]["cutting"]["spindle_rpm"], json!(3340.0));
    assert!(drill["changes"].get("stepover").is_none());
    assert!(drill["changes"].get("depths").is_none());
    // Without coolant (an operation's default) steel runs at 0.8 of the
    // speed, and says so (calculator C1b).
    let dry = query(
        &doc,
        json!({"query": "cam_cutting_calculate", "setup": 1, "material": "steel_1040",
               "changes": {"kind": {"type": "drill"}, "tool": 2}}),
    );
    assert_eq!(
        dry["changes"]["cutting"]["spindle_rpm"],
        json!(2670.0),
        "{dry}"
    );
    assert!(dry["notes"].to_string().contains("No coolant"), "{dry}");
}

/// The shop's cutting data (calculator C1): no file gives the defaults
/// (8 mill and 6 router materials, no shop numbers); a save writes the
/// user library's file, a stale version is refused, a damaged file is
/// refused in words; the calculator takes the shop's numbers and says so.
#[test]
fn the_shops_cutting_data_file_and_the_calculator() {
    let _library = crate::USER_LIBRARY
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let user = mitcad_model::testing::temp::unique_temp_dir("cam-cutting-data");
    mitcad_model::cam::library::set_user_cam_library(Some(user.clone()));
    let mut doc = part();
    let data = query(&doc, json!({"query": "cam_cutting_data"}));
    assert_eq!(data["version"], json!(0), "{data}");
    assert_eq!(data["mill_materials"].as_array().unwrap().len(), 8);
    assert_eq!(data["router_materials"].as_array().unwrap().len(), 6);
    assert_eq!(data["shop"], json!({}));
    assert_eq!(data["materials"].as_array().unwrap().len(), 15);
    let brass = data["materials"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["material"] == json!("brass_c360"))
        .unwrap();
    assert!(brass["defaults"]["carbide_vc"].as_f64().unwrap() > 0.0);
    // Shop numbers for brass (only brass: other tests use steel and 6061).
    let before = query(
        &doc,
        json!({"query": "cam_cutting_calculate", "setup": 1, "material": "brass_c360",
               "changes": {"kind": {"type": "drill"}, "tool": 2, "coolant": "flood"}}),
    );
    assert!(before.get("shop").is_none(), "{before}");
    // The operation's empty fields are the design's: this computer's file
    // changes no saved program (mitcad#8008).
    stock(&mut doc, json!("brass_c360"));
    let empty = auto(&doc, "spindle_rpm");
    assert_eq!(empty["value"], json!(6360.0), "{empty}");
    let saved = command(
        &mut doc,
        json!({"cmd": "cam_cutting_data_put", "expected_version": 0, "data": {
            "mill_materials": ["steel_1040", "brass_c360"],
            "router_materials": ["mdf"],
            "shop": {"brass_c360": {"carbide_drill_vc": 40, "carbide_vc": 90}}}}),
    );
    assert_eq!(saved["version"], json!(1), "{saved}");
    assert_eq!(auto(&doc, "spindle_rpm"), empty);
    let data = query(&doc, json!({"query": "cam_cutting_data"}));
    assert_eq!(data["version"], json!(1));
    assert_eq!(data["mill_materials"], json!(["steel_1040", "brass_c360"]));
    assert_eq!(data["shop"]["brass_c360"]["carbide_drill_vc"], json!(40.0));
    let after = query(
        &doc,
        json!({"query": "cam_cutting_calculate", "setup": 1, "material": "brass_c360",
               "changes": {"kind": {"type": "drill"}, "tool": 2, "coolant": "flood"}}),
    );
    assert_eq!(after["shop"], json!(true), "{after}");
    assert!(
        (after["vc"].as_f64().unwrap() - 40.0).abs() < 1.0,
        "{after}"
    );
    // A save from version 0 again: changed elsewhere since.
    let stale = doc
        .command(
            &json!({"cmd": "cam_cutting_data_put", "expected_version": 0, "data": {
                "mill_materials": ["steel_1040"], "router_materials": ["mdf"]}})
            .to_string(),
        )
        .expect_err("stale")
        .to_string();
    assert!(stale.contains("exists already"), "{stale}");
    // An empty list and a bad number are refused in words.
    for (data, words) in [
        (
            json!({"mill_materials": [], "router_materials": ["mdf"]}),
            "list is empty",
        ),
        (
            json!({"mill_materials": ["mdf"], "router_materials": ["mdf"],
                   "shop": {"mdf": {"hss_vc": -3}}}),
            "not a number above zero",
        ),
    ] {
        let e = doc
            .command(
                &json!({"cmd": "cam_cutting_data_put", "expected_version": 1, "data": data})
                    .to_string(),
            )
            .expect_err("refused")
            .to_string();
        assert!(e.contains(words), "{words}: {e}");
    }
    // A damaged file: the query refuses in words, the calculator uses
    // MitCad's numbers and says so.
    std::fs::write(user.join("cam/cutting-data.json"), "{ not json").unwrap();
    let e = doc
        .query(&json!({"query": "cam_cutting_data"}).to_string())
        .expect_err("damaged")
        .to_string();
    assert!(e.contains("cannot be read"), "{e}");
    let fallback = query(
        &doc,
        json!({"query": "cam_cutting_calculate", "setup": 1, "material": "brass_c360",
               "changes": {"kind": {"type": "drill"}, "tool": 2, "coolant": "flood"}}),
    );
    assert!(fallback.get("shop").is_none(), "{fallback}");
    assert!(
        fallback["notes"]
            .to_string()
            .contains("MitCad's own numbers"),
        "{fallback}"
    );
    mitcad_model::cam::library::set_user_cam_library(None);
    mitcad_model::testing::temp::remove_temp(&user);
}

/// A Contour's Width of Cut: none, a slot as before; a
/// share of the tool or a length narrower than it, a side cut that wide
/// with its feed raised for the thinner chip and the side cut's deeper
/// step down; the whole tool or more, a slot. The toolpath never reads it.
#[test]
fn a_contours_width_of_cut_makes_it_a_side_cut() {
    let mut doc = part();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"stock_material": "aluminium_6061"}}),
    );
    let ask = |doc: &Document<MockKernel>, kind: Value| {
        query(
            doc,
            json!({"query": "cam_cutting_calculate", "setup": 1,
                   "changes": {"kind": kind, "tool": 1, "depths": {"bottom": -10}}}),
        )
    };
    let slot = ask(&doc, json!({"type": "contour", "side": "outside"}));
    assert_eq!(slot["cut"], json!("slot"), "{slot}");
    let side = ask(
        &doc,
        json!({"type": "contour", "side": "outside", "width_of_cut": {"percent": 30}}),
    );
    assert_eq!(side["cut"], json!("side_cut"), "{side}");
    let feed = |a: &Value| a["changes"]["cutting"]["feed"].as_f64().unwrap();
    let step = |a: &Value| a["changes"]["depths"]["step_down"].as_f64().unwrap();
    assert!(feed(&side) > feed(&slot), "{side} {slot}");
    assert!(step(&side) > step(&slot), "{side} {slot}");
    // A Contour has no stepover of its own to fill in.
    assert!(side["changes"].get("stepover").is_none(), "{side}");
    // 3 mm on the 10 mm tool is the same 30 %.
    let mm = ask(
        &doc,
        json!({"type": "contour", "side": "outside", "width_of_cut": {"length": "3 mm"}}),
    );
    assert_eq!(mm["changes"], side["changes"]);
    // The whole tool: a slot.
    let full = ask(
        &doc,
        json!({"type": "contour", "side": "outside", "width_of_cut": {"percent": 100}}),
    );
    assert_eq!(full["cut"], json!("slot"), "{full}");
    assert_eq!(full["changes"], slot["changes"]);
    // A Height of Cut is the cut's height in place of
    // the step down, which it leaves as it is; a 20 mm slot in steel on
    // the 7.5 kW spindle costs feed, not height; taller than the flutes
    // is refused.
    let steel = |height: Value| {
        query(
            &doc,
            json!({"query": "cam_cutting_calculate", "setup": 1, "material": "steel_4140",
                   "changes": {"kind": {"type": "contour", "side": "outside",
                                        "height_of_cut": height},
                               "tool": 1, "depths": {"bottom": -10}}}),
        )
    };
    let low = steel(json!({"length": 2}));
    let high = steel(json!({"percent": 200}));
    assert!(low["changes"].get("depths").is_none(), "{low}");
    assert!(high["changes"].get("depths").is_none(), "{high}");
    assert!(feed(&high) < feed(&low), "{high} {low}");
    assert!(
        high["notes"].to_string().contains("The feed is cut back"),
        "{high}"
    );
    let e = refused(
        &doc,
        json!({"query": "cam_cutting_calculate", "setup": 1,
               "changes": {"kind": {"type": "contour", "height_of_cut": {"length": 30}},
                           "tool": 1, "depths": {"bottom": -10}}}),
    );
    assert!(
        e.contains("The Height of Cut 30 mm is taller than the tool's 25 mm flutes"),
        "{e}"
    );
    // Kept with the Contour (the toolpath check: cam_tests).
    let added = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "contour", "side": "outside", "width_of_cut": {"percent": 30}},
            "tool": 1, "depths": {"bottom": -10}}}),
    );
    let op = added["operation"].clone();
    // More than 100 % is refused.
    let e = doc
        .command(
            &json!({"cmd": "cam_operation_edit", "operation": op,
                    "changes": {"kind": {"type": "contour", "width_of_cut": {"percent": 150}}}})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(e.contains("at most 100 %"), "{e}");
}

/// No spindle power given: a heavy cut is said, a light
/// one not.
#[test]
fn a_heavy_cut_on_a_machine_of_unknown_power_is_said() {
    let mut doc = part();
    let mut m = haas();
    m["machine"]["spindle"]
        .as_object_mut()
        .unwrap()
        .remove("power_kw");
    command(&mut doc, json!({"cmd": "cam_machine_put", "machine": m}));
    let ask = |height: f64| {
        query(
            &doc,
            json!({"query": "cam_cutting_calculate", "setup": 1, "material": "steel_4140",
                   "changes": {"kind": {"type": "contour", "height_of_cut": {"length": height}},
                               "tool": 1, "depths": {"bottom": -10}}}),
        )
    };
    let heavy = ask(20.0);
    assert!(
        heavy["notes"]
            .to_string()
            .contains("spindle power is not given"),
        "{heavy}"
    );
    let light = ask(0.5);
    assert!(
        !light["notes"]
            .to_string()
            .contains("spindle power is not given"),
        "{light}"
    );
}

/// The reported pocket (mitcad#8008): 8 mm deep in a block, a 1/4" flat end
/// mill with longer flutes, on a machine of a rigidity and a spindle power;
/// Step Down, speed and feeds empty.
fn router(rigidity: &str, power: Option<f64>, rows: Value) -> Value {
    json!({
        "id": "router",
        "machine": {
            "name": "Router",
            "controller": "linuxcnc",
            "travel": {"min": [0, 0, -200], "max": [600, 400, 0]},
            "spindle": {"min_rpm": 6000, "max_rpm": 24000, "spin_up_seconds": 2,
                        "nose_diameter": 50, "nose_length": 80, "power_kw": power},
            "max_feed": 5000,
            "rapid_feed": 6000,
            "rigidity": rigidity,
            "tool_changer": {"kind": "manual"}
        },
        "tools": {"tools": [
            {"number": 1, "name": "1/4 in end mill", "shape": {"kind": "flat"}, "diameter": 6.35,
             "flute_length": 20, "length": 35, "flutes": 2, "tool_material": "carbide",
             "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300},
             "cutting_data": rows},
            {"number": 2, "name": "Probe", "shape": {"kind": "probe"}, "diameter": 4,
             "flute_length": 30, "length": 50}
        ]}
    })
}

fn put_router(
    doc: &mut Document<MockKernel>,
    rigidity: &str,
    power: impl Into<Option<f64>>,
    rows: Value,
) {
    command(
        doc,
        json!({"cmd": "cam_machine_put", "machine": router(rigidity, power.into(), rows)}),
    );
}

fn pulley_pocket() -> Document<MockKernel> {
    const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "Deep", "value": 3},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [5, 5], "width": 30, "height": 20},
            {"cmd": "cam_machine_put", "machine": router("router", Some(0.8), json!([]))},
            {"cmd": "cam_setup_add", "setup": {"machine": "router", "stock_material": "hardwood"}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "name": "Pocket 1", "kind": {"type": "pocket"}, "tool": 1,
                "inputs": [{"kind": "region", "sketch": "F3", "region": R}],
                "depths": {"bottom": -8}}},
        ]),
    );
    doc
}

fn number(doc: &Document<MockKernel>, key: &str) -> f64 {
    let entry = auto(doc, key);
    entry["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("{key}: {entry}"))
}

fn edit(doc: &mut Document<MockKernel>, changes: Value) {
    let op = setup(doc)["operations"][0]["id"].clone();
    command(
        doc,
        json!({"cmd": "cam_operation_edit", "operation": op, "changes": changes}),
    );
}

fn stock(doc: &mut Document<MockKernel>, material: Value) {
    command(
        doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"stock_material": material}}),
    );
}

fn state(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0]["state"].clone()
}

/// Generates the setup; the panel, the toolpath, the program and the setup
/// sheet then all have the values the panel shows. The program.
fn all_agree(doc: &mut Document<MockKernel>) -> String {
    command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert_eq!(state(doc), json!("up_to_date"));
    let (rpm, feed, plunge) = (
        number(doc, "spindle_rpm"),
        number(doc, "feed"),
        number(doc, "plunge_feed"),
    );
    let step = number(doc, "step_down");
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let path = &paths["operations"][0];
    assert!(path.get("error").is_none(), "{path}");
    assert_eq!(path["spindle_rpm"], json!(rpm));
    // The levels: the heights the tool goes across at.
    let moves = path["toolpath"]["moves"].as_array().unwrap();
    let mut levels = vec![0.0];
    for pair in moves.windows(2) {
        let z = |m: &Value| m["to"][2].as_f64().unwrap();
        if pair[1]["kind"] == json!("line") && z(&pair[0]) == z(&pair[1]) && z(&pair[1]) < 0.0 {
            levels.push(z(&pair[1]));
        }
    }
    levels.sort_by(|a, b| b.total_cmp(a));
    assert_eq!(levels.last(), Some(&-8.0), "{levels:?}");
    for pair in levels.windows(2) {
        assert!(pair[0] - pair[1] <= step + 1e-6, "{step}: {levels:?}");
    }
    let posted = query(doc, json!({"query": "cam_post", "setup": 1}));
    let text = posted["text"].as_str().unwrap().to_owned();
    for word in [format!("S{rpm}"), format!("F{feed}"), format!("F{plunge}")] {
        assert!(text.contains(&word), "{word}: {text}");
    }
    let sheet = query(
        doc,
        json!({"query": "cam_setup_sheet", "setup": 1, "design": "Pulley"}),
    );
    let html = sheet["html"].as_str().unwrap();
    for shown in [
        format!("{rpm} rpm"),
        format!("{feed} mm/min"),
        format!("{plunge} mm/min"),
    ] {
        assert!(html.contains(&shown), "{shown}: {html}");
    }
    text
}

/// The reported case (mitcad#8008): an empty Step Down, speed and feeds take
/// the calculator's values for the setup's stock and machine, in the panel,
/// the toolpath, the program and the setup sheet alike; another material,
/// rigidity or power changes them and puts the toolpath out of date; nothing
/// is written into the operation.
#[test]
fn empty_fields_follow_the_stock_and_the_machine() {
    let mut doc = pulley_pocket();
    // A quarter of the diameter on a router, not the whole of it.
    let step = auto(&doc, "step_down");
    assert_eq!(step["value"], json!(1.5), "{step}");
    assert_eq!(step["source"], json!("calculator"));
    assert_eq!(step["material"], json!("wood_oak"));
    assert_eq!(number(&doc, "spindle_rpm"), 17540.0); // 350 m/min
    assert_eq!(number(&doc, "feed"), 4873.0);
    // The ramp's share of the same feed.
    assert!((number(&doc, "ramp_feed") - 0.7 * 4873.0).abs() < 1e-6);
    let oak = all_agree(&mut doc);

    // Saved and opened again: the same, with the fields still empty.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let op = &file["cam"]["setups"][0]["operations"][0];
    assert!(op["depths"].get("step_down").is_none(), "{op}");
    let mut doc = Document::from_json(&saved, MockKernel::default()).unwrap();
    doc.recompute();
    assert_eq!(state(&doc), json!("up_to_date"));
    assert_eq!(all_agree(&mut doc), oak);

    // A stiffer machine with the same tool, then another material.
    put_router(&mut doc, "medium", 0.8, json!([]));
    assert_eq!(state(&doc), json!("out_of_date"));
    assert_eq!(number(&doc, "step_down"), 3.1);
    assert_ne!(all_agree(&mut doc), oak);
    stock(&mut doc, json!("mdf"));
    assert_eq!(state(&doc), json!("out_of_date"));
    assert_eq!(number(&doc, "spindle_rpm"), 20050.0);
    all_agree(&mut doc);

    // A weak spindle alone: less deep, at the same feed.
    stock(&mut doc, json!("hardwood"));
    put_router(&mut doc, "router", 0.1, json!([]));
    let step = auto(&doc, "step_down");
    assert_eq!(step["value"], json!(1.1), "{step}");
    assert_eq!(step["limit"], json!("power"));
    assert_eq!(number(&doc, "feed"), 4873.0);
    all_agree(&mut doc);
    // With the depth the operation's own, by an expression: slower.
    edit(
        &mut doc,
        json!({"depths": {"bottom": -8, "step_down": "Deep / 2"}}),
    );
    assert_eq!(auto(&doc, "step_down")["source"], json!("set"));
    let feed = auto(&doc, "feed");
    assert_eq!(feed["limit"], json!("power"), "{feed}");
    assert!((3200.0..3300.0).contains(&feed["value"].as_f64().unwrap()));
    all_agree(&mut doc);
    // Both its own: they stay, and Generate says it is too much.
    edit(&mut doc, json!({"cutting": {"feed": 4800}}));
    assert_eq!(
        auto(&doc, "feed"),
        json!({"value": 4800.0, "source": "set"})
    );
    let made = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert!(
        made.to_string()
            .contains("more than 80 % of the spindle's 0.1 kW"),
        "{made}"
    );
    // Without a power given nothing is held to it; both cleared are Auto
    // again.
    put_router(&mut doc, "router", None, json!([]));
    edit(
        &mut doc,
        json!({"depths": {"bottom": -8}, "cutting": {"feed": null}}),
    );
    assert_eq!(all_agree(&mut doc), oak);
}

/// What bounds the empty fields and what they are where the calculator has no
/// answer: the tool's row is a ceiling, the machine's limits hold, a Contour's
/// calculator-only sizes and a wide Adaptive load do not make a cut deeper,
/// and without a material or with a tool it does not know the tool's own
/// values stay, with why.
#[test]
fn the_tools_row_and_the_machine_bound_the_empty_fields() {
    let mut doc = pulley_pocket();
    let row = |rpm: f64, feed: f64, plunge: f64| json!([{"material": "hardwood", "spindle_rpm": rpm, "feed": feed, "plunge_feed": plunge}]);
    put_router(&mut doc, "router", 0.8, row(12000.0, 900.0, 200.0));
    for (key, value) in [
        ("spindle_rpm", 12000.0),
        ("feed", 900.0),
        ("plunge_feed", 200.0),
    ] {
        let entry = auto(&doc, key);
        assert_eq!(entry["value"], json!(value), "{key}: {entry}");
        assert_eq!(entry["of"], json!("cutting_data"), "{key}: {entry}");
    }
    assert_eq!(number(&doc, "step_down"), 1.5);
    all_agree(&mut doc);
    // A row over the calculator's values raises none.
    put_router(&mut doc, "router", 0.8, row(24000.0, 5000.0, 4000.0));
    assert_eq!(number(&doc, "spindle_rpm"), 17540.0);
    assert_eq!(number(&doc, "feed"), 4873.0);

    let mut slow = router("router", Some(0.8), json!([]));
    slow["machine"]["spindle"]["max_rpm"] = json!(12000);
    slow["machine"]["max_feed"] = json!(2000);
    command(&mut doc, json!({"cmd": "cam_machine_put", "machine": slow}));
    let (rpm, feed) = (auto(&doc, "spindle_rpm"), auto(&doc, "feed"));
    assert_eq!(
        (&rpm["value"], &rpm["limit"]),
        (&json!(12000.0), &json!("max_rpm"))
    );
    assert_eq!(
        (&feed["value"], &feed["limit"]),
        (&json!(2000.0), &json!("max_feed"))
    );

    put_router(&mut doc, "medium", None, json!([]));
    let asked = |doc: &Document<MockKernel>, kind: Value, tool: u32| {
        query(
            doc,
            json!({"query": "cam_operation_auto", "setup": 1,
                   "changes": {"kind": kind, "tool": tool, "depths": {"bottom": -8}}}),
        )["values"]
            .clone()
    };
    let contour = asked(&doc, json!({"type": "contour", "side": "outside"}), 1);
    assert_eq!(contour["step_down"]["value"], json!(3.1), "{contour}");
    let narrow = asked(
        &doc,
        json!({"type": "contour", "side": "outside", "width_of_cut": {"percent": 10}}),
        1,
    );
    assert_eq!(narrow, contour);
    let light = asked(&doc, json!({"type": "adaptive"}), 1);
    assert_eq!(light["step_down"]["value"], json!(19.0), "{light}");
    let wide = asked(&doc, json!({"type": "adaptive", "optimal_load": 4}), 1);
    assert_eq!(wide["step_down"]["value"], json!(3.1), "{wide}");
    // One pass, as before.
    let carve = asked(&doc, json!({"type": "v_carve"}), 1);
    assert!(carve.get("step_down").is_none(), "{carve}");

    let unknown = asked(&doc, json!({"type": "pocket"}), 2);
    assert_eq!(
        unknown["step_down"]["uncalculated"],
        json!("not_calculated")
    );
    stock(&mut doc, Value::Null);
    let step = auto(&doc, "step_down");
    assert_eq!(step["value"], json!(6.35), "{step}");
    assert_eq!(step["uncalculated"], json!("no_material"));
    assert_eq!(number(&doc, "spindle_rpm"), 18000.0);
}

/// A router that feeds 5000 mm/min across and 400 down (mitcad#8003): the Auto
/// values, Calculate… and a tool's row plunge within it and cut across faster;
/// the ways of an Adaptive Clearing up and down stay within it on the same
/// path; the values are kept with the design, and ones that are no limit are
/// refused.
#[test]
fn a_slower_z_axis_bounds_what_goes_down() {
    let slow = |changes: &[(&str, Value)]| {
        let mut machine = router("router", Some(0.8), json!([]));
        for (key, value) in changes {
            machine["machine"][*key] = value.clone();
        }
        json!({"cmd": "cam_machine_put", "machine": machine})
    };
    let limits = [("max_feed_z", json!(400)), ("acceleration_z", json!(100))];
    let mut doc = pulley_pocket();
    assert_eq!(number(&doc, "plunge_feed"), 2436.0);
    command(&mut doc, slow(&limits));
    let plunge = auto(&doc, "plunge_feed");
    assert_eq!(
        (&plunge["value"], &plunge["limit"]),
        (&json!(400.0), &json!("max_feed_z")),
        "{plunge}"
    );
    assert_eq!(number(&doc, "feed"), 4873.0);
    all_agree(&mut doc);
    let op = setup(&doc)["operations"][0]["id"].clone();
    let asked = query(
        &doc,
        json!({"query": "cam_cutting_calculate", "setup": 1, "operation": op}),
    );
    assert_eq!(asked["plunge_feed"], json!(400.0), "{asked}");
    assert!(asked["feed"].as_f64().unwrap() > 2000.0, "{asked}");
    let tool = json!({"number": 1, "shape": {"kind": "flat"}, "diameter": 10,
        "flute_length": 25, "length": 40, "flutes": 3, "tool_material": "carbide"});
    for machine in [
        json!("router"),
        json!({"max_rpm": 24000, "max_feed": 5000, "max_feed_z": 400}),
    ] {
        for material in ["mdf", "aluminium_6061"] {
            let row = query(
                &doc,
                json!({"query": "cam_cutting_calculate", "material": material,
                       "tool": tool, "machine": machine}),
            )["row"]
                .clone();
            assert_eq!(row["plunge_feed"], json!(400.0), "{material}: {row}");
            assert!(row["feed"].as_f64().unwrap() > 2000.0, "{material}: {row}");
        }
    }

    let saved = doc.to_json();
    let mut doc = Document::from_json(&saved, MockKernel::default()).unwrap();
    doc.recompute();
    assert_eq!(doc.to_json(), saved);
    assert_eq!(machine(&doc)["machine"]["max_feed_z"], json!(400.0));
    assert_eq!(machine(&doc)["machine"]["acceleration_z"], json!(100.0));

    edit(
        &mut doc,
        json!({"kind": {"type": "adaptive", "lift_height": 0.5}}),
    );
    let made = |doc: &mut Document<MockKernel>| {
        let made = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
        assert!(!made.to_string().contains("maximum Z feed"), "{made}");
        let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
        let path = &paths["operations"][0]["toolpath"]["moves"];
        let ends: Vec<Value> = path
            .as_array()
            .unwrap_or_else(|| panic!("{paths}"))
            .iter()
            .map(|m| m["to"].clone())
            .collect();
        ends
    };
    let held = made(&mut doc);
    command(&mut doc, slow(&[]));
    assert_eq!(made(&mut doc), held);

    for (key, value, says) in [
        ("max_feed_z", json!(0), "maximum Z feed must be above zero"),
        (
            "acceleration_z",
            json!(-1),
            "Z acceleration must be above zero",
        ),
    ] {
        let e = doc
            .command(&slow(&[(key, value)]).to_string())
            .unwrap_err()
            .to_string();
        assert!(e.contains(says), "{e}");
    }
}
