// SPDX-License-Identifier: MIT
//! A Contour's finishing (the Passes heading) on the mock kernel:
//! Multiple Finishing Passes stepped in to the wall, the Finish Feedrate on
//! the last, saved and cleared through `cam_operation_edit`, and refused on
//! another operation or with no passes.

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

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

/// A 40 x 30 block 10 high, a 12 x 10 rectangle at (10, 10) on a second
/// sketch (F3), a router with a 6 mm flat end mill (1), a 90 degree
/// engraving cutter with a sharp tip (3) and a 90 degree chamfer mill
/// with a 1 mm tip (4), and a setup whose stock's top is the block's (the
/// work zero at its front left corner, so that work X and Y are the
/// design's).
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [10, 10], "width": 12, "height": 10},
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
                {"number": 3, "name": "Engraver", "shape": {"kind": "engraver", "angle": 90, "tip_diameter": 0},
                 "diameter": 6, "flute_length": 3, "length": 20,
                 "cutting": {"spindle_rpm": 18000, "feed": 600, "plunge_feed": 200}},
                {"number": 4, "name": "Chamfer", "shape": {"kind": "chamfer", "angle": 90, "tip_diameter": 1},
                 "diameter": 10, "flute_length": 5, "length": 20,
                 "cutting": {"spindle_rpm": 18000, "feed": 600, "plunge_feed": 200}}
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 0}}}),
    );
    doc
}

/// The feeds of a toolpath's cuts at the bottom, by the X the left side
/// of the rectangle is cut at (not the entries, at the plunge feed).
fn left_cuts(op: &Value) -> Vec<(f64, f64)> {
    op["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["kind"] == json!("line"))
        .filter(|m| (number(&m["to"][2]) + 2.0).abs() < 1e-9)
        .map(|m| (number(&m["to"][0]), number(&m["feed"])))
        .filter(|(x, feed)| *x < 10.0 && *feed != 300.0)
        .collect()
}

fn outside(changes: Value) -> Value {
    let mut op = json!({"kind": {"type": "contour", "side": "outside"}, "tool": 1,
        "inputs": [{"kind": "region", "sketch": "F3", "region": R}],
        "depths": {"bottom": -2}});
    for (k, v) in changes.as_object().unwrap() {
        op[k] = v.clone();
    }
    op
}

#[test]
fn finishing_passes_step_in_to_the_wall_and_the_last_runs_at_the_finish_feed() {
    let mut doc = block();
    let added = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": outside(json!({}))}),
    );
    let id = added["operation"].clone();
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let plain =
        query(&doc, json!({"query": "cam_toolpaths", "setup": 1}))["operations"][0]["toolpath"]
            .clone();
    let plain_program = query(&doc, json!({"query": "cam_post", "setup": 1}))["text"].clone();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": {
            "finishing_passes": {"count": 3, "stepover": 0.5},
            "finish_feedrate": 400}}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let op = &generated["setups"][0]["operations"][0];
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let cuts = left_cuts(&paths["operations"][0]);
    // The 6 mm tool's centre 3 mm off the wall at X 10, the passes 0.5
    // apart from outside in: 6, 6.5, then 7 at 400 mm/min.
    let mut xs: Vec<f64> = cuts.iter().map(|c| c.0).collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    assert_eq!(xs.len(), 3, "{cuts:?}");
    for (x, want) in xs.iter().zip([6.0, 6.5, 7.0]) {
        assert!((x - want).abs() < 1e-6, "{cuts:?}");
    }
    for (x, feed) in &cuts {
        let want = if (x - 7.0).abs() < 1e-6 {
            400.0
        } else {
            1200.0
        };
        assert!((feed - want).abs() < 1e-9, "{cuts:?}");
    }
    let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    assert_eq!(sim["rapid_cuts"], json!([]), "{}", sim["rapid_cuts"]);

    // The repeat and the overlap on top, saved with the operation.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": {
            "repeat_finishing_pass": true, "finishing_overlap": 5}}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let op = &generated["setups"][0]["operations"][0];
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    let saved = query(&doc, json!({"query": "cam_operations", "setup": 1}));
    let saved = saved.to_string();
    for key in [
        "finishing_passes",
        "finish_feedrate",
        "repeat_finishing_pass",
        "finishing_overlap",
    ] {
        assert!(saved.contains(key), "{key}: {saved}");
    }

    // Cleared, one pass at the wall at the cutting feed: the toolpath and
    // the program are the ones made before.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": {
            "finishing_passes": null, "finish_feedrate": null,
            "repeat_finishing_pass": false, "finishing_overlap": null}}),
    );
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    assert_eq!(paths["operations"][0]["toolpath"], plain);
    let program = query(&doc, json!({"query": "cam_post", "setup": 1}))["text"].clone();
    assert_eq!(program, plain_program);
    let cuts = left_cuts(&paths["operations"][0]);
    assert!(!cuts.is_empty());
    for (x, feed) in &cuts {
        assert!(
            (x - 7.0).abs() < 1e-6 && (feed - 1200.0).abs() < 1e-9,
            "{cuts:?}"
        );
    }
}

#[test]
fn finishing_is_refused_off_a_contour_and_without_passes() {
    let mut doc = block();
    for operation in [
        json!({"kind": {"type": "pocket"}, "tool": 1,
               "inputs": [{"kind": "region", "sketch": "F3", "region": R}],
               "depths": {"bottom": -2}, "finish_feedrate": 400}),
        outside(json!({"finishing_passes": {"count": 0, "stepover": 0.5}})),
    ] {
        let refused = doc.command(
            &json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}).to_string(),
        );
        assert!(refused.is_err(), "{refused:?}");
    }
}
