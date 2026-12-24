// SPDX-License-Identifier: MIT
//! CAM through the JSON api (mitcad#1013) on the mock kernel: a 40 x 30
//! block `h` high (F2.b0) with a pocket profile on a second sketch (F3),
//! a router with a flat end mill and a drill, one setup with facing, a
//! pocket, an outside contour and a hole; values with units (inches),
//! toolpaths generated and marked out of date by a change of the model
//! (and up to date again by its undo), the G-code in millimetres and
//! inches, a pocket on a round face whose arcs stay arcs, refusals in
//! words, the design file's `cam` section read back (and read tolerantly;
//! one that cannot be read opens the design without its CAM, mitcad#2581,
//! and a design recovered from autosave takes it over from its file,
//! mitcad#2587)
//! and the machine library's files; a setup's eye kept in the design and
//! undone; inputs picked in each placement of a component placed twice
//! outlined where that placement puts them; values that name a parameter
//! follow its rename and refuse its delete.

use serde_json::{Value, json};

use mitcad_model::cam::library::set_user_cam_library;
use mitcad_model::file::{FileError, FileFormat};
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model::testing::temp::{remove_temp, unique_temp_dir};
use mitcad_model::{Document, EdgeName, FaceName};
use mitcad_model_api::DocumentApi;

#[path = "auto_bottom_tests.rs"]
mod auto_bottom_tests;

#[path = "clamp_height_tests.rs"]
mod clamp_height_tests;
// Machines and Tools…' libraries and tool tables (mitcad#2839).
#[path = "tool_library_2839_tests.rs"]
mod tool_library_2839_tests;
// Standard tool libraries and tool cribs.
#[path = "standard_tool_library_tests.rs"]
mod standard_tool_library_tests;
// Open outlines cut beside the line, away from the part or on its side,
// with their tangential extension.
#[path = "heights_from_model_tests.rs"]
mod heights_from_model_tests;
#[path = "open_contour_tests.rs"]
mod open_contour_tests;
#[path = "work_zero_box_points_tests.rs"]
mod work_zero_box_points_tests;
// H2a drilling cycles.
#[path = "bore_h2c_tests.rs"]
mod bore_h2c_tests;
#[path = "drill_cycle_h2a_tests.rs"]
mod drill_cycle_h2a_tests;
#[path = "tap_h2b_tests.rs"]
mod tap_h2b_tests;
// Toolpath patterns (PT1).
#[path = "pattern_earlier_6477_tests.rs"]
mod pattern_earlier_6477_tests;
#[path = "pattern_pt1_tests.rs"]
mod pattern_pt1_tests;
#[path = "sort_pt3_tests.rs"]
mod sort_pt3_tests;
// Hole selection: the holes of a setup's bodies (H1a).
#[path = "holes_h1a_tests.rs"]
mod holes_h1a_tests;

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

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was taken: {result}"),
        Err(e) => e.to_string(),
    }
}

/// The block: `h` = 10, a 40 x 30 rectangle on XY extruded `h` (F2.b0),
/// and a 12 x 10 rectangle at (10, 10) on a second sketch (F3).
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "h", "value": 10},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": "h"}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [10, 10], "width": 12, "height": 10},
        ]),
    );
    doc
}

/// A router on grbl with a 6 mm flat end mill (1) and a 5 mm drill (2).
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
             "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}},
            {"number": 2, "shape": {"kind": "drill", "point_angle": 118}, "diameter": 5,
             "flute_length": 15, "length": 25,
             "cutting": {"spindle_rpm": 10000, "feed": 400, "plunge_feed": 200}}
        ]}
    })
}

/// The block with the router and one setup (the stock 1 mm above the
/// block, the work zero at its top's front left corner): facing, a pocket
/// on F3's profile 0.125 in deep, an outside contour of F1's profile and
/// a hole at (20, 15).
fn machined() -> Document<MockKernel> {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": router()}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 1}}}),
    );
    assert_eq!(added["setup"], json!(1));
    for operation in [
        json!({"kind": {"type": "facing"}, "tool": 1}),
        json!({"kind": {"type": "pocket"}, "tool": 1,
               "inputs": [{"kind": "region", "sketch": "F3", "region": R}],
               "depths": {"bottom": "-0.125 in"}}),
        json!({"kind": {"type": "contour", "side": "outside"}, "tool": 1,
               "inputs": [{"kind": "region", "sketch": "F1", "region": R}],
               "depths": {"bottom": -11}}),
        json!({"kind": {"type": "drill"}, "tool": 2,
               "inputs": [{"kind": "point", "at": {"point": [20, 15, 10]}}],
               "depths": {"bottom": -11}}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
    }
    doc
}

fn operations(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"]
        .as_array()
        .unwrap()
        .clone()
}

