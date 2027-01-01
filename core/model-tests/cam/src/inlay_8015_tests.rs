// SPDX-License-Identifier: MIT
//! Inlay through the model (mitcad#8015): the pocket and the piece of one
//! sketch, each in a setup of its own with its clearance, kept through save
//! and reopen; the piece mirrored and cut from the surface; its cut meant,
//! so no gouge; a V-bit too small refused with its clearance, and no
//! program made; the clearance's edit puts straight walls out of date.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

use crate::chamfer_2d_tests::gouging;
use crate::v_carve_5836_tests::{command, cuts, design, last_feature, query, refusal};

/// The block and router with a 6 mm (2) and a 14 mm V-bit (4) and a 3 mm end
/// mill (5), a second setup, and a sketch of an L with legs 14 mm wide, its
/// open corner right of x 34 over y 29; the sketch.
fn inlay_design() -> (Document<MockKernel>, String) {
    let mut doc = design();
    let cutting = json!({"spindle_rpm": 18000, "feed": 800, "plunge_feed": 200});
    let v_bit = json!({"kind": "engraver", "angle": 90, "tip_diameter": 0});
    command(
        &mut doc,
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
                {"number": 2, "name": "6 mm V-bit", "shape": v_bit, "diameter": 6,
                 "flute_length": 6, "length": 25, "cutting": cutting},
                {"number": 4, "name": "14 mm V-bit", "shape": v_bit, "diameter": 14,
                 "flute_length": 8, "length": 25, "cutting": cutting},
                {"number": 5, "name": "3 mm end mill", "shape": {"kind": "flat"}, "diameter": 3,
                 "flute_length": 12, "length": 25, "cutting": cutting}
            ]}
        }}),
    );
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let sketch = last_feature(&doc);
    let l = [[20, 15], [50, 15], [50, 29], [34, 29], [34, 41], [20, 41]];
    for (k, a) in l.iter().enumerate() {
        command(
            &mut doc,
            json!({"cmd": "sketch.add_line", "sketch": sketch, "start": a, "end": l[(k + 1) % l.len()]}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 0}}}),
    );
    (doc, sketch)
}

fn inlay(sketch: &str, tool: u32, values: Value) -> Value {
    let mut kind = json!({"type": "inlay", "pocket_depth": 4, "bottom_gap": 0.5, "surface_gap": 2,
                          "border_width": 9});
    for (k, v) in values.as_object().unwrap() {
        kind[k] = v.clone();
    }
    json!({"kind": kind, "tool": tool, "inputs": [{"kind": "sketch", "sketch": sketch}],
           "depths": {"top": 0, "step_down": 1}})
}

fn add_to(doc: &mut Document<MockKernel>, setup: u32, op: Value) -> u64 {
    let added = command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": setup, "operation": op}),
    );
    added["operation"].as_u64().unwrap()
}

/// A 3 mm end mill's clearance before the setup's operation `carve`.
fn clear_before(doc: &mut Document<MockKernel>, setup: u32, carve: u64) -> u64 {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": setup, "index": 0, "operation": {
            "kind": {"type": "v_carve_clearance", "v_carve": carve}, "tool": 5,
            "depths": {"step_down": 1}}}),
    )["operation"]
        .as_u64()
        .unwrap()
}

/// The toolpaths of a setup, by operation.
fn paths(doc: &Document<MockKernel>, setup: u32) -> Vec<Value> {
    query(doc, json!({"query": "cam_toolpaths", "setup": setup}))["operations"]
        .as_array()
        .unwrap()
        .clone()
}

/// The ends of an operation's cutting moves.
fn ends(op: &Value) -> Vec<[f64; 3]> {
    assert!(
        op.get("error").is_none_or(Value::is_null),
        "{}",
        op["error"]
    );
    op["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["kind"] != json!("rapid"))
        .map(|m| [0, 1, 2].map(|k| m["to"][k].as_f64().unwrap()))
        .collect()
}

fn lowest(ends: &[[f64; 3]]) -> f64 {
    ends.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min)
}

