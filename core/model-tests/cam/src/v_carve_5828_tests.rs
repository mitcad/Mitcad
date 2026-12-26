// SPDX-License-Identifier: MIT
//! V-Carve through the model (mitcad#5828), on the mock kernel: a 40 x 30
//! block 10 high, a stroke 20 x 2 mm (F3) and a wider area 12 x 10 mm (F4)
//! sketched on its plane and carved from the block's top (Top 0). A 90
//! degree engraver with a sharp tip carves the stroke 1 mm deep inside its
//! outline; its values are saved and read back; a Flat Depth cuts the
//! wide area flat and says what the pointed tip leaves; Maximum Stepdown
//! cuts in passes; an end mill, a Bottom and a Flat Depth of 0 are refused
//! in words.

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

fn region(sketch: &str) -> Value {
    json!({"kind": "region", "sketch": sketch, "region": R})
}

/// The block, the stroke (F3) and the wide area (F4), a router with a
/// 6 mm flat end mill (1) and a 6 mm 90-degree engraver with a sharp tip
/// (2), and a setup whose stock's top is the block's.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [10, 10], "width": 20, "height": 2},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [10, 15], "width": 12, "height": 10},
        ]),
    );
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
                {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
                 "flute_length": 18, "length": 25,
                 "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}},
                {"number": 2, "name": "90 degree engraver", "shape": {"kind": "engraver", "angle": 90, "tip_diameter": 0},
                 "diameter": 6, "flute_length": 6, "length": 25,
                 "cutting": {"spindle_rpm": 18000, "feed": 800, "plunge_feed": 200}}
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 0}}}),
    );
    doc
}

/// A V-Carve of `sketch`'s rectangle from Z 0 with tool 2 and the kind's
/// `values`.
fn v_carve(sketch: &str, values: Value) -> Value {
    let mut kind = json!({"type": "v_carve"});
    for (k, v) in values.as_object().unwrap() {
        kind[k] = v.clone();
    }
    json!({"kind": kind, "tool": 2, "inputs": [region(sketch)], "depths": {"top": 0}})
}

/// The ends of the cutting moves of the setup's last operation, or its
/// error.
fn cuts(doc: &Document<MockKernel>) -> Result<Vec<[f64; 3]>, String> {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let op = paths["operations"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    if let Some(e) = op.get("error").and_then(Value::as_str) {
        return Err(e.to_owned());
    }
    Ok(op["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["kind"] != json!("rapid"))
        .map(|m| {
            let to = &m["to"];
            [number(&to[0]), number(&to[1]), number(&to[2])]
        })
        .collect())
}

fn deepest(cuts: &[[f64; 3]]) -> f64 {
    cuts.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min)
}

#[test]
fn a_2_mm_stroke_is_carved_1_mm_deep_inside_its_outline() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": v_carve("F3", json!({}))}),
    );
    let cuts = cuts(&doc).unwrap();
    assert!((deepest(&cuts) + 1.0).abs() < 1e-6, "{}", deepest(&cuts));
    for p in cuts.iter().filter(|p| p[2] < -1e-9) {
        // The cone's radius at the top is the depth: within the stroke.
        let depth = -p[2];
        assert!(
            p[0] >= 10.0 + depth - 0.011 && p[0] <= 30.0 - depth + 0.011,
            "{p:?}"
        );
        assert!(
            p[1] >= 10.0 + depth - 0.011 && p[1] <= 12.0 - depth + 0.011,
            "{p:?}"
        );
    }
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let op = &generated["setups"][0]["operations"][0];
    assert_eq!(op["state"], json!("up_to_date"), "{generated}");
    assert!(op.get("notes").is_none(), "{op}");
}

#[test]
fn its_values_are_saved_and_read_back() {
    let mut doc = design();
    let values = json!({"start_depth": 0.1, "flat_depth": 0.8, "sharp_corner_angle": 120,
                        "tolerance": 0.02, "flat_stepover": 0.3, "preserve_order": true});
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": v_carve("F3", values.clone())}),
    );
    let ops = query(&doc, json!({"query": "cam_operations", "setup": 1}))["operations"].clone();
    let kind = &ops[0]["kind"];
    assert_eq!(kind["type"], json!("v_carve"));
    for key in [
        "start_depth",
        "flat_depth",
        "sharp_corner_angle",
        "tolerance",
        "flat_stepover",
    ] {
        assert!(
            (number(&kind[key]) - number(&values[key])).abs() < 1e-12,
            "{key}: {kind}"
        );
    }
    assert_eq!(kind["preserve_order"], json!(true));
    let before = cuts(&doc).unwrap();
    // 0.1 below the top, at most 0.8 deeper.
    assert!(
        (deepest(&before) + 0.9).abs() < 1e-6,
        "{}",
        deepest(&before)
    );
    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.to_json(), saved);
    assert_eq!(cuts(&reopened).unwrap(), before);
}

#[test]
fn a_flat_depth_cuts_the_wide_area_flat_and_says_what_a_pointed_tip_leaves() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1,
               "operation": v_carve("F4", json!({"flat_depth": 1}))}),
    );
    let cuts = cuts(&doc).unwrap();
    assert!((deepest(&cuts) + 1.0).abs() < 1e-6);
    // The wall's ring 1 mm inside the area at the Flat Depth.
    assert!(
        cuts.iter()
            .any(|p| (p[0] - 11.0).abs() < 1e-6 && (p[2] + 1.0).abs() < 1e-6),
        "{cuts:?}"
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let notes = generated["setups"][0]["operations"][0]["notes"].to_string();
    assert!(notes.contains("ridges"), "{generated}");
}

#[test]
fn maximum_stepdown_cuts_in_passes() {
    let mut doc = design();
    let mut op = v_carve("F3", json!({}));
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": op.clone()}),
    );
    let one = cuts(&doc).unwrap();
    op["depths"]["step_down"] = json!(0.25);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": op}),
    );
    let passes = cuts(&doc).unwrap();
    assert!((deepest(&passes) + 1.0).abs() < 1e-6);
    assert!(passes.len() > one.len(), "{} {}", passes.len(), one.len());
    for level in [-0.25, -0.5, -0.75] {
        assert!(
            passes.iter().any(|p| (p[2] - level).abs() < 1e-6),
            "no pass at {level}"
        );
    }
}

#[test]
fn an_end_mill_a_bottom_and_a_flat_depth_of_0_are_refused_in_words() {
    let mut doc = design();
    let mut with_bottom = v_carve("F3", json!({}));
    with_bottom["depths"]["bottom"] = json!(-2);
    let e = refusal(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": with_bottom}),
    );
    assert!(e.contains("A V-Carve has no Bottom"), "{e}");
    let e = refusal(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1,
               "operation": v_carve("F3", json!({"flat_depth": 0}))}),
    );
    assert!(e.contains("The Flat Depth must be more than 0."), "{e}");
    // The Tolerance's limits, values of the sentence (mitcad#6503).
    for tolerance in [0.000_05, 2.0] {
        let e = refusal(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1,
                   "operation": v_carve("F3", json!({"tolerance": tolerance}))}),
        );
        assert!(
            e.contains("The V-Carve's tolerance must be from 0.0001 to 1 mm."),
            "{e}"
        );
    }
    let mut end_mill = v_carve("F3", json!({}));
    end_mill["tool"] = json!(1);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": end_mill}),
    );
    let e = cuts(&doc).unwrap_err();
    assert!(e.contains("engraving cutter or a chamfer mill"), "{e}");
}