fn states(doc: &Document<MockKernel>) -> Vec<String> {
    operations(doc)
        .iter()
        .map(|o| o["state"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn setups_and_operations_are_added_edited_moved_deleted_and_undone() {
    let mut doc = machined();
    let setups = query(&doc, json!({"query": "cam_setups"}));
    let setup = &setups["setups"][0];
    assert_eq!(setup["name"], json!("Setup 1"));
    // The design's only machine is the setup's.
    assert_eq!(setup["machine"], json!("router"));
    assert_eq!(setup["effective_dialect"], json!("grbl"));
    // The stock: the block's box 1 mm higher, in work coordinates from
    // its top's front left corner.
    assert_eq!(setup["work"]["origin"], json!([0.0, 0.0, 11.0]));
    assert_eq!(setup["work"]["stock_min"], json!([0.0, 0.0, -11.0]));
    assert_eq!(setup["work"]["stock_max"], json!([40.0, 30.0, 0.0]));
    assert_eq!(setup["work"]["bodies_top"], json!(-1.0));
    let names: Vec<&str> = setup["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Facing 1", "Pocket 1", "Contour 1", "Drill 1"]);
    let ids: Vec<u64> = setup["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].as_u64().unwrap())
        .collect();
    assert_eq!(ids, [2, 3, 4, 5]);
    assert!(states(&doc).iter().all(|s| s == "not_generated"));
    // The pocket's bottom is kept as typed.
    assert_eq!(
        setup["operations"][1]["depths"]["bottom"],
        json!("-0.125 in")
    );

    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": 3,
               "changes": {"name": "Window", "stepover": 2.5}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_move", "operation": 5, "index": 0}),
    );
    let names: Vec<String> = operations(&doc)
        .iter()
        .map(|o| o["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(names, ["Drill 1", "Facing 1", "Window", "Contour 1"]);
    assert_eq!(operations(&doc)[2]["stepover"], json!(2.5));
    // A null clears an optional value.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": 3, "changes": {"stepover": null}}),
    );
    assert!(operations(&doc)[2].get("stepover").is_none());
    command(
        &mut doc,
        json!({"cmd": "cam_operation_delete", "operation": 4}),
    );
    assert_eq!(operations(&doc).len(), 3);
    let undone = command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(undone["label"], json!("Delete CAM Operation"));
    assert_eq!(operations(&doc).len(), 4);

    // A second setup by name, moved first, then deleted.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"name": "Back side", "work_offset": 2}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_move", "setup": "back side", "index": 0}),
    );
    let setups = query(&doc, json!({"query": "cam_setups"}));
    assert_eq!(setups["setups"][0]["name"], json!("Back side"));
    assert_eq!(setups["setups"][0]["work_offset"], json!(2));
    command(
        &mut doc,
        json!({"cmd": "cam_setup_delete", "setup": "Back side"}),
    );
    assert_eq!(
        query(&doc, json!({"query": "cam_setups"}))["setups"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn tools_take_inches_and_the_design_s_parameters() {
    let mut doc = machined();
    let put = command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
            "number": 3, "shape": {"kind": "bull", "corner_radius": "0.02 in"},
            "diameter": "0.25 in", "flute_length": "h",
            "cutting": {"spindle_rpm": 16000, "feed": "40 in", "plunge_feed": 250}}}),
    );
    let tool = &put["tool"];
    assert_eq!(tool["number"], json!(3));
    assert!((tool["diameter"].as_f64().unwrap() - 6.35).abs() < 1e-9);
    assert!((tool["shape"]["corner_radius"].as_f64().unwrap() - 0.508).abs() < 1e-9);
    assert_eq!(tool["flute_length"], json!(10.0));
    // The stick-out: the flutes and 5 mm.
    assert_eq!(tool["length"], json!(15.0));
    assert!((tool["cutting"]["feed"].as_f64().unwrap() - 1016.0).abs() < 1e-9);
    assert_eq!(tool["name"], json!("6.35 mm bull nose end mill"));
    let machines = query(&doc, json!({"query": "cam_machines"}));
    let tools = machines["machines"][0]["tools"]["tools"]
        .as_array()
        .unwrap();
    assert_eq!(
        tools
            .iter()
            .map(|t| t["number"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert_eq!(machines["machines"][0]["used_by"], json!([1]));
    command(
        &mut doc,
        json!({"cmd": "cam_tool_delete", "machine": "router", "number": 3}),
    );
    let machines = query(&doc, json!({"query": "cam_machines"}));
    assert_eq!(
        machines["machines"][0]["tools"]["tools"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn toolpaths_are_generated_and_a_model_change_marks_them_out_of_date() {
    let mut doc = machined();
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let ops = generated["setups"][0]["operations"].as_array().unwrap();
    assert_eq!(ops.len(), 4);
    for op in ops {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
        assert!(op["cut_length"].as_f64().unwrap() > 0.0, "{op}");
        assert!(op["duration"].as_f64().unwrap() > 0.0, "{op}");
    }
    assert!(states(&doc).iter().all(|s| s == "up_to_date"));

    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let by_name = |name: &str| -> Value {
        paths["operations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["name"] == json!(name))
            .unwrap()
            .clone()
    };
    // The pocket goes 0.125 in (3.175 mm) below the stock's top, inside
    // its profile less the tool's radius.
    let pocket = by_name("Pocket 1");
    let bounds = &pocket["bounds"];
    assert!(
        (bounds[0][2].as_f64().unwrap() + 3.175).abs() < 1e-9,
        "{bounds}"
    );
    assert!(bounds[0][0].as_f64().unwrap() >= 13.0 - 1e-6, "{bounds}");
    assert!(bounds[1][0].as_f64().unwrap() <= 19.0 + 1e-6, "{bounds}");
    // The facing takes the stock down to the block's top.
    let facing = by_name("Facing 1");
    assert!((facing["bounds"][0][2].as_f64().unwrap() + 1.0).abs() < 1e-9);
    // The contour cuts through the stock; its corners are arcs.
    let contour = by_name("Contour 1");
    assert!((contour["bounds"][0][2].as_f64().unwrap() + 11.0).abs() < 1e-9);
    assert!(
        contour["toolpath"]["moves"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["kind"] == json!("arc"))
    );
    // The hole at (20, 15).
    let drill = by_name("Drill 1");
    assert_eq!(drill["tool"]["number"], json!(2));
    let moves = drill["toolpath"]["moves"].as_array().unwrap();
    assert!(moves.iter().any(|m| m["to"][0] == json!(20.0)
        && m["to"][1] == json!(15.0)
        && (m["to"][2].as_f64().unwrap() + 11.0).abs() < 1e-9));

    // A taller block: the stock and every toolpath change.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "h", "value": 12}),
    );
    assert!(
        states(&doc).iter().all(|s| s == "out_of_date"),
        "{:?}",
        states(&doc)
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(
        states(&doc).iter().all(|s| s == "up_to_date"),
        "{:?}",
        states(&doc)
    );
    // So does an edit of the operation itself, but not its name.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": 3, "changes": {"name": "Window"}}),
    );
    assert_eq!(states(&doc)[1], "up_to_date");
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": 3,
               "changes": {"depths": {"bottom": -2}}}),
    );
    assert_eq!(states(&doc)[1], "out_of_date");
    // A suppressed operation is neither computed nor written.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": 2, "changes": {"suppressed": true}}),
    );
    assert_eq!(states(&doc)[0], "suppressed");
    let generated = command(&mut doc, json!({"cmd": "cam_generate"}));
    assert_eq!(
        generated["setups"][0]["operations"][0]["state"],
        json!("suppressed")
    );
    assert!(states(&doc)[1..].iter().all(|s| s == "up_to_date"));
}

#[test]
fn milling_checks_speeds_and_feeds_without_a_placement() {
    let mut doc = block();
    let mut machine = router();
    machine["machine"]["max_feed"] = json!(3000.0);
    machine["machine"]["travel"]["max"][0] = json!(120.0);
    machine["machine"]["zones"] = json!([{
        "name": "the front clamp",
        "bounds": {"min": [90, 90, -110], "max": [150, 150, 20]},
    }]);
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": machine}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"machine": "router"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "contour", "side": "outside"}, "tool": 1,
            "inputs": [{"kind": "region", "sketch": "F1", "region": R}],
            // A sketch region has no floor to take an automatic Bottom from.
            "depths": {"bottom": -10},
            "cutting": {"spindle_rpm": 30000, "feed": 4000},
        }}),
    );

    let check = |doc: &mut Document<MockKernel>, skipped, expected: &[(&str, bool)]| {
        let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
        let generated = &generated["setups"][0];
        let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
        assert_eq!(generated["operations"][0]["state"], "up_to_date");
        assert_eq!(generated["spatial_checks_skipped"], json!(skipped));
        assert_eq!(paths["spatial_checks_skipped"], json!(skipped));
        assert_eq!(generated["findings"], paths["findings"]);
        let findings = paths["findings"].as_array().unwrap();
        assert_eq!(findings.len(), expected.len(), "{findings:?}");
        for &(text, spatial) in expected {
            let finding = findings
                .iter()
                .find(|finding| finding["message"].as_str().unwrap().contains(text))
                .unwrap_or_else(|| panic!("{text}: {findings:?}"));
            assert_eq!(finding["operation"], 0);
            assert_eq!(finding["at"].is_array(), spatial);
        }
    };
    let limits = [
        (
            "the spindle speed is outside what the spindle can do",
            false,
        ),
        ("a feed is faster than the machine can cut", false),
    ];
    let mut placed = limits.to_vec();
    placed.extend([
        ("the tool goes beyond the machine's travel", true),
        ("runs into the front clamp", true),
    ]);

    // A design made before placement was set still generates after reopening.
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert!(saved["cam"]["setups"][0].get("placement").is_none());
    let mut doc = Document::from_json(&saved.to_string(), MockKernel::default()).unwrap();
    doc.recompute();
    check(&mut doc, true, &limits);

    let placement = json!([100.0, 100.0, -70.0]);
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"placement": placement}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"name": "Contour setup"}}),
    );
    let mut doc = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    doc.recompute();
    let setups = query(&doc, json!({"query": "cam_setups"}));
    assert_eq!(setups["setups"][0]["placement"], placement);
    assert_eq!(
        setups["setups"][0]["work"]["origin"],
        json!([0.0, 0.0, 10.0])
    );
    check(&mut doc, false, &placed);

    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"placement": null}}),
    );
    check(&mut doc, true, &limits);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": 2,
               "changes": {"cutting": {"spindle_rpm": 24000, "feed": 3000}}}),
    );
    check(&mut doc, true, &[]);
}

#[test]
fn a_setup_is_written_in_millimetres_or_inches() {
    let mut doc = machined();
    let post = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert_eq!(post["dialect"], json!("grbl"));
    assert_eq!(post["extension"], json!("nc"));
    assert_eq!(post["units"], json!("millimetres"));
    let text = post["text"].as_str().unwrap();
    assert!(text.lines().any(|l| l.contains("G21")), "{text}");
    assert!(!text.lines().any(|l| l.contains("G20")), "{text}");
    assert!(
        text.lines()
            .any(|l| l.starts_with("G2 ") || l.starts_with("G3 ")),
        "{text}"
    );
    // Every operation by its name, the tools changed by hand on grbl.
    for name in ["(Facing 1)", "(Pocket 1)", "(Contour 1)", "(Drill 1)"] {
        assert!(text.contains(name), "{name}: {text}");
    }
    assert!(text.lines().any(|l| l.starts_with("M0")), "{text}");

    let inches = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "units": "inches"}),
    );
    assert_eq!(inches["units"], json!("inches"));
    let text = inches["text"].as_str().unwrap();
    assert!(text.lines().any(|l| l.contains("G20")), "{text}");
    assert!(!text.lines().any(|l| l.contains("G21")), "{text}");
    // The pocket's floor, 0.125 in down.
    assert!(text.contains("Z-0.125"), "{text}");

    // The setup's own units and another dialect.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1,
               "changes": {"post": {"units": "inches"}, "dialect": "linuxcnc"}}),
    );
    let post = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert_eq!(post["dialect"], json!("linuxcnc"));
    assert_eq!(post["extension"], json!("ngc"));
    assert!(post["text"].as_str().unwrap().contains("G20"));
    let dialects = query(&doc, json!({"query": "cam_dialects"}));
    assert!(dialects["dialects"].as_array().unwrap().len() >= 7);
}

#[test]
fn a_pocket_on_a_round_face_keeps_its_arcs() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": router()}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 1}}}),
    );
    // A round floor 4 mm above the block's base: its boundary a circle.
    let face: FaceName = format!("F2:end({R})").parse().unwrap();
    doc.kernel().face_boundaries.borrow_mut().insert(
        face.to_string(),
        vec![(
            EdgeName::new(face.clone(), face.clone()),
            Curve3::Conic {
                center: [20.0, 15.0, 4.0],
                normal: [0.0, 0.0, 1.0],
                x_axis: [1.0, 0.0, 0.0],
                major: 8.0,
                minor: 8.0,
                start: 0.0,
                end: 2.0 * std::f64::consts::PI,
                closed: true,
            },
        )],
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "pocket"}, "tool": 1,
            "inputs": [{"kind": "face", "body": "F2.b0", "face": face.to_string()}]}}),
    );
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let pocket = &paths["operations"][0];
    assert!(pocket.get("error").is_none(), "{pocket}");
    // Down to the face: 4 above the base is 7 below the stock's top.
    assert!((pocket["bounds"][0][2].as_f64().unwrap() + 7.0).abs() < 1e-9);
    // Within the circle less the tool's radius.
    assert!(pocket["bounds"][1][0].as_f64().unwrap() <= 25.0 + 1e-6);
    assert!(
        pocket["toolpath"]["moves"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["kind"] == json!("arc"))
    );
}

