// SPDX-License-Identifier: MIT
//! A Contour's ramp down the contour (mitcad#3017, GitHub
//! mitcad/Mitcad#1028) through the JSON api on the mock kernel: kept with
//! the operation as typed and handed to the engine, the toolpath going
//! down all the way at the ramp feed and once round level at the bottom,
//! the program and the stock simulation; cleared by an edit; refused on
//! another operation, with holding tabs and with bad values.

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

fn point(value: &Value) -> [f64; 3] {
    [number(&value[0]), number(&value[1]), number(&value[2])]
}

/// A 40 x 30 block 10 high, a 12 x 10 rectangle at (10, 10) on a second
/// sketch (F3), a router with a 6 mm flat end mill (1: flutes 18 mm, feed
/// 1200, plunge feed 300) and a setup whose stock's top is the block's
/// (work X and Y the design's).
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
                 "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}}
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 0}}}),
    );
    doc
}

/// A Contour inside F3's rectangle 5 mm deep with the extra fields given.
fn pocket_wall(extra: Value) -> Value {
    let mut op = json!({"kind": {"type": "contour", "side": "inside"}, "tool": 1,
        "inputs": [{"kind": "region", "sketch": "F3", "region": R}],
        "depths": {"bottom": -5}});
    for (k, v) in extra.as_object().unwrap() {
        op[k] = v.clone();
    }
    op
}

fn add(doc: &mut Document<MockKernel>, operation: Value) -> u64 {
    let added = command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    );
    added["operation"].as_u64().unwrap()
}

/// The generated operations' states and errors.
fn generate(doc: &mut Document<MockKernel>) -> Vec<Value> {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    generated["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .clone()
}

#[test]
fn a_contour_ramps_down_its_outline_at_the_ramp_feed_then_goes_once_round_level() {
    let mut doc = block();
    add(
        &mut doc,
        pocket_wall(json!({"contour_ramp": {"angle": "2 deg", "feed": "250 mm"}})),
    );
    // Kept as typed, the step down left out.
    let operations = query(&doc, json!({"query": "cam_operations", "setup": 1}));
    assert_eq!(
        operations["operations"][0]["contour_ramp"],
        json!({"angle": "2 deg", "feed": "250 mm"}),
        "{operations}"
    );
    for op in generate(&mut doc) {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let op = &paths["operations"][0];
    assert!(op.get("error").is_none(), "{op}");
    // The tool center runs round a 6 x 4 rectangle (20 mm): 2 degrees let
    // it go down 0.698 a lap, so 8 laps of 0.625 down to -5.
    let mut at: Option<[f64; 3]> = None;
    let (mut plunges, mut down, mut level) = (0, 0, 0.0);
    let mut lowest = f64::INFINITY;
    for m in op["toolpath"]["moves"].as_array().unwrap() {
        let to = point(&m["to"]);
        if let (Some(from), false) = (at, m["kind"] == json!("rapid")) {
            assert!(to[2] <= from[2] + 1e-9, "goes up at {m}");
            let across = (to[0] - from[0]).hypot(to[1] - from[1]);
            let feed = number(&m["feed"]);
            if to[2] < from[2] - 1e-9 && across < 1e-9 {
                // Straight down: only to the top, at the plunge feed.
                plunges += 1;
                assert_eq!(to[2], 0.0, "{m}");
                assert_eq!(feed, 300.0, "{m}");
            } else if to[2] < from[2] - 1e-9 {
                down += 1;
                assert_eq!(feed, 250.0, "{m}");
                assert!(
                    from[2] - to[2] <= across * 2f64.to_radians().tan() + 1e-9,
                    "{m}"
                );
            } else {
                assert_eq!(feed, 1200.0, "{m}");
                assert_eq!(to[2], -5.0, "{m}");
                level += across;
            }
            lowest = lowest.min(to[2]);
        }
        at = Some(to);
    }
    assert_eq!(plunges, 1);
    assert!(down >= 8, "{down}");
    assert_eq!(lowest, -5.0);
    assert!((level - 20.0).abs() < 1e-6, "{level}");
    // The program: one feed move straight down, Z only going down while
    // it cuts.
    let posted = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let text = posted["text"].as_str().unwrap();
    assert!(text.contains("F250"), "{text}");
    // The stock as cut: no rapid into it, down to the bottom.
    let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    assert_eq!(sim["rapid_cuts"], json!([]), "{}", sim["rapid_cuts"]);
    assert!(
        (number(&sim["lowest"]) + 5.0).abs() < 1e-6,
        "{}",
        sim["lowest"]
    );
}

#[test]
fn an_edit_clears_the_ramp_and_the_passes_at_set_depths_come_back() {
    let mut doc = block();
    let id = add(
        &mut doc,
        pocket_wall(json!({"contour_ramp": {"angle": 2, "max_stepdown": "1 mm"},
                           "entry": {"kind": "ramp", "angle": "5 deg"}})),
    );
    generate(&mut doc);
    let ramped = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": {"contour_ramp": null}}),
    );
    let operations = query(&doc, json!({"query": "cam_operations", "setup": 1}));
    let op = &operations["operations"][0];
    assert!(op.get("contour_ramp").is_none(), "{op}");
    // The entry kept its own values all along.
    assert_eq!(
        op["entry"],
        json!({"kind": "ramp", "angle": "5 deg"}),
        "{op}"
    );
    generate(&mut doc);
    let passes = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    assert_ne!(
        ramped["operations"][0]["toolpath"],
        passes["operations"][0]["toolpath"]
    );
}

#[test]
fn another_operation_tabs_and_bad_values_are_refused() {
    let mut doc = block();
    let pocket = json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
        "kind": {"type": "pocket"}, "tool": 1, "contour_ramp": {"angle": 2},
        "inputs": [{"kind": "region", "sketch": "F3", "region": R}]}});
    let e = doc.command(&pocket.to_string()).unwrap_err().to_string();
    assert!(e.contains("Only a Contour ramps down its outlines."), "{e}");
    for (extra, wanted) in [
        (
            json!({"contour_ramp": {"angle": 2}, "tabs": {"count": 2, "width": 3, "height": 1}}),
            "Holding tabs need passes at set depths: cut without the ramp down the contour.",
        ),
        (
            json!({"contour_ramp": {"angle": "90 deg"}}),
            "The ramping angle must be more than 0 and less than 90 degrees.",
        ),
        (
            json!({"contour_ramp": {"angle": 2, "feed": 0}}),
            "The ramp feedrate must be more than zero.",
        ),
        (
            json!({"contour_ramp": {"angle": 2, "max_stepdown": "20 mm"}}),
            "The maximum ramp stepdown is deeper than the tool's flutes are long.",
        ),
    ] {
        let mut doc = block();
        add(&mut doc, pocket_wall(extra.clone()));
        let ops = generate(&mut doc);
        assert_eq!(ops[0]["state"], json!("failed"), "{extra}: {}", ops[0]);
        assert!(
            ops[0]["error"].as_str().unwrap().contains(wanted),
            "{extra}: {}",
            ops[0]
        );
    }
}
