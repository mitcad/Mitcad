// SPDX-License-Identifier: MIT
//! V-Carve's clearance tools through the model (VC4, VC5, mitcad#5834),
//! on the mock kernel: a 40 x 30 block 10 high with an area 12 x 10 mm
//! (F3) sketched on its plane, carved from the block's top with a Flat
//! Depth of 1 mm by a pointed 90-degree engraver. A 6 mm and a 2 mm end
//! mill clear its floor as V-Carve Clearances of their own before it,
//! largest first: the first pockets inside the floor's edge, the second
//! cuts only what the first left, the V-bit's rings only what they left;
//! order, picks and depths refused in words; editing one marks the others
//! out of date; Corner Sharpen saved and read back; an end mill offered
//! for the pointed bit's floor until a clearance is there.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

use crate::v_carve_5836_tests::last_feature;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refusal(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .expect_err("refused")
        .to_string()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

/// The block and the area (F3), a router with a 6 mm flat end mill (1), a
/// 6 mm 90-degree engraver with a sharp tip (2) and a 2 mm flat end mill
/// (3), and a setup whose stock's top is the block's.
fn design() -> Document<MockKernel> {
    design_high(10.0)
}

/// [`design`] with a block `height` high.
fn design_high(height: f64) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": height}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [10, 15], "width": 12, "height": 10},
        ]),
    );
    on_router(&mut doc);
    doc
}

/// The router and a setup round the design's bodies.
fn on_router(doc: &mut Document<MockKernel>) {
    command(
        doc,
        json!({"cmd": "cam_machine_put", "machine": {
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
                {"number": 2, "name": "90 degree engraver", "shape": {"kind": "engraver", "angle": 90, "tip_diameter": 0},
                 "diameter": 6, "flute_length": 6, "length": 25,
                 "cutting": {"spindle_rpm": 18000, "feed": 800, "plunge_feed": 200}},
                {"number": 3, "name": "2 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 2,
                 "flute_length": 6, "length": 25,
                 "cutting": {"spindle_rpm": 18000, "feed": 600, "plunge_feed": 150}}
            ]}
        }}),
    );
    command(
        doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 0}}}),
    );
}

/// Adds the V-Carve of F3 from Z 0 with a Flat Depth of 1 mm and the
/// kind's other `values`; its id.
fn add_v_carve(doc: &mut Document<MockKernel>, values: Value) -> u64 {
    let mut kind = json!({"type": "v_carve", "flat_depth": 1});
    for (k, v) in values.as_object().unwrap() {
        kind[k] = v.clone();
    }
    let added = command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": kind, "tool": 2,
            "inputs": [{"kind": "region", "sketch": "F3", "region": R}],
            "depths": {"top": 0}}}),
    );
    added["operation"].as_u64().unwrap()
}

/// The V-Carve Clearance of `v_carve` with `tool`, at `index` of the
/// setup's operations.
fn clearance(v_carve: u64, tool: u32, index: usize) -> Value {
    json!({"cmd": "cam_operation_add", "setup": 1, "index": index, "operation": {
        "kind": {"type": "v_carve_clearance", "v_carve": v_carve}, "tool": tool}})
}

/// An operation's cutting moves' ends, or its error.
type Cuts = Result<Vec<[f64; 3]>, String>;

/// Each operation of the setup's toolpaths: its id and its cutting moves'
/// ends, or its error.
fn toolpaths(doc: &Document<MockKernel>) -> Vec<(u64, Cuts)> {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    paths["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|op| {
            let id = op["id"].as_u64().unwrap();
            if let Some(e) = op.get("error").and_then(Value::as_str) {
                return (id, Err(e.to_owned()));
            }
            let cuts = op["toolpath"]["moves"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|m| m["kind"] != json!("rapid"))
                .map(|m| {
                    let to = &m["to"];
                    [number(&to[0]), number(&to[1]), number(&to[2])]
                })
                .collect();
            (id, Ok(cuts))
        })
        .collect()
}

fn cuts_of(doc: &Document<MockKernel>, id: u64) -> Cuts {
    toolpaths(doc)
        .into_iter()
        .find(|(i, _)| *i == id)
        .map(|(_, c)| c)
        .expect("the operation")
}

fn deepest(cuts: &[[f64; 3]]) -> f64 {
    cuts.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min)
}