#[test]
fn refusals_say_what_is_wrong_in_words() {
    let mut doc = machined();
    let cases = [
        (
            json!({"cmd": "cam_operation_add", "setup": 1,
                   "operation": {"kind": {"type": "pocket"}, "tool": 9}}),
            "The setup's machine has no tool 9.",
        ),
        (
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {"tool": 1}}),
            "An operation needs its kind: Facing, Contour, Trace, Pocket, Adaptive Clearing, Rest Machining, Drill, Helical Bore, Thread Milling, Deburr, 3D Roughing, Raster Finishing, Waterline Finishing, Horizontal Finishing, Round Finishing, or on a lathe Turn Facing, Turn Roughing, Turn Finishing, Grooving, Parting Off or Threading.",
        ),
        (
            json!({"cmd": "cam_setup_add", "setup": {"machine": "mill"}}),
            "The design keeps no such machine: put the machine in first.",
        ),
        (
            json!({"cmd": "cam_machine_delete", "machine": "router"}),
            "A setup uses the machine: choose another machine for it first.",
        ),
        (
            json!({"cmd": "cam_operation_edit", "operation": 3,
                   "changes": {"tabs": {"count": 4, "width": 5, "height": 2}}}),
            "Holding tabs are for contours.",
        ),
        (
            json!({"cmd": "cam_operation_delete", "operation": 99}),
            "There is no such CAM operation.",
        ),
        (
            json!({"cmd": "cam_setup_add", "setup": {"bodies": ["F9.b0"]}}),
            "A body of the setup is not in the design at the timeline marker.",
        ),
    ];
    for (command, message) in cases {
        assert_eq!(refused(&mut doc, command.clone()), message, "{command}");
    }
    // An operation that cannot be computed says why, and the program is
    // not written without it.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "name": "Clear", "kind": {"type": "pocket"}, "tool": 1}}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let clear = &generated["setups"][0]["operations"][4];
    assert_eq!(clear["state"], json!("failed"));
    assert_eq!(
        clear["error"],
        json!("The operation has no region to clear: pick faces or sketch profiles.")
    );
    let error = doc
        .query(&json!({"query": "cam_post", "setup": 1}).to_string())
        .unwrap_err()
        .to_string();
    assert_eq!(
        error,
        "Clear: The operation has no region to clear: pick faces or sketch profiles."
    );
}

#[test]
fn the_cam_section_is_saved_and_read_back() {
    let plain = block();
    assert!(!plain.to_json().contains("\"cam\""));

    let mut doc = machined();
    command(&mut doc, json!({"cmd": "cam_generate"}));
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file["cam"]["version"], json!(1));
    assert_eq!(file["cam"]["machines"][0]["id"], json!("router"));
    assert_eq!(
        file["cam"]["setups"][0]["operations"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert!(file["cam"]["setups"][0]["operations"][0]["generated"].is_string());
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(reopened.to_json(), saved);
    // A document read from a file builds its bodies before it is used.
    reopened.recompute();
    assert_eq!(
        query(&reopened, json!({"query": "cam_setups"})),
        query(&doc, json!({"query": "cam_setups"}))
    );
    // Generated before the save, up to date after it.
    assert!(states(&reopened).iter().all(|s| s == "up_to_date"));

    // Fields a newer MitCad adds inside the section are ignored.
    let mut newer = file.clone();
    newer["cam"]["setups"][0]["clamping_plan"] = json!([{"name": "vise"}]);
    newer["cam"]["setups"][0]["operations"][1]["engagement"] = json!(0.3);
    newer["cam"]["machines"][0]["probe"] = json!({"kind": "touch"});
    let read = Document::from_json(&newer.to_string(), MockKernel::default()).unwrap();
    assert_eq!(read.to_json(), saved);

    // Two operations with one id: the section cannot be read, and the
    // design opens without it (mitcad#2581, the next test).
    let mut twice = file.clone();
    twice["cam"]["setups"][0]["operations"][1]["id"] = json!(2);
    let read = Document::from_json(&twice.to_string(), MockKernel::default()).unwrap();
    assert_eq!(
        read.unknown_fields().unreadable_cam.as_deref(),
        Some("two setups or operations have the same id")
    );
    assert!(!read.to_json().contains("\"cam\""));
}

/// The open warning of a design whose CAM section could not be read
/// (mitcad#2581), before what is wrong with it.
const UNREADABLE: &str = "the design's CAM could not be read, so it opened without its machines, \
                          setups and operations: ";

fn file_value(path: &std::path::Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// A design whose CAM section this build cannot read (mitcad#2581: a
/// value of another build, two operations with one id) opens with its
/// model and drawings as the file has them and without its CAM, with a
/// warning that says what is wrong; Save As leaves the file as it is,
/// saving over it drops the CAM (the save path's flag the application
/// asks by). A section that reads, and a controller of another build
/// (mitcad#2531), open with their CAM; a file broken elsewhere, invalid
/// JSON and an unsupported version are still refused.
#[test]
fn a_cam_section_that_cannot_be_read_opens_the_design_without_it() {
    let mut doc = machined();
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(&mut doc, json!({"cmd": "cam_generate"}));
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert_eq!(file["drawings"].as_array().unwrap().len(), 1);
    // What the design opens as: the file without its CAM.
    let mut without = file.clone();
    without.as_object_mut().unwrap().remove("cam");
    let model_only = Document::from_json(&without.to_string(), MockKernel::default())
        .unwrap()
        .to_json();
    assert!(model_only.contains("\"drawings\""));

    let mut twice = file.clone();
    twice["cam"]["setups"][0]["operations"][1]["id"] = json!(2);
    let mut malformed = file.clone();
    malformed["cam"]["setups"] = json!("none");
    let mut not_a_section = file.clone();
    not_a_section["cam"] = json!(5);
    let cases = [
        (
            "two operations with one id",
            &twice,
            Some("two setups or operations have the same id"),
        ),
        ("a malformed value", &malformed, None),
        ("not a section", &not_a_section, None),
    ];
    for (what, case, reason) in cases {
        let mut opened = Document::from_json(&case.to_string(), MockKernel::default())
            .unwrap_or_else(|e| panic!("{what}: the design does not open: {e}"));
        assert_eq!(
            opened.to_json(),
            model_only,
            "{what}: the model and drawings as written"
        );
        let warnings = opened.load_warnings().to_vec();
        assert_eq!(warnings.len(), 1, "{what}: {warnings:?}");
        let said = warnings[0]
            .strip_prefix(UNREADABLE)
            .unwrap_or_else(|| panic!("{what}: {}", warnings[0]));
        assert!(!said.is_empty(), "{what}: the warning says what is wrong");
        if let Some(reason) = reason {
            assert_eq!(said, reason, "{what}");
        }
        let unknown = opened.unknown_fields();
        assert_eq!(unknown.unreadable_cam.as_deref(), Some(said), "{what}");
        assert!(unknown.fields.is_empty(), "{what}");
        assert_eq!(unknown.not_read(), ["cam"], "{what}");
        opened.recompute();
        let cam = query(&opened, json!({"query": "cam_setups"}));
        assert_eq!(cam["machines"], json!([]), "{what}");
        assert_eq!(cam["setups"], json!([]), "{what}");
        let answer = query(&opened, json!({"query": "unknown_fields"}));
        assert_eq!(answer["fields"], json!(["cam"]), "{what}");
        assert_eq!(
            answer["unreadable"],
            json!([{"field": "cam", "reason": said}]),
            "{what}"
        );
        assert_eq!(answer["message"], json!(warnings[0]), "{what}");
    }

    // With a field a newer MitCad wrote too: both warnings, each worded
    // for its own case, and the save's warning names both.
    let mut both = twice.clone();
    both["future_notes"] = json!([]);
    let opened = Document::from_json(&both.to_string(), MockKernel::default()).unwrap();
    assert_eq!(
        opened.load_warnings(),
        [
            "this design was written by a newer MitCad: the field `future_notes` was not read"
                .to_owned(),
            format!("{UNREADABLE}two setups or operations have the same id"),
        ]
    );
    let unknown = opened.unknown_fields();
    assert_eq!(unknown.not_read(), ["cam", "future_notes"]);
    assert_eq!(
        unknown.dropping_warning().as_deref(),
        Some(
            "saving over this design drops its CAM (machines, setups and operations), which this \
             MitCad could not read, and the field `future_notes` that a newer MitCad wrote"
        )
    );

    // Read from a file: Save As keeps that file as it is, saving over it
    // drops the CAM, and the save path's flag says so first.
    let dir = unique_temp_dir("unreadable-cam");
    let path = dir.join("design.mitcad");
    let other = dir.join("copy.mitcad");
    let text = twice.to_string();
    std::fs::write(&path, &text).unwrap();
    let opened = Document::load_design(&path, MockKernel::default()).unwrap();
    assert_eq!(opened.fields_dropped_by_saving(&path), ["cam"]);
    assert!(opened.fields_dropped_by_saving(&other).is_empty());
    let answer = query(
        &opened,
        json!({"query": "unknown_fields", "path": path.display().to_string()}),
    );
    assert_eq!(answer["fields"], json!(["cam"]));
    assert_eq!(
        answer["unreadable"],
        json!([{"field": "cam", "reason": "two setups or operations have the same id"}])
    );
    assert_eq!(
        answer["message"],
        "saving over this design drops its CAM (machines, setups and operations), which this \
         MitCad could not read"
    );
    let answer = query(
        &opened,
        json!({"query": "unknown_fields", "path": other.display().to_string()}),
    );
    assert_eq!(answer, json!({"fields": [], "file": answer["file"]}));
    opened.save_file(&other, FileFormat::Single).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "Save As");
    assert!(file_value(&other).get("cam").is_none());
    assert_eq!(opened.fields_dropped_by_saving(&path), ["cam"]);
    opened.save_file(&path, FileFormat::Single).unwrap();
    let written = file_value(&path);
    assert!(written.get("cam").is_none());
    assert_eq!(written["drawings"], file["drawings"]);
    assert_eq!(written["features"], file["features"]);
    assert!(opened.fields_dropped_by_saving(&path).is_empty());
    let reopened = Document::load_design(&path, MockKernel::default()).unwrap();
    assert!(
        reopened.load_warnings().is_empty(),
        "{:?}",
        reopened.load_warnings()
    );
    remove_temp(&dir);

    // A section that reads opens with it, and so does a controller of
    // another build (mitcad#2531): nothing to warn about.
    let mut controller = file.clone();
    controller["cam"]["machines"][0]["machine"]["controller"] = json!("another_build_router");
    for case in [&file, &controller] {
        let mut opened = Document::from_json(&case.to_string(), MockKernel::default()).unwrap();
        assert!(
            opened.load_warnings().is_empty(),
            "{:?}",
            opened.load_warnings()
        );
        assert_eq!(opened.unknown_fields().unreadable_cam, None);
        let saved: Value = serde_json::from_str(&opened.to_json()).unwrap();
        assert_eq!(saved["cam"]["setups"], case["cam"]["setups"]);
        opened.recompute();
        let cam = query(&opened, json!({"query": "cam_setups"}));
        assert_eq!(
            cam["machines"][0]["controller"],
            case["cam"]["machines"][0]["machine"]["controller"]
        );
        assert_eq!(cam["setups"].as_array().unwrap().len(), 1);
    }

    // Broken elsewhere: refused as before, a broken CAM or not.
    let mut elsewhere = twice.clone();
    elsewhere["features"][1]["radus"] = json!("d1");
    match Document::from_json(&elsewhere.to_string(), MockKernel::default()) {
        Err(FileError::Schema(message)) => assert!(message.contains("radus"), "{message}"),
        other => panic!("a broken feature must be refused: {:?}", other.err()),
    }
    let mut newer_version = twice.clone();
    newer_version["version"] = json!(99);
    assert!(matches!(
        Document::from_json(&newer_version.to_string(), MockKernel::default()),
        Err(FileError::Version(_))
    ));
    assert!(matches!(
        Document::from_json("{\"format\": ", MockKernel::default()),
        Err(FileError::Syntax(_))
    ));
}

/// A design recovered from autosave (mitcad#2587) is read from text that
/// has neither the CAM section that could not be read nor the fields of a
/// newer MitCad: it takes them over from the file it will be saved over, so
/// that saving over that file is flagged as the design opened from it is.
#[test]
fn a_recovered_design_takes_what_its_file_has_not_read_from_the_file() {
    let mut doc = machined();
    command(&mut doc, json!({"cmd": "cam_generate"}));
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["cam"]["setups"][0]["operations"][1]["id"] = json!(2);
    file["future_notes"] = json!([]);
    let dir = unique_temp_dir("recovered-unreadable-cam");
    let path = dir.join("design.mitcad");
    let other = dir.join("copy.mitcad");
    let text = file.to_string();
    std::fs::write(&path, &text).unwrap();

    // Only the top level and the CAM section are read.
    let found = mitcad_model::file::fields_not_read(&text).unwrap();
    assert_eq!(found.file, None);
    assert_eq!(found.fields, ["future_notes"]);
    assert_eq!(
        found.unreadable_cam.as_deref(),
        Some("two setups or operations have the same id")
    );
    let readable = mitcad_model::file::fields_not_read(&doc.to_json()).unwrap();
    assert_eq!(readable.not_read(), Vec::<String>::new());
    assert!(matches!(
        mitcad_model::file::fields_not_read("{\"format\": \"mitcad\", \"version\": 99}"),
        Err(FileError::Version(_))
    ));
    assert!(matches!(
        mitcad_model::file::fields_not_read("{\"format\": "),
        Err(FileError::Syntax(_))
    ));

    // The autosaved text of the design opened from the file has neither.
    let opened = Document::load_design(&path, MockKernel::default()).unwrap();
    assert_eq!(
        opened.fields_dropped_by_saving(&path),
        ["cam", "future_notes"]
    );
    let recovered = Document::from_json(&opened.to_json(), MockKernel::default()).unwrap();
    assert!(recovered.fields_dropped_by_saving(&path).is_empty());

    // Taken over from the file: a save over it drops them, flagged first;
    // another file's save drops nothing.
    let kept = recovered.keep_fields_not_read(&path).unwrap();
    assert_eq!(kept.not_read(), ["cam", "future_notes"]);
    assert_eq!(recovered.unknown_fields(), kept);
    assert_eq!(
        recovered.fields_dropped_by_saving(&path),
        ["cam", "future_notes"]
    );
    assert!(recovered.fields_dropped_by_saving(&other).is_empty());
    let answer = query(
        &recovered,
        json!({"query": "unknown_fields", "path": path.display().to_string()}),
    );
    assert_eq!(answer["fields"], json!(["cam", "future_notes"]));
    assert_eq!(
        answer["unreadable"],
        json!([{"field": "cam", "reason": "two setups or operations have the same id"}])
    );
    assert_eq!(
        answer["message"],
        "saving over this design drops its CAM (machines, setups and operations), which this \
         MitCad could not read, and the field `future_notes` that a newer MitCad wrote"
    );
    recovered.save_file(&other, FileFormat::Single).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "Save As");
    recovered.save_file(&path, FileFormat::Single).unwrap();
    let written = file_value(&path);
    assert!(written.get("cam").is_none());
    assert!(written.get("future_notes").is_none());
    assert_eq!(written["features"], file["features"]);
    assert!(recovered.fields_dropped_by_saving(&path).is_empty());

    // A path without a file keeps nothing; a file that is no design is an
    // error, and what was kept stays.
    let again = Document::from_json(&text, MockKernel::default()).unwrap();
    assert_eq!(again.unknown_fields().not_read(), ["cam", "future_notes"]);
    let missing = dir.join("missing.mitcad");
    assert_eq!(
        again.keep_fields_not_read(&missing).unwrap().not_read(),
        Vec::<String>::new()
    );
    assert!(again.fields_dropped_by_saving(&missing).is_empty());
    let broken = dir.join("broken.mitcad");
    std::fs::write(&broken, "{\"format\": ").unwrap();
    let before = recovered.keep_fields_not_read(&other).unwrap();
    assert!(recovered.keep_fields_not_read(&broken).is_err());
    assert_eq!(recovered.unknown_fields(), before);
    remove_temp(&dir);
}