#[test]
fn both_halves_are_cut_from_one_sketch_and_kept_through_reopening() {
    let (mut doc, sketch) = inlay_design();
    let pocket = add_to(&mut doc, 1, inlay(&sketch, 4, json!({})));
    let piece = add_to(&mut doc, 2, inlay(&sketch, 4, json!({"half": "piece"})));
    clear_before(&mut doc, 1, pocket);
    clear_before(&mut doc, 2, piece);
    let check = |doc: &Document<MockKernel>| {
        for (setup, deep) in [(1, -4.0), (2, -5.5)] {
            let made = paths(doc, setup);
            assert_eq!(made.len(), 2, "setup {setup}");
            for op in &made {
                let ends = ends(op);
                assert!((lowest(&ends) - deep).abs() < 1e-6, "setup {setup}");
                // From the surface, a stepdown at a time.
                let first = ends.iter().map(|p| p[2]).filter(|z| *z < -1e-6);
                let first = first.fold(f64::NEG_INFINITY, f64::max);
                assert!(first >= -1.0 - 1e-6, "setup {setup} starts at {first}");
            }
        }
        // The L mirrored about x 35: its open corner left of x 36, its leg
        // right of that.
        let made = paths(doc, 2);
        let floor = |from: f64, to: f64| {
            made.iter()
                .flat_map(ends)
                .filter(|p| {
                    p[2] < -5.0 && (from..to).contains(&p[0]) && (31.0..40.0).contains(&p[1])
                })
                .count()
        };
        assert!(floor(21.0, 34.5) > 0, "the mirrored corner is not cleared");
        assert_eq!(floor(38.0, 48.0), 0, "the piece is cut away");
    };
    check(&doc);
    let saved = doc.to_json();
    let mut doc = Document::from_json(&saved, MockKernel::default()).unwrap();
    doc.recompute();
    assert_eq!(doc.to_json(), saved);
    check(&doc);
    let kept = query(&doc, json!({"query": "cam_operations", "setup": 2}));
    let kind = &kept["operations"][1]["kind"];
    assert_eq!(kind["half"], json!("piece"));
    for (key, value) in [
        ("pocket_depth", 4.0),
        ("bottom_gap", 0.5),
        ("surface_gap", 2.0),
    ] {
        assert_eq!(kind[key].as_f64(), Some(value), "{key}");
    }
    // What is cut out of the part on purpose is no gouge.
    for half in ["pocket", "piece"] {
        let (mut doc, sketch) = inlay_design();
        let op = add_to(&mut doc, 1, inlay(&sketch, 4, json!({"half": half})));
        clear_before(&mut doc, 1, op);
        assert_eq!(gouging(&doc), Vec::<u64>::new(), "{half}");
    }
}

#[test]
fn a_v_bit_too_small_leaves_no_program_of_the_clearance_alone() {
    let (mut doc, sketch) = inlay_design();
    // 6 mm across: its cone ends 3 mm up.
    let small = add_to(&mut doc, 1, inlay(&sketch, 2, json!({})));
    clear_before(&mut doc, 1, small);
    for op in paths(&doc, 1) {
        let why = op["error"].as_str().unwrap_or_default();
        assert!(why.contains("cone is 3 mm high"), "{why}");
    }
    assert!(
        doc.query(&json!({"query": "cam_post", "setup": 1}).to_string())
            .is_err()
    );
    // A piece without a Maximum Stepdown, and a gap as deep as the pocket.
    let mut whole = inlay(&sketch, 4, json!({"half": "piece"}));
    whole["depths"] = json!({"top": 0});
    add_to(&mut doc, 1, whole);
    assert!(cuts(&doc).unwrap_err().contains("Maximum Stepdown"));
    let why = refusal(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1,
               "operation": inlay(&sketch, 4, json!({"bottom_gap": 4}))}),
    );
    assert!(why.contains("Bottom Gap"), "{why}");
}

#[test]
fn straight_walls_follow_their_clearance() {
    let (mut doc, sketch) = inlay_design();
    let straight = json!({"walls": "straight", "half": "piece", "pocket_depth": 3});
    let op = add_to(&mut doc, 1, inlay(&sketch, 5, straight));
    let alone = ends(&paths(&doc, 1)[0]);
    assert!((lowest(&alone) + 4.5).abs() < 1e-6);
    let clearance = clear_before(&mut doc, 1, op);
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let after = ends(&paths(&doc, 1)[1]);
    assert!(
        after.len() < alone.len(),
        "{} after {}",
        after.len(),
        alone.len()
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": clearance, "changes": {"stock_to_leave": 0.5}}),
    );
    let after = query(&doc, json!({"query": "cam_operations", "setup": 1}));
    for op in after["operations"].as_array().unwrap() {
        assert_ne!(op["state"], json!("up_to_date"), "{after}");
    }
}
