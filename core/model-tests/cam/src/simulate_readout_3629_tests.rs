// SPDX-License-Identifier: MIT
//! What Simulate reads beside the drawn moves (mitcad#3629, GitHub
//! mitcad/Mitcad#1210) through `cam_toolpaths` on the mock kernel: each
//! operation's work offset (the setup's, the hand-over's on the
//! sub-spindle), a lathe operation's source move of each drawn move (an
//! arc's short lines and a live tool's unrolled ones all their move's),
//! the sub-spindle's moves as the program has them beside the moves
//! turned round onto the part, feeds per revolution marked, and a mill's
//! tool stick-out and spindle nose.

use std::collections::BTreeSet;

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

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// A 40 x 30 block 10 high and a second sketch's 40 x 30 rectangle (F3).
fn block(doc: &mut Document<MockKernel>) {
    command(
        doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
        ]),
    );
}

fn add(doc: &mut Document<MockKernel>, operation: Value) -> u64 {
    let added = command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    );
    added["operation"].as_u64().unwrap()
}

fn generated(doc: &mut Document<MockKernel>) {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    for op in generated["setups"][0]["operations"].as_array().unwrap() {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
}

/// The operation `id` of the first setup's `cam_toolpaths`.
fn toolpath(doc: &Document<MockKernel>, id: u64) -> Value {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    paths["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == json!(id))
        .unwrap_or_else(|| panic!("{paths}"))
        .clone()
}

/// The drawn moves' source moves: one per drawn move, from 0 up without
/// a gap, the last the source's last; the source moves each drawn move
/// stands for, in order.
fn source_moves(op: &Value, sources: usize) -> Vec<usize> {
    let drawn = op["toolpath"]["moves"].as_array().unwrap();
    let source: Vec<usize> = op["source_moves"]
        .as_array()
        .unwrap_or_else(|| panic!("no source moves: {op}"))
        .iter()
        .map(|i| i.as_u64().unwrap() as usize)
        .collect();
    assert_eq!(source.len(), drawn.len(), "{op}");
    assert_eq!(source.first(), Some(&0), "{op}");
    for pair in source.windows(2) {
        assert!(pair[1] == pair[0] || pair[1] == pair[0] + 1, "{source:?}");
    }
    assert_eq!(source.last(), Some(&(sources - 1)), "{op}");
    source
}

/// A two-axis lathe turning the block about the design's Z, its finish
/// following a points profile with a 1 mm radius in its inside corner, in
/// G55: an arc of the finish one move however many lines draw it, each
/// drawn move's feed per revolution, the setup's work offset.
#[test]
fn a_lathe_arc_is_one_move_in_its_work_offset() {
    let mut doc = Document::new(MockKernel::default());
    block(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": {
            "id": "lathe",
            "machine": {
                "name": "Lathe",
                "controller": "fanuc_turning",
                "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
                "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
                "max_feed": 5000,
                "rapid_feed": 20000,
                "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50}
            },
            "tools": {"tools": [
                {"number": 1, "name": "Turning", "shape": {"kind": "turning", "nose_radius": 0.4},
                 "diameter": 20, "flute_length": 3, "length": 30}
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {
            "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5},
            "work_offset": 2,
            "lathe": {"profiles": [{"id": 1, "name": "Step", "points": [
                {"x": 36, "z": 0}, {"x": 36, "z": -6, "corner": 1},
                {"x": 40, "z": -6}, {"x": 40, "z": -10}]}]}
        }}),
    );
    let finish = add(
        &mut doc,
        json!({"kind": {"type": "turn_finish", "side": "outside"}, "tool": 1,
               "turning": {"profile": 1}}),
    );
    generated(&mut doc);

    let op = toolpath(&doc, finish);
    assert_eq!(op["work_offset"], json!(2), "{op}");
    assert_eq!(op["feed_per_revolution"], json!(true), "{op}");
    assert!(op.get("work_toolpath").is_none(), "{op}");
    let path = op["turn_path"]["moves"].as_array().unwrap();
    let drawn = op["toolpath"]["moves"].as_array().unwrap();
    let source = source_moves(&op, path.len());
    // Each arc: all its lines its move, the last ending where the arc
    // ends; the corner's drawn as more than one line.
    let arcs: Vec<usize> = (0..path.len())
        .filter(|&i| path[i]["kind"] == json!("arc"))
        .collect();
    assert!(!arcs.is_empty(), "no arc: {op}");
    let mut longest = 0;
    for arc in arcs {
        let lines: Vec<usize> = (0..drawn.len()).filter(|&k| source[k] == arc).collect();
        longest = longest.max(lines.len());
        let last = &drawn[*lines.last().unwrap()]["to"];
        assert!(near(number(&last[0]), number(&path[arc]["to"][0])), "{op}");
        assert!(near(number(&last[2]), number(&path[arc]["to"][1])), "{op}");
    }
    assert!(longest > 1, "{op}");
    // Every other move one drawn move.
    let distinct: BTreeSet<usize> = source.iter().copied().collect();
    assert_eq!(distinct.len(), path.len());
}

/// The mill-turn of axes_tests.rs (a C axis, live tools, a sub-spindle)
/// handing the block over in G56: the main spindle's operations in the
/// setup's G54, the back faced on the sub-spindle in G56 with its moves
/// as the program has them (Y and Z turned round against the drawn ones),
/// a live tool's unrolled lines one move each, its feeds per minute.
#[test]
fn the_sub_spindle_reads_in_the_hand_over_offset() {
    let mut doc = Document::new(MockKernel::default());
    block(&mut doc);
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create", "plane": "xz"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [18, -6], "width": 4, "height": 2},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": {
            "id": "mill-turn",
            "machine": {
                "name": "Mill-turn",
                "controller": "fanuc_turning",
                "travel": {"min": [-60, -40, -300], "max": [150, 40, 200]},
                "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
                "max_feed": 5000,
                "rapid_feed": 20000,
                "lathe": {"turret_stations": 12, "chuck_diameter": 160, "chuck_length": 50,
                          "axes": {"c": true, "live_tools": true, "sub_spindle": true}}
            },
            "tools": {"tools": [
                {"number": 1, "name": "Turning", "shape": {"kind": "turning", "nose_radius": 0.4},
                 "diameter": 20, "flute_length": 3, "length": 30},
                {"number": 2, "name": "Parting", "shape": {"kind": "parting", "width": 3},
                 "diameter": 20, "flute_length": 25, "length": 30}
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "mill-turn", "tool": {
            "number": 10, "shape": {"kind": "flat"}, "diameter": 1.0, "mount": "radial",
            "cutting": {"spindle_rpm": 2000, "feed": 200, "plunge_feed": 100}}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {
            "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5},
            "lathe": {"hand_over": {"withdraw": "40 mm", "rpm": 600, "work_offset": 3}}
        }}),
    );
    let face = add(&mut doc, json!({"kind": {"type": "turn_face"}, "tool": 1}));
    // The XZ sketch's rectangle wrapped onto the diameter.
    let wrapped = add(
        &mut doc,
        json!({"kind": {"type": "contour", "side": "on"}, "tool": 10, "live": "diameter",
               "inputs": [{"kind": "region", "sketch": "F3", "region": R}],
               "depths": {"bottom": 29}}),
    );
    add(
        &mut doc,
        json!({"kind": {"type": "turn_part_off"}, "tool": 2}),
    );
    let back = add(
        &mut doc,
        json!({"kind": {"type": "turn_face"}, "tool": 1, "sub_spindle": true}),
    );
    generated(&mut doc);

    let main = toolpath(&doc, face);
    assert_eq!(main["work_offset"], json!(1), "{main}");
    assert!(main.get("work_toolpath").is_none(), "{main}");

    let live = toolpath(&doc, wrapped);
    assert_eq!(live["work_offset"], json!(1), "{live}");
    assert!(live.get("feed_per_revolution").is_none(), "{live}");
    let sources = live["live"]["path"]["moves"].as_array().unwrap().len();
    let source = source_moves(&live, sources);
    // Round the cylinder a move is drawn as short lines.
    assert!(source.len() > sources, "{live}");

    let sub = toolpath(&doc, back);
    assert_eq!(sub["sub_spindle"], json!(true), "{sub}");
    assert_eq!(sub["work_offset"], json!(3), "{sub}");
    assert_eq!(sub["feed_per_revolution"], json!(true), "{sub}");
    let sources = sub["turn_path"]["moves"].as_array().unwrap().len();
    source_moves(&sub, sources);
    let drawn = sub["toolpath"]["moves"].as_array().unwrap();
    let work = sub["work_toolpath"]["moves"]
        .as_array()
        .unwrap_or_else(|| panic!("no work moves: {sub}"));
    assert_eq!(work.len(), drawn.len(), "{sub}");
    // The drawn Z is the program's turned round at one place, the part's
    // back; X the same, Y turned round.
    let turned = number(&drawn[0]["to"][2]) + number(&work[0]["to"][2]);
    for (d, w) in drawn.iter().zip(work) {
        assert_eq!(d["kind"], w["kind"], "{sub}");
        assert!(near(number(&d["to"][0]), number(&w["to"][0])), "{sub}");
        assert!(near(number(&d["to"][1]), -number(&w["to"][1])), "{sub}");
        assert!(
            near(number(&d["to"][2]) + number(&w["to"][2]), turned),
            "{sub}"
        );
    }
}

/// A mill setup in G57: the work offset, the tool's stick-out and the
/// machine's spindle nose; an outside contour's corner arcs one move each.
#[test]
fn a_mill_reads_its_offset_tool_and_spindle_nose() {
    let mut doc = Document::new(MockKernel::default());
    block(&mut doc);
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
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 0},
                                                 "work_offset": 4}}),
    );
    let contour = add(
        &mut doc,
        json!({"kind": {"type": "contour", "side": "outside"}, "tool": 1,
               "inputs": [{"kind": "region", "sketch": "F1", "region": R}],
               "depths": {"bottom": -2}}),
    );
    generated(&mut doc);

    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    assert_eq!(
        paths["spindle_nose"],
        json!({"diameter": 50.0, "length": 80.0}),
        "{paths}"
    );
    let op = toolpath(&doc, contour);
    assert_eq!(op["work_offset"], json!(4), "{op}");
    assert_eq!(op["spindle_rpm"], json!(18000.0), "{op}");
    assert_eq!(op["tool"]["length"], json!(25.0), "{op}");
    // A mill's moves are their own: no source moves, arcs kept whole.
    assert!(op.get("source_moves").is_none(), "{op}");
    assert!(op.get("feed_per_revolution").is_none(), "{op}");
    let moves = op["toolpath"]["moves"].as_array().unwrap();
    assert!(moves.iter().any(|m| m["kind"] == json!("arc")), "{op}");
}