#[test]
fn machines_go_to_and_come_from_the_libraries() {
    let _library = crate::USER_LIBRARY
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let user = unique_temp_dir("cam-user-library");
    let project = unique_temp_dir("cam-project");
    set_user_cam_library(Some(user.clone()));
    let mut doc = machined();
    let saved = command(
        &mut doc,
        json!({"cmd": "cam_machine_to_library", "machine": "router", "library": "user"}),
    );
    assert_eq!(saved["version"], json!(1));
    let path = std::path::PathBuf::from(saved["path"].as_str().unwrap());
    assert!(path.starts_with(&user));
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.contains("\"format\": \"mitcad-cam-machine\""),
        "{text}"
    );
    // Saved again: the next version; into the project under another id.
    let again = command(
        &mut doc,
        json!({"cmd": "cam_machine_to_library", "machine": "router", "library": "user"}),
    );
    assert_eq!(again["version"], json!(2));
    command(
        &mut doc,
        json!({"cmd": "cam_machine_to_library", "machine": "router", "library": "project",
               "project": project.display().to_string(), "as_id": "shop-router"}),
    );
    let library = query(
        &doc,
        json!({"query": "cam_library", "project": project.display().to_string()}),
    );
    let found: Vec<(String, String, u64)> = library["machines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                m["library"].as_str().unwrap().to_owned(),
                m["id"].as_str().unwrap().to_owned(),
                m["version"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            ("user".to_owned(), "router".to_owned(), 2),
            ("project".to_owned(), "shop-router".to_owned(), 1),
            // MitCad's example machine after them (mitcad#2901).
            (
                "examples".to_owned(),
                "haas-mini-mill-pre-ngc".to_owned(),
                1
            ),
            ("examples".to_owned(), "tormach-1100m".to_owned(), 1)
        ]
    );
    assert_eq!(library["machines"][1]["in_design"], json!("router"));

    // Another design takes the project's machine with its tools.
    let mut other = block();
    let copied = command(
        &mut other,
        json!({"cmd": "cam_machine_from_library", "library": "project", "id": "shop-router",
               "project": project.display().to_string()}),
    );
    assert_eq!(copied["machine"], json!("shop-router"));
    let machines = query(&other, json!({"query": "cam_machines"}));
    let machine = &machines["machines"][0];
    assert_eq!(machine["machine"]["name"], json!("Bench router"));
    assert_eq!(machine["tools"]["tools"].as_array().unwrap().len(), 2);
    assert_eq!(
        machine["origin"],
        json!({"library": "project", "id": "shop-router", "version": 1})
    );
    set_user_cam_library(None);
    remove_temp(&user);
    remove_temp(&project);
}