/// The operations' states by id.
fn states(doc: &Document<MockKernel>) -> Vec<(u64, String)> {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            (
                o["id"].as_u64().unwrap(),
                o["state"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

#[test]
fn clearance_tools_run_largest_first_each_as_an_operation_before_the_v_bit() {
    let mut doc = design();
    let carve = add_v_carve(&mut doc, json!({}));
    let alone = cuts_of(&doc, carve).unwrap();
    let first = command(&mut doc, clearance(carve, 1, 0))["operation"]
        .as_u64()
        .unwrap();
    let second = command(&mut doc, clearance(carve, 3, 1))["operation"]
        .as_u64()
        .unwrap();
    let ops = query(&doc, json!({"query": "cam_operations", "setup": 1}))["operations"].clone();
    let order: Vec<u64> = ops
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].as_u64().unwrap())
        .collect();
    assert_eq!(order, vec![first, second, carve]);
    // The 6 mm end mill pockets the floor at the Flat Depth, its centre
    // 1 mm (the V-bit's width there) and its radius inside the outline.
    let big = cuts_of(&doc, first).unwrap();
    assert!((deepest(&big) + 1.0).abs() < 1e-6, "{}", deepest(&big));
    for p in big.iter().filter(|p| p[2] < -1e-9) {
        assert!(
            p[0] >= 14.0 - 1e-6
                && p[0] <= 18.0 + 1e-6
                && p[1] >= 19.0 - 1e-6
                && p[1] <= 21.0 + 1e-6,
            "the 6 mm end mill at {p:?}"
        );
    }
    // The 2 mm one only what it left: its cuts near the floor's corners.
    let small = cuts_of(&doc, second).unwrap();
    assert!(!small.is_empty());
    assert!((deepest(&small) + 1.0).abs() < 1e-6);
    assert!(
        !small
            .iter()
            .any(|p| p[2] < -1e-9 && (p[0] - 16.0).abs() < 1.0 && (p[1] - 20.0).abs() < 0.5),
        "the cleared middle cut again: {small:?}"
    );
    // The V-bit only finishes what they left.
    let finish = cuts_of(&doc, carve).unwrap();
    assert!(
        finish.len() < alone.len(),
        "{} {}",
        finish.len(),
        alone.len()
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    for op in generated["setups"][0]["operations"].as_array().unwrap() {
        assert_eq!(op["state"], json!("up_to_date"), "{generated}");
    }
    // No ridges noted: the end mills cut the floor flat.
    let notes = generated["setups"][0]["operations"][2]["notes"].to_string();
    assert!(!notes.contains("ridges"), "{generated}");
}

#[test]
fn a_clearance_out_of_order_or_with_picks_or_depths_is_refused_in_words() {
    let mut doc = design();
    let carve = add_v_carve(&mut doc, json!({}));
    // After its V-Carve.
    let after = command(&mut doc, clearance(carve, 1, 1))["operation"]
        .as_u64()
        .unwrap();
    let e = cuts_of(&doc, after).unwrap_err();
    assert!(e.contains("runs before its V-Carve"), "{e}");
    command(
        &mut doc,
        json!({"cmd": "cam_operation_delete", "operation": after}),
    );
    // The smaller tool before the larger.
    let small = command(&mut doc, clearance(carve, 3, 0))["operation"]
        .as_u64()
        .unwrap();
    let big = command(&mut doc, clearance(carve, 1, 1))["operation"]
        .as_u64()
        .unwrap();
    assert!(cuts_of(&doc, small).is_ok());
    let e = cuts_of(&doc, big).unwrap_err();
    assert!(e.contains("largest first"), "{e}");
    // No V-Carve chosen.
    let none = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "index": 0, "operation": {
            "kind": {"type": "v_carve_clearance"}, "tool": 1}}),
    )["operation"]
        .as_u64()
        .unwrap();
    let e = cuts_of(&doc, none).unwrap_err();
    assert!(
        e.contains("Choose the V-Carve the clearance is for."),
        "{e}"
    );
    // Picks, a Top or a Bottom of its own.
    let e = refusal(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "index": 0, "operation": {
            "kind": {"type": "v_carve_clearance", "v_carve": carve}, "tool": 1,
            "inputs": [{"kind": "region", "sketch": "F3", "region": R}]}}),
    );
    assert!(e.contains("it has no picks of its own"), "{e}");
    let e = refusal(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "index": 0, "operation": {
            "kind": {"type": "v_carve_clearance", "v_carve": carve}, "tool": 1,
            "depths": {"bottom": -2}}}),
    );
    assert!(e.contains("leave Top and Bottom empty"), "{e}");
}

