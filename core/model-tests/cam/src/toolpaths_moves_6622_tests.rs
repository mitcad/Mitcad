// SPDX-License-Identifier: MIT
//! `cam_toolpaths` with `"moves": false` (mitcad#6622) through the JSON api
//! on the mock kernel: the answer is the full one with each toolpath's
//! number of moves in the list's place, without the other lists of moves
//! and without the checks' findings: the counts, errors, tools, readouts
//! and the work frame are the full answer's, of a milling setup with a
//! failed operation and of a mill-turn lathe's turning, live-tool and
//! sub-spindle operations. Without `moves`, and with `true`, the answer has
//! them all.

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

/// A 40 x 30 block 10 high (F2) and a second sketch's rectangle.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create", "plane": "xz"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [18, -6], "width": 4, "height": 2},
        ]),
    );
    doc
}

fn add(doc: &mut Document<MockKernel>, operation: Value) -> u64 {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    )["operation"]
        .as_u64()
        .unwrap()
}

/// The full answer as `"moves": false` gives it.
fn counted(full: &Value) -> Value {
    let mut out = full.clone();
    let top = out.as_object_mut().unwrap();
    top.remove("findings").expect("the full answer's findings");
    top.remove("checks_partial");
    for op in out["operations"].as_array_mut().unwrap() {
        let op = op.as_object_mut().unwrap();
        if let Some(path) = op.get_mut("toolpath") {
            let moves = path["moves"].as_array().unwrap().len();
            assert!(moves > 0, "{full}");
            *path = json!({"moves": moves});
        }
        for list in ["turn_path", "source_moves", "work_toolpath"] {
            op.remove(list);
        }
        if let Some(live) = op.get_mut("live") {
            live.as_object_mut().unwrap().remove("path");
        }
    }
    out
}

/// Whether a value has a move (an object with its `kind` and `to`).
fn has_a_move(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            (map.contains_key("kind") && map.contains_key("to")) || map.values().any(has_a_move)
        }
        Value::Array(list) => list.iter().any(has_a_move),
        _ => false,
    }
}

/// The three ways to ask, of the whole setup or of `operations`; the
/// answer without the moves.
fn asked(doc: &Document<MockKernel>, operations: Option<&[u64]>) -> Value {
    let ask = |moves: Option<bool>| {
        let mut request = json!({"query": "cam_toolpaths", "setup": 1});
        if let Some(ids) = operations {
            request["operations"] = json!(ids);
        }
        if let Some(moves) = moves {
            request["moves"] = json!(moves);
        }
        query(doc, request)
    };
    let full = ask(None);
    assert!(has_a_move(&full), "{full}");
    assert_eq!(ask(Some(true)), full);
    let brief = ask(Some(false));
    assert_eq!(brief, counted(&full));
    assert!(!has_a_move(&brief), "{brief}");
    assert!(brief.get("findings").is_none(), "{brief}");
    brief
}