#[test]
fn rest_machining_follows_the_bigger_tool_and_drilling_writes_canned_cycles() {
    let mut doc = block();
    let mut machine = router();
    machine["tools"]["tools"]
        .as_array_mut()
        .unwrap()
        .push(json!(
            {"number": 3, "name": "2 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 2,
             "flute_length": 6, "length": 12,
             "cutting": {"spindle_rpm": 20000, "feed": 600, "plunge_feed": 150}}
        ));
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": machine}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 1}}}),
    );
    let region = json!([{"kind": "region", "sketch": "F3", "region": R}]);
    for operation in [
        json!({"kind": {"type": "pocket"}, "tool": 1, "inputs": region,
               "depths": {"bottom": -3, "step_down": 3}}),
        json!({"kind": {"type": "rest", "from_tool": 1}, "tool": 3, "inputs": region,
               "depths": {"bottom": -3, "step_down": 3}}),
        json!({"kind": {"type": "drill", "peck": true, "chip_break": true}, "tool": 2,
               "inputs": [{"kind": "point", "at": {"point": [20, 15, 10]}}],
               "depths": {"bottom": -11, "step_down": 2}}),
        json!({"kind": {"type": "rest"}, "tool": 3, "inputs": region,
               "depths": {"bottom": -3, "step_down": 3}}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
    }
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let ops = generated["setups"][0]["operations"].as_array().unwrap();
    for op in &ops[..3] {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
    // The rest cuts the four corners the 6 mm tool rounded.
    assert!(ops[1]["cut_length"].as_f64().unwrap() > 0.0, "{}", ops[1]);
    // Without the bigger tool it says what is missing.
    assert_eq!(ops[3]["state"], json!("failed"));
    assert_eq!(
        ops[3]["error"],
        json!("Choose the bigger tool the rest machining follows.")
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_delete", "operation": ops[3]["id"]}),
    );
    // The holes are recorded as one chip-breaking cycle.
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let rest_path = paths["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["name"] == json!("Rest 1"))
        .unwrap()["toolpath"]
        .clone();
    let plunges = rest_path["moves"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["kind"] == json!("line") && m["feed"] == json!(150.0))
        .count();
    assert_eq!(plunges, 4, "one stretch per corner: {rest_path}");
    let drill = paths["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["name"] == json!("Drill 1"))
        .unwrap()
        .clone();
    assert_eq!(drill["toolpath"]["cycles"][0]["kind"], json!("chip_break"));
    // Written as moves until the setup asks for canned cycles.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"dialect": "linuxcnc"}}),
    );
    let text = query(&doc, json!({"query": "cam_post", "setup": 1}))["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(!text.contains("G73"), "{text}");
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1,
               "changes": {"post": {"canned_cycles": true}}}),
    );
    let text = query(&doc, json!({"query": "cam_post", "setup": 1}))["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(text.lines().any(|l| l.starts_with("G98 G73 ")), "{text}");
    assert!(text.contains("\nG80\n"), "{text}");
}

/// The label of the next undo.
fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn visible(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_setups"}))["setups"][0]["visible"].clone()
}

#[test]
fn a_setup_s_eye_is_kept_in_the_design_and_undone() {
    let mut doc = machined();
    command(&mut doc, json!({"cmd": "cam_generate"}));
    // Shown by default, and the file does not say so.
    assert_eq!(visible(&doc), json!(true));
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert!(file["cam"]["setups"][0].get("visible").is_none());

    // Hidden: one undo step named as a body's eye, no toolpath out of
    // date.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"visible": false}}),
    );
    assert_eq!(visible(&doc), json!(false));
    assert_eq!(undo_label(&doc), json!("Hide Setup 1"));
    assert!(states(&doc).iter().all(|s| s == "up_to_date"));
    // Hidden again: nothing to undo.
    let depth = query(&doc, json!({"query": "document"}))["undo_depth"].clone();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"visible": false}}),
    );
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo_depth"],
        depth
    );

    // Saved and opened again: still hidden, still up to date.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file["cam"]["setups"][0]["visible"], json!(false));
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(reopened.to_json(), saved);
    // A document read from a file builds its bodies before it is used.
    reopened.recompute();
    assert_eq!(visible(&reopened), json!(false));
    assert!(states(&reopened).iter().all(|s| s == "up_to_date"));

    // Undone and redone.
    let undone = command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(undone["label"], json!("Hide Setup 1"));
    assert_eq!(visible(&doc), json!(true));
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(visible(&doc), json!(false));

    // Shown by its eye; with another change it is an edit.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"visible": true}}),
    );
    assert_eq!(undo_label(&doc), json!("Show Setup 1"));
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1,
               "changes": {"name": "Front", "visible": false}}),
    );
    assert_eq!(undo_label(&doc), json!("Edit CAM Setup"));
    assert_eq!(visible(&doc), json!(false));
}

/// A Plate component (its sketch F1, its body F2.b0: 20 x 20, 10 high)
/// placed twice: at (5, 5, 50) and at (100, 0, 50); nothing in the root.
/// The top face's boundary (F2:end) is four lines at its height, in the
/// component's coordinates. Returns the two occurrences.
fn plates() -> (Document<MockKernel>, String, String) {
    let mut doc = Document::new(MockKernel::default());
    let created = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Plate",
               "transform": {"translation": [5, 5, 50]}}),
    );
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "activate_component", "component": "C0"},
        ]),
    );
    let copied = command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": "Plate:1",
               "transform": {"translation": [100, 0, 50]}}),
    );
    let face: FaceName = format!("F2:end({R})").parse().unwrap();
    let corners = [
        [0.0, 0.0, 10.0],
        [20.0, 0.0, 10.0],
        [20.0, 20.0, 10.0],
        [0.0, 20.0, 10.0],
    ];
    let lines: Vec<(EdgeName, Curve3)> = (0..4)
        .map(|i| {
            (
                EdgeName::new(face.clone(), face.clone()),
                Curve3::Line {
                    start: corners[i],
                    end: corners[(i + 1) % 4],
                },
            )
        })
        .collect();
    doc.kernel()
        .face_boundaries
        .borrow_mut()
        .insert(face.to_string(), lines);
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": router()}),
    );
    let first = created["occurrence"].as_str().unwrap().to_owned();
    let second = copied["occurrence"].as_str().unwrap().to_owned();
    (doc, first, second)
}

fn near(value: &Value, expected: f64, what: &str) {
    let got = value.as_f64().unwrap_or(f64::NAN);
    assert!(
        (got - expected).abs() <= 1e-6,
        "{what}: {value}, not {expected}"
    );
}

/// An operation's toolpath bounds lie within `[lo, hi]` in X and Y and go
/// down to `bottom`.
fn within(op: &Value, lo: [f64; 2], hi: [f64; 2], bottom: f64) {
    assert!(op.get("error").is_none(), "{op}");
    let bounds = &op["bounds"];
    for k in 0..2 {
        let min = bounds[0][k].as_f64().unwrap();
        let max = bounds[1][k].as_f64().unwrap();
        assert!(min >= lo[k] - 1e-6 && max <= hi[k] + 1e-6, "{k}: {bounds}");
    }
    near(&bounds[0][2], bottom, "bottom");
}

#[test]
fn inputs_picked_in_each_placement_are_outlined_where_it_is() {
    let (mut doc, first, second) = plates();
    let face = format!("F2:end({R})");
    // Every body as placed: both plates, the stock 1 mm above them, the
    // work zero at its top's front left corner.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 1}}}),
    );
    let work = query(&doc, json!({"query": "cam_setups"}))["setups"][0]["work"].clone();
    near(&work["origin"][0], 5.0, "origin x");
    near(&work["origin"][1], 0.0, "origin y");
    near(&work["origin"][2], 61.0, "origin z");
    near(&work["stock_max"][0], 115.0, "stock x");
    near(&work["stock_max"][1], 25.0, "stock y");
    near(&work["stock_min"][2], -11.0, "stock bottom");

    // The same face picked in each placement, and the sketch's profile
    // in the second.
    for (name, input) in [
        (
            "Left",
            json!({"kind": "face", "body": "F2.b0", "face": face, "occurrence": first}),
        ),
        (
            "Right",
            json!({"kind": "face", "body": "F2.b0", "face": face, "occurrence": second}),
        ),
        (
            "Profile",
            json!({"kind": "region", "sketch": "F1", "region": R, "occurrence": second}),
        ),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "name": name, "kind": {"type": "pocket"}, "tool": 1, "inputs": [input]}}),
        );
    }
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let ops = paths["operations"].as_array().unwrap();
    // In work coordinates, less the 6 mm tool's radius: the first plate
    // spans x 0 to 20 and y 5 to 25, the second x 95 to 115 and y 0 to
    // 20; the top face 1 below the stock's top, the profile at the
    // plates' base.
    within(&ops[0], [3.0, 8.0], [17.0, 22.0], -1.0);
    within(&ops[1], [98.0, 3.0], [112.0, 17.0], -1.0);
    within(&ops[2], [98.0, 3.0], [112.0, 17.0], -11.0);

    // Kept in the file with their occurrences, and read back.
    command(&mut doc, json!({"cmd": "cam_generate"}));
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let inputs = &file["cam"]["setups"][0]["operations"];
    assert_eq!(inputs[0]["inputs"][0]["occurrence"], json!(first));
    assert_eq!(inputs[1]["inputs"][0]["occurrence"], json!(second));
    // Read into a kernel that knows the top face's boundary too, and its
    // bodies built.
    let kernel = MockKernel::default();
    *kernel.face_boundaries.borrow_mut() = doc.kernel().face_boundaries.borrow().clone();
    let mut reopened = Document::from_json(&saved, kernel).unwrap();
    assert_eq!(reopened.to_json(), saved);
    reopened.recompute();
    assert_eq!(
        query(&reopened, json!({"query": "cam_toolpaths", "setup": 1}))["operations"][1]["bounds"],
        ops[1]["bounds"]
    );

    // Moving the second placement moves its toolpaths: out of date.
    command(
        &mut doc,
        json!({"cmd": "ground_occurrence", "occurrence": second, "grounded": false}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": second,
               "transform": {"translation": [100, 40, 50]}}),
    );
    assert_eq!(states(&doc)[1], "out_of_date");

    // A setup of the second plate alone, by its occurrence.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"name": "Second",
               "bodies": [{"body": "F2.b0", "occurrence": second}]}}),
    );
    let setups = query(&doc, json!({"query": "cam_setups"}));
    let work = &setups["setups"][1]["work"];
    near(&work["origin"][0], 100.0, "second origin x");
    near(&work["origin"][1], 40.0, "second origin y");
    near(&work["origin"][2], 60.0, "second origin z");
    assert_eq!(
        setups["setups"][1]["bodies"],
        json!([{"body": "F2.b0", "occurrence": second}])
    );

    // A pick in a component placed twice needs its placement.
    let cases = [
        (
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "pocket"}, "tool": 1,
                "inputs": [{"kind": "face", "body": "F2.b0", "face": face}]}}),
            "A CAM input is in a component placed more than once: pick it in one of its placements.",
        ),
        (
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "pocket"}, "tool": 1,
                "inputs": [{"kind": "face", "body": "F2.b0", "face": face, "occurrence": "O99"}]}}),
            "A placement a CAM input was picked in is gone.",
        ),
        (
            json!({"cmd": "cam_setup_add", "setup": {"bodies": ["F2.b0"]}}),
            "A CAM input is in a component placed more than once: pick it in one of its placements.",
        ),
    ];
    for (command, message) in cases {
        assert_eq!(refused(&mut doc, command.clone()), message, "{command}");
    }
}