#[test]
fn editing_the_v_carve_or_a_clearance_puts_the_others_out_of_date() {
    let mut doc = design();
    let carve = add_v_carve(&mut doc, json!({}));
    let first = command(&mut doc, clearance(carve, 1, 0))["operation"]
        .as_u64()
        .unwrap();
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert!(states(&doc).iter().all(|(_, s)| s == "up_to_date"));
    // A deeper Flat Depth: the clearance cuts deeper.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": carve,
               "changes": {"kind": {"type": "v_carve", "flat_depth": 1.5}}}),
    );
    let after = states(&doc);
    assert!(after.iter().all(|(_, s)| s != "up_to_date"), "{after:?}");
    assert!((deepest(&cuts_of(&doc, first).unwrap()) + 1.5).abs() < 1e-6);
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    // An Allowance on the clearance: the V-bit's rings cut it.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": first,
               "changes": {"stock_to_leave": 0.3}}),
    );
    let after = states(&doc);
    assert!(after.iter().all(|(_, s)| s != "up_to_date"), "{after:?}");
    let rings = cuts_of(&doc, carve).unwrap();
    assert!(
        rings
            .iter()
            .any(|p| (p[0] - 11.8).abs() < 1e-6 && (p[2] + 1.5).abs() < 1e-6),
        "no ring at the Allowance: {rings:?}"
    );
}

#[test]
fn corner_sharpen_is_saved_and_an_end_mill_is_offered_until_a_clearance_is_there() {
    let mut doc = design();
    let carve = add_v_carve(&mut doc, json!({"corner_sharpen": true}));
    let ops = query(&doc, json!({"query": "cam_operations", "setup": 1}))["operations"].clone();
    assert_eq!(ops[0]["kind"]["corner_sharpen"], json!(true), "{ops}");
    // The pointed bit's floor: the largest flat end mill not wider than it.
    let auto = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1, "operation": carve}),
    );
    assert_eq!(
        auto["values"]["vcarve_clearance_tool"],
        json!({"value": 1, "source": "offered"}),
        "{auto}"
    );
    command(&mut doc, clearance(carve, 1, 0));
    let auto = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1, "operation": carve}),
    );
    assert!(
        auto["values"].get("vcarve_clearance_tool").is_none(),
        "{auto}"
    );
    let before = cuts_of(&doc, carve).unwrap();
    // Into the area's corners, up to the top there.
    for corner in [[10.0, 15.0], [22.0, 15.0], [22.0, 25.0], [10.0, 25.0]] {
        assert!(
            before
                .iter()
                .any(|p| (p[0] - corner[0]).hypot(p[1] - corner[1]) < 0.1 && p[2] > -0.1),
            "not into {corner:?}"
        );
    }
    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.to_json(), saved);
    assert_eq!(cuts_of(&reopened, carve).unwrap(), before);
}

/// A V-Carve, and the clearance before it, cut their areas out of the part:
/// no problem for the check before Post Process, nor is a V-bit without a
/// Flat Depth. The part over an area is not theirs: an area picked below
/// the block's top is told.
#[test]
fn the_areas_are_no_cuts_into_the_part() {
    let gouging = crate::chamfer_2d_tests::gouging;
    let mut doc = design();
    let v = add_v_carve(&mut doc, json!({}));
    command(&mut doc, clearance(v, 3, 0));
    assert!(deepest(&cuts_of(&doc, v).unwrap()) < -0.99);
    assert_eq!(gouging(&doc), Vec::<u64>::new());
    let mut doc = design();
    let v = add_v_carve(&mut doc, json!({"flat_depth": null, "start_depth": 0.5}));
    assert!(deepest(&cuts_of(&doc, v).unwrap()) < -2.0);
    assert_eq!(gouging(&doc), Vec::<u64>::new());
    // From 3 mm below the block's top.
    let mut doc = design();
    let v = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "v_carve", "flat_depth": 1}, "tool": 2,
            "inputs": [{"kind": "region", "sketch": "F3", "region": R}],
            "depths": {"top": -3}}}),
    )["operation"]
        .as_u64()
        .unwrap();
    let found = gouging(&doc);
    assert!(
        !found.is_empty() && found.iter().all(|o| *o == v),
        "{found:?}"
    );
}

/// Without a Flat Depth the outlines' width alone sets how deep a V-Carve
/// goes. Through the stock it is told, by the check before Post Process and
/// in its notes; the same carving in a thicker block is not, nor in the thin
/// one with a Flat Depth.
#[test]
fn through_the_stock_it_is_told() {
    let gouging = crate::chamfer_2d_tests::gouging;
    let deep = json!({"flat_depth": null, "start_depth": 1});
    let shallow = json!({"flat_depth": 1.5, "start_depth": 1});
    for (height, values, through) in [
        (3.0, &deep, true),
        (10.0, &deep, false),
        (3.0, &shallow, false),
    ] {
        let mut doc = design_high(height);
        let v = add_v_carve(&mut doc, values.clone());
        let lowest = deepest(&cuts_of(&doc, v).unwrap());
        assert_eq!(lowest < -3.5, values == &deep, "{lowest}");
        let found = gouging(&doc);
        assert_eq!(!found.is_empty(), through, "{height}: {found:?}");
        assert!(found.iter().all(|o| *o == v), "{found:?}");
        let made = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let notes = made["setups"][0]["operations"][0]["notes"].to_string();
        assert_eq!(notes.contains("goes through the stock"), through, "{notes}");
    }
}