/// A mill: a facing the machine check finds fault with, a contour, and a
/// facing whose tool was taken out of the library.
#[test]
fn a_mills_toolpaths_without_moves_give_counts_errors_tools_and_frame() {
    let mut doc = block();
    command(
        &mut doc,
        json!([
            {"cmd": "cam_machine_put", "machine": {
                "id": "router",
                "machine": {
                    "name": "Bench router", "controller": "grbl",
                    "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
                    "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                                "nose_diameter": 50, "nose_length": 80},
                    "max_feed": 5000, "rapid_feed": 6000,
                    "tool_changer": {"kind": "manual"}
                },
                "tools": {"tools": [
                    {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
                     "flute_length": 18, "length": 25,
                     "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}},
                    {"number": 3, "name": "3 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 3,
                     "flute_length": 9, "length": 20,
                     "cutting": {"spindle_rpm": 18000, "feed": 600, "plunge_feed": 150}}
                ]}
            }},
            {"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 1}}},
        ]),
    );
    let facing = add(
        &mut doc,
        json!({"kind": {"type": "facing"}, "tool": 1, "depths": {"bottom": -1},
               "cutting": {"spindle_rpm": 30000, "feed": 800}}),
    );
    let contour = add(
        &mut doc,
        json!({"kind": {"type": "contour", "side": "outside"}, "tool": 1,
               "inputs": [{"kind": "region", "sketch": "F1", "region": R}],
               "depths": {"bottom": -3}}),
    );
    let gone = add(
        &mut doc,
        json!({"kind": {"type": "facing"}, "tool": 3, "depths": {"bottom": -2}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_tool_delete", "machine": "router", "number": 3}),
    );

    let brief = asked(&doc, None);
    let ops = brief["operations"].as_array().unwrap();
    assert_eq!(ops.len(), 3, "{brief}");
    for (op, id) in ops.iter().zip([facing, contour]) {
        assert_eq!(op["id"], json!(id), "{brief}");
        assert!(op["toolpath"]["moves"].as_u64().unwrap() > 0, "{brief}");
        assert_eq!(op["tool"]["diameter"], json!(6.0), "{brief}");
    }
    assert_eq!(ops[2]["id"], json!(gone), "{brief}");
    assert!(ops[2]["error"].is_string(), "{brief}");
    assert!(ops[2].get("toolpath").is_none(), "{brief}");
    assert!(brief["work"]["origin"].is_array(), "{brief}");
    assert!(brief["spindle_nose"].is_object(), "{brief}");
    assert!(brief.get("checks_partial").is_none(), "{brief}");

    // Some of the operations: the same of those.
    let some = asked(&doc, Some(&[contour]));
    assert_eq!(some["operations"], json!([ops[1]]), "{some}");
}

/// A mill-turn lathe: a turned face, a live tool's contour round the
/// diameter, the parting off and the back faced on the sub-spindle.
#[test]
fn a_mill_turns_toolpaths_without_moves_have_no_list_of_moves() {
    let mut doc = block();
    command(
        &mut doc,
        json!([
            {"cmd": "cam_machine_put", "machine": {
                "id": "mill-turn",
                "machine": {
                    "name": "Mill-turn", "controller": "fanuc_turning",
                    "travel": {"min": [-60, -40, -300], "max": [150, 40, 200]},
                    "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
                    "max_feed": 5000, "rapid_feed": 20000,
                    "lathe": {"turret_stations": 12, "chuck_diameter": 160, "chuck_length": 50,
                              "axes": {"c": true, "live_tools": true, "sub_spindle": true}}
                },
                "tools": {"tools": [
                    {"number": 1, "name": "Turning", "shape": {"kind": "turning", "nose_radius": 0.4},
                     "diameter": 20, "flute_length": 3, "length": 30},
                    {"number": 2, "name": "Parting", "shape": {"kind": "parting", "width": 3},
                     "diameter": 20, "flute_length": 25, "length": 30}
                ]}
            }},
            {"cmd": "cam_tool_put", "machine": "mill-turn", "tool": {
                "number": 10, "shape": {"kind": "flat"}, "diameter": 1.0, "mount": "radial",
                "cutting": {"spindle_rpm": 2000, "feed": 200, "plunge_feed": 100}}},
            {"cmd": "cam_setup_add", "setup": {
                "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5},
                "lathe": {"hand_over": {"withdraw": "40 mm", "rpm": 600, "work_offset": 3}}}},
        ]),
    );
    for operation in [
        json!({"kind": {"type": "turn_face"}, "tool": 1}),
        json!({"kind": {"type": "contour", "side": "on"}, "tool": 10, "live": "diameter",
               "inputs": [{"kind": "region", "sketch": "F3", "region": R}],
               "depths": {"bottom": 29}}),
        json!({"kind": {"type": "turn_part_off"}, "tool": 2}),
        json!({"kind": {"type": "turn_face"}, "tool": 1, "sub_spindle": true}),
    ] {
        add(&mut doc, operation);
    }

    let brief = asked(&doc, None);
    assert_eq!(brief["turning"], json!(true), "{brief}");
    let ops = brief["operations"].as_array().unwrap();
    assert_eq!(ops.len(), 4, "{brief}");
    for op in ops {
        assert!(op["toolpath"]["moves"].as_u64().unwrap() > 0, "{op}");
        assert!(op["tool"]["diameter"].is_number(), "{op}");
    }
    // What tells a mill-turn setup stays, with the readouts.
    assert_eq!(ops[1]["live"]["side"]["kind"], json!("diameter"), "{brief}");
    assert_eq!(ops[3]["sub_spindle"], json!(true), "{brief}");
    assert_eq!(ops[3]["work_offset"], json!(3), "{brief}");
}