/// The end points of a toolpath's cutting moves (lines and arcs).
fn cut_ends(op: &Value) -> Vec<[f64; 3]> {
    op["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["kind"] != json!("rapid"))
        .map(|m| {
            let to = &m["to"];
            [0, 1, 2].map(|k| to[k].as_f64().unwrap())
        })
        .collect()
}

/// Points along the cutting moves (ten to a move, its end included),
/// from where the move before ended.
fn cut_points(op: &Value) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    let mut at: Option<[f64; 3]> = None;
    for m in op["toolpath"]["moves"].as_array().unwrap() {
        let to = [0, 1, 2].map(|k| m["to"][k].as_f64().unwrap());
        if let Some(from) = at
            && m["kind"] != json!("rapid")
        {
            for i in 1..=10 {
                let t = f64::from(i) / 10.0;
                out.push([0, 1, 2].map(|k| from[k] + (to[k] - from[k]) * t));
            }
        }
        at = Some(to);
    }
    out
}

/// The 3-axis operations (phase 3) on the block, which the mock kernel
/// meshes as its box (40 x 30 x 10, in the stock's work coordinates from
/// (5, 5, -11) to (45, 35, -1)): 3D roughing clears the millimetre above
/// it down to the stock to leave and round it to the stock's bottom,
/// raster finishing runs over its top, waterline round its sides at the
/// tool's radius; their kinds and angles are kept as given (values with
/// units), and a change of the block marks them out of date.
#[test]
fn three_axis_operations_machine_the_bodies_surfaces() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": router()}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
            "number": 3, "shape": {"kind": "ball"}, "diameter": 6,
            "cutting": {"spindle_rpm": 18000, "feed": 1500, "plunge_feed": 400}}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "side": 5, "top": 1}}}),
    );
    for operation in [
        json!({"kind": {"type": "roughing_3d"}, "tool": 1, "stock_to_leave": "0.5 mm"}),
        json!({"kind": {"type": "raster_finish", "angle": "90 deg"}, "tool": 3,
               "stepover": 2, "inputs": [{"kind": "body", "body": "F2.b0"}]}),
        json!({"kind": {"type": "waterline_finish", "slope": 30}, "tool": 1}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
    }
    let listed = operations(&doc);
    assert_eq!(listed[0]["name"], json!("3D Roughing 1"));
    assert_eq!(listed[0]["kind"], json!({"type": "roughing_3d"}));
    assert_eq!(
        listed[1]["kind"],
        json!({"type": "raster_finish", "angle": "90 deg"})
    );
    assert_eq!(
        listed[1]["inputs"],
        json!([{"kind": "body", "body": "F2.b0"}])
    );
    assert_eq!(
        listed[2]["kind"],
        json!({"type": "waterline_finish", "slope": 30.0})
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    for op in generated["setups"][0]["operations"].as_array().unwrap() {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let ops = paths["operations"].as_array().unwrap();
    // Roughing: over the block at the stock to leave, round it to the
    // stock's bottom.
    let rough = cut_ends(&ops[0]);
    let over = rough
        .iter()
        .filter(|p| p[0] > 10.0 && p[0] < 40.0 && p[1] > 10.0 && p[1] < 30.0)
        .map(|p| p[2])
        .fold(f64::INFINITY, f64::min);
    assert!(
        (over + 0.5).abs() < 1e-9,
        "the roughing over the block at {over}"
    );
    let lowest = rough.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
    assert!((lowest + 11.0).abs() < 1e-9, "{lowest}");
    // Raster: on the block's top wherever the ball is wholly over it
    // (along the passes: a pass over the top is one move from edge to
    // edge).
    let raster = cut_points(&ops[1]);
    let on_top: Vec<&[f64; 3]> = raster
        .iter()
        .filter(|p| p[0] > 8.0 && p[0] < 42.0 && p[1] > 8.0 && p[1] < 32.0)
        .collect();
    assert!(on_top.len() > 10);
    assert!(on_top.iter().all(|p| (p[2] + 1.0).abs() < 1e-9));
    // Waterline: the flat end mill's center 3 mm off the block's sides
    // (its walls are vertical: steeper than 30 degrees).
    let waterline = cut_ends(&ops[2]);
    let sides: Vec<&[f64; 3]> = waterline.iter().filter(|p| p[2] < -1.5).collect();
    assert!(sides.len() > 20);
    for p in sides {
        let dx = (5.0 - p[0]).max(p[0] - 45.0).max(0.0);
        let dy = (5.0 - p[1]).max(p[1] - 35.0).max(0.0);
        assert!((dx.hypot(dy) - 3.0).abs() < 1e-5, "{p:?}");
    }
    // A taller block: every toolpath out of date.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "h", "value": 12}),
    );
    assert!(
        states(&doc).iter().all(|s| s == "out_of_date"),
        "{:?}",
        states(&doc)
    );
    // Bodies are inputs of the 3D operations only, and these take no
    // points.
    let cases = [
        (
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "pocket"}, "tool": 1,
                "inputs": [{"kind": "body", "body": "F2.b0"}]}}),
            "Only the 3D operations and Deburr take bodies as inputs.",
        ),
        (
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "raster_finish"}, "tool": 3,
                "inputs": [{"kind": "point", "at": {"point": [20, 15, 10]}}]}}),
            "A 3D operation takes bodies, and faces or sketch profiles as its boundary.",
        ),
        (
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "waterline_finish"}, "tool": 1,
                "entry": {"kind": "ramp", "angle": 3}}}),
            "Ramp and helix entries are for contours and the clearing operations.",
        ),
    ];
    for (command, message) in cases {
        assert_eq!(refused(&mut doc, command.clone()), message, "{command}");
    }
}

/// 3D Roughing's adaptive settings, Stock Contours and Fine Stepdown: kept
/// as given and used; the fine stepdown a quarter of the step down when
/// left out; and an older design's Adaptive tick alone cuts as it did.
#[test]
fn three_d_roughing_takes_the_adaptive_settings() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": router()}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "side": 25, "top": 1}}}),
    );
    let old = json!({"type": "roughing_3d", "adaptive": true});
    let full = json!({"type": "roughing_3d", "adaptive": true, "optimal_load": "2.5 mm",
                      "lift_height": 0.5, "both_ways": true, "fine_steps": true});
    let mut set = full.clone();
    set["fine_step_down"] = json!("4 mm");
    // Deepest first without the fine steps, and wide in the skin on top.
    let floors_only = json!({"type": "roughing_3d", "adaptive": true, "deep_first": true,
                             "wide_where_shallow": true});
    for (kind, contours) in [
        (&old, false),
        (&full, true),
        (&set, true),
        (&floors_only, true),
    ] {
        let mut operation = json!({"kind": kind, "tool": 1, "stock_to_leave": 0.5,
                                   "depths": {"step_down": 6}});
        if contours {
            operation["stock_contours"] = json!(true);
        }
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
    }
    let listed = operations(&doc);
    let names: Vec<&str> = listed.iter().filter_map(|op| op["name"].as_str()).collect();
    assert_eq!(names[0], "3D Roughing 1");
    assert!(
        names[1..]
            .iter()
            .all(|n| n.starts_with("3D Adaptive Clearing ")),
        "{names:?}"
    );
    for (op, kind) in listed.iter().zip([&old, &full, &set, &floors_only]) {
        let mut kept = op["kind"].clone();
        if kept["lift_height"].is_number() {
            kept["lift_height"] = json!(kept["lift_height"].as_f64());
        }
        assert_eq!(&kept, kind);
    }
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    for op in generated["setups"][0]["operations"].as_array().unwrap() {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let floors = |k: usize| -> Vec<f64> {
        let mut out: Vec<f64> = Vec::new();
        for w in cut_ends(&paths["operations"][k]).windows(2) {
            let flat = (w[0][2] - w[1][2]).abs() < 1e-9;
            if flat && out.last().is_none_or(|z| (z - w[1][2]).abs() > 1e-6) {
                out.push(w[1][2]);
            }
        }
        out
    };
    // The block's top is its one floor, at -0.5; the bottom -11.
    let old_floors = floors(0);
    assert!(old_floors.windows(2).all(|w| w[1] < w[0]), "{old_floors:?}");
    let deep = floors(1);
    assert!(deep[0] < -4.0, "not deep first: {deep:?}");
    assert!(deep.iter().any(|z| (z + 11.0).abs() < 1e-9), "{deep:?}");
    // Two deep ones and the block's top.
    let mut only = floors(3);
    only.sort_by(f64::total_cmp);
    only.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    assert_eq!(only.len(), 3, "{only:?}");
    assert!((only[0] + 11.0).abs() < 1e-9 && (only[2] + 0.5).abs() < 1e-9);
    assert!(deep.len() > 3, "{deep:?}");
    // Refused: what no fine stepdown can be.
    let bad = json!({"cmd": "cam_operation_add", "setup": 1, "operation":
        {"kind": {"type": "roughing_3d", "adaptive": true, "fine_steps": true, "fine_step_down": 0},
         "tool": 1}});
    let e = doc.command(&bad.to_string()).unwrap_err().to_string();
    assert!(e.contains("The Fine Stepdown must be more than 0."), "{e}");
}