/// Areas at two heights in one V-Carve: the depth of the one on the lower
/// floor is not meant for the higher part's wall beside it, which the V-bit
/// cuts into with its side. Away from the wall, and with two areas of
/// different depths on one top, nothing is told.
#[test]
fn an_area_by_a_wall_does_not_hide_the_cut_into_it() {
    // 10 mm high to x 40, 2 mm high beyond.
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [40, 0],
             "length": 40, "width": 30, "height": 2, "operation": "new_body"}},
        ]),
    );
    on_router(&mut doc);
    // Areas 20 mm long at `height`, from `x` on, `width` wide.
    let mut area = |height: f64, x: f64, width: f64| {
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "construction_plane",
                   "definition": {"type": "offset", "plane": "xy", "distance": height}}}),
        );
        let plane = last_feature(&doc);
        command(&mut doc, json!({"cmd": "sketch.create", "plane": plane}));
        let sketch = last_feature(&doc);
        command(
            &mut doc,
            json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [x, 5],
                   "width": width, "height": 20}),
        );
        json!({"kind": "region", "sketch": sketch, "region": R})
    };
    let (wide, narrow) = (area(10.0, 10.0, 4.0), area(10.0, 20.0, 2.0));
    let (by_the_wall, away) = (area(2.0, 40.2, 2.0), area(2.0, 55.0, 2.0));
    for (inputs, told) in [
        (json!([wide, by_the_wall]), true),
        (json!([wide, away]), false),
        (json!([wide, narrow]), false),
    ] {
        let v = command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "v_carve"}, "tool": 2, "inputs": inputs}}),
        )["operation"]
            .as_u64()
            .unwrap();
        assert!(deepest(&cuts_of(&doc, v).unwrap()) < -1.9);
        let found = crate::chamfer_2d_tests::gouging(&doc);
        assert_eq!(!found.is_empty(), told, "{inputs}: {found:?}");
        assert!(found.iter().all(|o| *o == v), "{found:?}");
        command(
            &mut doc,
            json!({"cmd": "cam_operation_delete", "operation": v}),
        );
    }
}

/// Saved as a template with its V-Carve, a clearance is put in for the copy
/// of the V-Carve, which comes after it; alone, its V-Carve is chosen again.
#[test]
fn a_template_s_clearance_follows_the_copy_of_its_v_carve() {
    use mitcad_model::cam::library::set_user_cam_library;
    let _library = crate::USER_LIBRARY
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let folder = mitcad_model::testing::unique_temp_dir("cam-templates-v-carve");
    set_user_cam_library(Some(folder));
    let mut doc = design();
    let carve = add_v_carve(&mut doc, json!({}));
    let first = command(&mut doc, clearance(carve, 1, 0))["operation"].clone();
    for (operations, name, both) in [
        (json!([first, carve]), "Both", true),
        (json!([first]), "Alone", false),
    ] {
        let saved = command(
            &mut doc,
            json!({"cmd": "cam_template_save", "name": name, "operations": operations}),
        );
        let plan = query(
            &doc,
            json!({"query": "cam_template_plan", "template": saved["id"], "setup": 1}),
        );
        let picks = if both { "none" } else { "needs_operation" };
        assert_eq!(plan["operations"][0]["picks"], json!(picks), "{plan}");
        let made = command(
            &mut doc,
            json!({"cmd": "cam_template_insert", "template": saved["id"], "setup": 1}),
        );
        let ops = query(&doc, json!({"query": "cam_operations", "setup": 1}))["operations"].clone();
        let copy = ops
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["id"] == made["operations"][0])
            .unwrap();
        let follows = &copy["kind"]["v_carve"];
        let needs = made["needs_picks"].as_array().unwrap();
        if both {
            assert_eq!(*follows, made["operations"][1], "{copy}");
            assert!(!needs.contains(&copy["name"]), "{made}");
        } else {
            assert!(follows.is_null(), "{copy}");
            assert_eq!(*needs, [copy["name"].clone()], "{made}");
        }
    }
    set_user_cam_library(None);
}