/// With Stock Contours and no boundary picked, 3D Adaptive Clearing goes
/// round the part outside the stock and takes the skin of stock there down
/// to the bottom; without it the tool's center stays over the stock.
#[test]
fn three_d_adaptive_with_stock_contours_goes_round_the_part() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": router()}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "side": 1, "top": 1}}}),
    );
    for contours in [true, false] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "roughing_3d", "adaptive": true, "optimal_load": "2 mm",
                         "fine_steps": true, "deep_first": true},
                "tool": 1, "stock_to_leave": 0.5, "stock_contours": contours,
                "depths": {"step_down": 6}}}),
        );
    }
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let setups = query(&doc, json!({"query": "cam_setups"}));
    let work = &setups["setups"][0]["work"];
    let corner = |name: &str, k: usize| work[name][k].as_f64().unwrap();
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    // How far outside the stock the cuts at the bottom go, per side.
    let outside = |op: usize| -> [f64; 4] {
        let ends = cut_ends(&paths["operations"][op]);
        let bottom = ends.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
        let mut out = [f64::NEG_INFINITY; 4];
        for p in ends.iter().filter(|p| p[2] < bottom + 1e-6) {
            for k in 0..2 {
                out[k] = out[k].max(corner("stock_min", k) - p[k]);
                out[k + 2] = out[k + 2].max(p[k] - corner("stock_max", k));
            }
        }
        out
    };
    // The tool's radius and the stock to leave off the part, which is 1 mm
    // inside the stock.
    let radius = paths["operations"][0]["tool"]["diameter"].as_f64().unwrap() / 2.0;
    let round = outside(0);
    assert!(
        round.iter().all(|&d| d > radius - 0.6),
        "{round:?}, radius {radius}"
    );
    assert!(outside(1).iter().all(|&d| d < 1e-6), "{:?}", outside(1));
}

/// 3D Adaptive Clearing's Rest Machining: only what the operations before
/// it left (here all below where the first one stopped), the same source as
/// Adaptive Clearing's; nothing left and none before are notes.
#[test]
fn three_d_adaptive_clearing_takes_what_was_left() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": router()}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "side": 25, "top": 1}}}),
    );
    let mut add = |bottom: f64, rest: bool| {
        let mut kind = json!({"type": "roughing_3d", "adaptive": true, "optimal_load": "2.5 mm",
                              "fine_steps": true, "fine_step_down": "4 mm"});
        if rest {
            kind["rest"] = json!({"kind": "previous_operations"});
        }
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation":
                {"kind": kind, "tool": 1, "stock_contours": true, "stock_to_leave": 0.5,
                 "depths": {"step_down": 6, "bottom": bottom}}}),
        );
    };
    // (To where the first level of the others ends.)
    add(-6.0, true);
    add(-11.0, false);
    add(-11.0, true);
    let listed = operations(&doc);
    assert_eq!(
        listed[0]["kind"]["rest"],
        json!({"kind": "previous_operations"})
    );
    assert!(listed[1]["kind"].get("rest").is_none());
    let generate = |doc: &mut Document<MockKernel>| {
        let made = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
        let ops = made["setups"][0]["operations"].as_array().unwrap().clone();
        assert!(
            ops.iter().all(|op| op["state"] == json!("up_to_date")),
            "{ops:?}"
        );
        ops
    };
    let length = |op: &Value| op["cut_length"].as_f64().unwrap();
    let ops = generate(&mut doc);
    let said = |op: &Value, what: &str| op["notes"].to_string().contains(what);
    assert!(
        said(&ops[0], "no operation comes before this one"),
        "{}",
        ops[0]
    );
    assert!(length(&ops[0]) > 0.0);
    // The second cut it all: nothing left for the third.
    assert!(said(&ops[2], "left nothing here"), "{}", ops[2]);
    assert!(length(&ops[2]) < 1e-9);
    // The second after the first only: less than all of it.
    let whole = length(&ops[1]);
    let mut kind = listed[1]["kind"].clone();
    kind["rest"] = json!({"kind": "operation", "operation": listed[0]["id"]});
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": listed[1]["id"], "changes": {"kind": kind}}),
    );
    let less = length(&generate(&mut doc)[1]);
    assert!(less > 0.0 && less < 0.8 * whole, "{less} of {whole}");
    kind["rest"] = json!({"kind": "bigger_tool"});
    let bad = json!({"cmd": "cam_operation_edit", "operation": listed[1]["id"], "changes": {"kind": kind}});
    let e = doc.command(&bad.to_string()).unwrap_err().to_string();
    assert!(e.contains("follows the previous operations"), "{e}");
}

#[test]
fn values_follow_a_parameter_rename_and_its_undo() {
    // mitcad#1830: the setup's safe height and the pocket's floor name
    // the block's height.
    let mut doc = machined();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"safe_height": "h + 5"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": 3,
               "changes": {"depths": {"bottom": "-h / 4"}}}),
    );
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let pocket = &paths["operations"][1];
    assert_eq!(pocket["name"], json!("Pocket 1"));
    assert!(
        (pocket["bounds"][0][2].as_f64().unwrap() + 2.5).abs() < 1e-9,
        "{pocket}"
    );
    let post = query(&doc, json!({"query": "cam_post", "setup": 1}));

    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "h", "new_name": "height"}),
    );
    let setup = &query(&doc, json!({"query": "cam_setups"}))["setups"][0];
    assert_eq!(setup["safe_height"], json!("height + 5"));
    assert_eq!(
        operations(&doc)[1]["depths"]["bottom"],
        json!("-height / 4")
    );
    // The same toolpaths, still up to date, and the same program.
    assert_eq!(
        query(&doc, json!({"query": "cam_toolpaths", "setup": 1})),
        paths
    );
    assert!(
        states(&doc).iter().all(|s| s == "up_to_date"),
        "{:?}",
        states(&doc)
    );
    assert_eq!(query(&doc, json!({"query": "cam_post", "setup": 1})), post);
    // A later edit of another field evaluates the renamed values.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": 3, "changes": {"stepover": 2}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"work_offset": 2}}),
    );
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));

    // Undo of the rename gives the texts back.
    command(&mut doc, json!({"cmd": "undo"}));
    let setup = &query(&doc, json!({"query": "cam_setups"}))["setups"][0];
    assert_eq!(setup["safe_height"], json!("h + 5"));
    assert_eq!(operations(&doc)[1]["depths"]["bottom"], json!("-h / 4"));
    assert_eq!(
        query(&doc, json!({"query": "cam_toolpaths", "setup": 1})),
        paths
    );
}

#[test]
fn a_parameter_that_a_cam_value_uses_is_not_deleted() {
    // mitcad#1830: `depth` is used by CAM only.
    let mut doc = machined();
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "depth", "value": 3}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": 3,
               "changes": {"depths": {"bottom": "-depth"}}}),
    );
    let message = refused(
        &mut doc,
        json!({"cmd": "delete_parameter", "name": "depth"}),
    );
    assert!(
        message.contains("the CAM operation Pocket 1 of Setup 1"),
        "{message}"
    );
    assert!(!message.contains("CAM setup"), "{message}");
    // The setup's own values count too.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1,
               "changes": {"stock": {"kind": "around_bodies", "top": "depth / 3"}}}),
    );
    let message = refused(
        &mut doc,
        json!({"cmd": "delete_parameter", "name": "depth"}),
    );
    assert!(message.contains("the CAM setup Setup 1"), "{message}");
    assert!(
        message.contains("the CAM operation Pocket 1 of Setup 1"),
        "{message}"
    );
    // Without the uses the parameter goes.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1,
               "changes": {"stock": {"kind": "around_bodies", "top": 1}}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": 3,
               "changes": {"depths": {"bottom": -3}}}),
    );
    command(
        &mut doc,
        json!({"cmd": "delete_parameter", "name": "depth"}),
    );
    assert_eq!(operations(&doc)[1]["depths"]["bottom"], json!(-3.0));
}

/// An operation's eye (S4b): kept in the design (written only when off),
/// one undo step named as a body's eye, no toolpath out of date, and the
/// program unchanged: a hidden operation still posts.
#[test]
fn an_operation_s_eye_is_kept_in_the_design_and_changes_no_program() {
    let mut doc = machined();
    command(&mut doc, json!({"cmd": "cam_generate"}));
    let op = query(&doc, json!({"query": "cam_setups"}))["setups"][0]["operations"][0].clone();
    let id = op["id"].as_u64().unwrap();
    let name = op["name"].as_str().unwrap().to_owned();
    assert!(op.get("visible").is_none_or(|v| v == &json!(true)), "{op}");
    let posted = query(&doc, json!({"query": "cam_post", "setup": 1}))["text"].clone();
    assert!(posted.is_string());

    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": {"visible": false}}),
    );
    assert_eq!(undo_label(&doc), json!(format!("Hide {name}")));
    assert!(states(&doc).iter().all(|s| s == "up_to_date"));
    let shown = &query(&doc, json!({"query": "cam_setups"}))["setups"][0]["operations"][0];
    assert_eq!(shown["visible"], json!(false));
    assert_eq!(
        query(&doc, json!({"query": "cam_post", "setup": 1}))["text"],
        posted
    );

    // Saved and opened again: still hidden, still up to date.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["cam"]["setups"][0]["operations"][0]["visible"],
        json!(false)
    );
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert!(states(&reopened).iter().all(|s| s == "up_to_date"));

    // Shown again: the file no longer says so; undone, hidden again.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": {"visible": true}}),
    );
    assert_eq!(undo_label(&doc), json!(format!("Show {name}")));
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert!(
        file["cam"]["setups"][0]["operations"][0]
            .get("visible")
            .is_none()
    );
    command(&mut doc, json!({"cmd": "undo"}));
    let shown = &query(&doc, json!({"query": "cam_setups"}))["setups"][0]["operations"][0];
    assert_eq!(shown["visible"], json!(false));
}

/// Generate computes only what changed (S4b, the owner's wish of
/// 8.12.2026: an edited 2D operation must not compute a big 3D toolpath
/// again): the others' toolpaths stay kept by their fingerprints across
/// the edit; an undo brings back one kept before; the program is the
/// same as computed from nothing.
#[test]
fn generate_computes_only_the_operations_that_changed() {
    use mitcad_model::cam::operations_computed_on_this_thread as computed;
    let mut doc = machined();
    let before = computed();
    command(&mut doc, json!({"cmd": "cam_generate"}));
    assert_eq!(computed() - before, 4, "the four operations");
    let posted = query(&doc, json!({"query": "cam_post", "setup": 1}))["text"].clone();
    let drawn = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    assert_eq!(
        computed() - before,
        4,
        "Post and drawing after Generate compute nothing"
    );
    assert!(drawn.is_object());

    // The pocket's stepover made finer: Generate computes the pocket and
    // the drilling after it, whose Auto Top follows what the earlier
    // operations cut (user 2026-12-15, answer 6b); not the others.
    let pocket =
        query(&doc, json!({"query": "cam_setups"}))["setups"][0]["operations"][1]["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": pocket, "changes": {"stepover": 0.5}}),
    );
    assert_eq!(
        states(&doc),
        ["up_to_date", "out_of_date", "up_to_date", "out_of_date"]
    );
    let at = computed();
    command(&mut doc, json!({"cmd": "cam_generate"}));
    assert_eq!(computed() - at, 2, "the edited pocket and the drilling");
    assert!(states(&doc).iter().all(|s| s == "up_to_date"));
    let edited = query(&doc, json!({"query": "cam_post", "setup": 1}))["text"].clone();
    assert_ne!(edited, posted);

    // The same program as a document computing everything from nothing.
    let fresh = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    let mut fresh = fresh;
    fresh.recompute();
    assert_eq!(
        query(&fresh, json!({"query": "cam_post", "setup": 1}))["text"],
        edited
    );

    // Undone twice (the Generate and the edit): the pocket as it was, its
    // toolpath kept, nothing computed; the first program again.
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(states(&doc).iter().all(|s| s == "up_to_date"));
    let at = computed();
    assert_eq!(
        query(&doc, json!({"query": "cam_post", "setup": 1}))["text"],
        posted
    );
    assert_eq!(computed() - at, 0, "undo brings back what was kept");
}

#[test]
fn generate_of_one_operation_computes_it_and_the_earlier_ones_only() {
    // Idea C3: Generate on an operation (its panel's Generate, its row).
    use mitcad_model::cam::operations_computed_on_this_thread as computed;
    let mut doc = machined();
    let ids: Vec<Value> = query(&doc, json!({"query": "cam_setups"}))["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].clone())
        .collect();
    let before = computed();
    let result = command(
        &mut doc,
        json!({"cmd": "cam_generate", "setup": 1, "operations": [ids[1]]}),
    );
    // The first two (the second may follow the first), not the last two.
    assert_eq!(computed() - before, 2, "{result}");
    assert_eq!(
        states(&doc),
        ["up_to_date", "up_to_date", "not_generated", "not_generated"]
    );
    assert_eq!(
        result["setups"][0]["checks_partial"],
        json!(true),
        "{result}"
    );
    // The last one next: the earlier ones are kept, only it computes.
    let at = computed();
    command(
        &mut doc,
        json!({"cmd": "cam_generate", "setup": 1, "operations": [ids[3]]}),
    );
    assert_eq!(computed() - at, 2, "the third and the fourth");
    assert!(states(&doc).iter().all(|s| s == "up_to_date"));
    // Without the setup: the one the operation is in.
    let alone = command(
        &mut doc,
        json!({"cmd": "cam_generate", "operations": [ids[0]]}),
    );
    assert_eq!(alone["setups"][0]["id"], json!(1), "{alone}");
    // A whole Generate has no partial checks.
    let whole = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert!(
        whole["setups"][0].get("checks_partial").is_none(),
        "{whole}"
    );
    // Refused in words.
    for (asked, words) in [
        (
            json!({"cmd": "cam_generate", "operations": [999]}),
            "There is no operation 999.",
        ),
        (
            json!({"cmd": "cam_generate", "setup": 1, "operations": []}),
            "Name the operations",
        ),
        (
            json!({"cmd": "cam_generate", "setup": 1, "operations": [999]}),
            "has no operation 999",
        ),
    ] {
        let r = refused(&mut doc, asked);
        assert!(r.contains(words), "{words}: {r}");
    }
}

#[test]
fn generate_in_background_is_kept_and_leaves_the_toolpath_up_to_date() {
    // Idea C3: the box is the user's choice only, never the toolpath's.
    let mut doc = machined();
    command(&mut doc, json!({"cmd": "cam_generate"}));
    let id =
        query(&doc, json!({"query": "cam_setups"}))["setups"][0]["operations"][0]["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": {"background": true}}),
    );
    assert!(states(&doc).iter().all(|s| s == "up_to_date"));
    let op = &query(&doc, json!({"query": "cam_setups"}))["setups"][0]["operations"][0];
    assert_eq!(op["background"], json!(true), "{op}");
    // Null: the kind's default again, left out of the file.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": {"background": null}}),
    );
    let op = &query(&doc, json!({"query": "cam_setups"}))["setups"][0]["operations"][0];
    assert!(op.get("background").is_none(), "{op}");
    assert!(!doc.to_json().contains("\"background\""));
}

#[test]
fn facing_rows_and_one_way_change_the_program_only_when_chosen() {
    // Idea I2. The block is wider in X than deep in Y: the long side is X.
    let mut doc = machined();
    let post = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "cam_post", "setup": 1}))["text"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let facing = query(&doc, json!({"query": "cam_setups"}))["setups"][0]["operations"][0].clone();
    assert_eq!(
        facing["kind"],
        json!({"type": "facing"}),
        "no new keys by default"
    );
    let id = facing["id"].clone();
    let before = post(&doc);
    let edit = |doc: &mut Document<MockKernel>, kind: Value| {
        command(
            doc,
            json!({"cmd": "cam_operation_edit", "operation": id, "changes": {"kind": kind}}),
        );
    };
    edit(&mut doc, json!({"type": "facing", "rows": "long_side"}));
    assert_eq!(post(&doc), before, "the long side here is X: as before");
    edit(&mut doc, json!({"type": "facing", "rows": "along_y"}));
    assert_ne!(post(&doc), before);
    edit(&mut doc, json!({"type": "facing", "one_way": true}));
    let one_way = post(&doc);
    assert_ne!(one_way, before);
    let kind =
        query(&doc, json!({"query": "cam_setups"}))["setups"][0]["operations"][0]["kind"].clone();
    assert_eq!(kind, json!({"type": "facing", "one_way": true}));
    edit(&mut doc, json!({"type": "facing"}));
    assert_eq!(post(&doc), before);
}

/// A Contour's Width and Height of Cut are for the calculator only: an
/// edit of them leaves the toolpath up to date, and it is saved with the Contour.
#[test]
fn a_contours_width_of_cut_leaves_its_toolpath_up_to_date() {
    let mut doc = machined();
    let contour = operations(&doc)
        .iter()
        .find(|o| o["kind"]["type"] == json!("contour"))
        .map(|o| o["id"].clone())
        .unwrap();
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert!(
        states(&doc).iter().all(|s| s == "up_to_date"),
        "{:?}",
        states(&doc)
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": contour,
               "changes": {"kind": {"type": "contour", "side": "outside", "width_of_cut": {"length": "3 mm"}, "height_of_cut": {"percent": 150}}}}),
    );
    assert!(
        states(&doc).iter().all(|s| s == "up_to_date"),
        "{:?}",
        states(&doc)
    );
    let kind = operations(&doc)
        .into_iter()
        .find(|o| o["id"] == contour)
        .unwrap()["kind"]
        .clone();
    assert_eq!(kind["width_of_cut"], json!({"length": "3 mm"}), "{kind}");
    assert_eq!(kind["height_of_cut"], json!({"percent": 150.0}), "{kind}");
}
