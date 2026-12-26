// SPDX-License-Identifier: MIT
//! Router Edge milling (mitcad#2604, step 7) on the mock kernel: the cut
//! of a Router Edge run with the same router bit, its centre along the
//! bit's centre line at the Router Edge's depth. Along an edge the centre
//! runs the bearing's radius out from the edge, on past the outside
//! corners until the bit is clear of the board; along a path it is the
//! path, run out of the board at a through end and ending where a stopped
//! end stops. A bit that widens going up cuts in passes of the step down,
//! a dovetail in one pass. The tool is taken from the machine's library
//! when none is given, also when the operation is edited into a setup on
//! another machine (mitcad#6642); another bit, a feature that is not a Router Edge
//! and picks of its own are refused in words.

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

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was taken: {result}"),
        Err(e) => e.to_string(),
    }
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

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() < 1e-6)
}

/// A board 100 x 60 x 22 from the origin (Box1, F1.b0), a line across it
/// on a sketch (F2: c3 from its front edge at x = 50 to 20 before its
/// back), a Router Edge with a 6 mm roundover on a 12.7 mm bearing along
/// its front edge (F3) and one with a 14 mm dovetail bit, 8 deep along the
/// line, stopped at its end (F4); a bench router whose library has a flat
/// end mill (1), that roundover (2), that dovetail bit (3) and a 3 mm
/// roundover (4); a setup round the board, its work zero at the top's
/// front left corner (work X and Y the design's, work Z 22 below).
fn routed() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let kernel = doc.kernel();
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.box_edge_curves.set(true);
    kernel.box_face_outlines.set(true);
    kernel.copies_by_bounds.set(true);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
              "length": 100, "width": 60, "height": 22, "operation": "new_body"}},
            {"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
              {"id": "p1", "type": "point", "at": [50, 0], "fixed": true},
              {"id": "p2", "type": "point", "at": [50, 40], "fixed": true},
              {"id": "c3", "type": "line", "start": "p1", "end": "p2", "fixed": true}]}},
            {"cmd": "add_feature", "def": {"type": "router_edge", "body": "F1.b0", "face": "F1:top",
              "edges": ["E{F1:side0|F1:top}"], "profile": "roundover", "radius": 6, "bearing": 12.7}},
            {"cmd": "add_feature", "def": {"type": "router_edge", "body": "F1.b0", "face": "F1:top",
              "path": {"sketch": "F2", "curves": ["c3"]}, "profile": "dovetail", "diameter": 14,
              "length": 12, "depth": 8, "ends": "stopped_end"}},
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
                {"number": 2, "shape": {"kind": "router",
                  "bit": {"profile": "roundover", "radius": 6, "bearing": 12.7}},
                 "diameter": 24.7, "flute_length": 13, "length": 40,
                 "cutting": {"spindle_rpm": 16000, "feed": 1500, "plunge_feed": 400}},
                {"number": 3, "shape": {"kind": "router",
                  "bit": {"profile": "dovetail", "diameter": 14, "angle": 14, "length": 12}},
                 "diameter": 14, "flute_length": 12, "length": 40,
                 "cutting": {"spindle_rpm": 16000, "feed": 1000, "plunge_feed": 300}},
                {"number": 4, "shape": {"kind": "router",
                  "bit": {"profile": "roundover", "radius": 3, "bearing": 12.7}},
                 "diameter": 18.7, "flute_length": 10, "length": 40,
                 "cutting": {"spindle_rpm": 16000, "feed": 1500, "plunge_feed": 400}}
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies"}}}),
    );
    doc
}

/// The ends of an operation's feed moves (plunges and cuts), in order.
fn cut_ends(op: &Value) -> Vec<[f64; 3]> {
    op["toolpath"]["moves"]
        .as_array()
        .unwrap_or_else(|| panic!("no toolpath: {op}"))
        .iter()
        .filter(|m| m["kind"] != json!("rapid"))
        .map(|m| point(&m["to"]))
        .collect()
}

fn add_operation(doc: &mut Document<MockKernel>, operation: Value) -> u32 {
    let added = command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    );
    added["operation"]
        .as_u64()
        .unwrap_or_else(|| panic!("no id: {added}")) as u32
}

/// The setup's operations after Generate, by the toolpaths query.
fn generated(doc: &mut Document<MockKernel>) -> Vec<Value> {
    command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    paths["operations"].as_array().unwrap().clone()
}

#[test]
fn a_roundover_along_an_edge_runs_its_bearing_out_from_the_edge() {
    let mut doc = routed();
    // No tool given: the library's bit like the Router Edge's.
    add_operation(
        &mut doc,
        json!({"kind": {"type": "router_edge", "feature": "F3"}}),
    );
    let ops = generated(&mut doc);
    assert!(ops[0].get("error").is_none(), "{}", ops[0]);
    assert_eq!(ops[0]["tool"]["number"], json!(2), "{}", ops[0]);
    // One pass (the step down the bit's cutting length): down 6.35 out
    // from the front edge, run on 12.35 + 1 past the board's corners, 6
    // below its top.
    let ends = cut_ends(&ops[0]);
    assert_eq!(ends.len(), 2, "{ends:?}");
    assert!(near(ends[0], [-13.35, -6.35, -6.0]), "{ends:?}");
    assert!(near(ends[1], [113.35, -6.35, -6.0]), "{ends:?}");
}

#[test]
fn a_bearingless_library_bit_with_the_same_cutting_tip_runs_the_modelled_path() {
    let mut doc = routed();
    let kind = json!({"type": "router_edge", "feature": "F3"});
    add_operation(&mut doc, json!({"kind": kind}));
    let original = generated(&mut doc)[0]["toolpath"].clone();
    assert!(
        original["moves"]
            .as_array()
            .is_some_and(|moves| !moves.is_empty())
    );

    // Replace the bearing-guided library bit through the tool editor's API.
    // Auto selection and generation must both accept its bearingless equivalent.
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
            "number": 2, "shape": {"kind": "router", "profile": "roundover",
                                    "radius": 6, "tip_diameter": 12.7},
            "diameter": 0, "flute_length": 13, "length": 40,
            "cutting": {"spindle_rpm": 16000, "feed": 1500, "plunge_feed": 400}
        }}),
    );
    add_operation(&mut doc, json!({"kind": kind}));
    let ops = generated(&mut doc);
    assert_eq!(ops[1]["tool"]["number"], json!(2));
    assert_eq!(ops[1]["toolpath"], original);

    // An equal roundover radius with a narrower tip cuts a different shape.
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
            "number": 5, "shape": {"kind": "router", "profile": "roundover", "radius": 6},
            "diameter": 0, "flute_length": 13, "length": 40,
            "cutting": {"spindle_rpm": 16000, "feed": 1500, "plunge_feed": 400}
        }}),
    );
    add_operation(&mut doc, json!({"kind": kind, "tool": 5}));
    let ops = generated(&mut doc);
    assert!(
        ops[2]["error"]
            .as_str()
            .unwrap()
            .contains("not the router bit")
    );
}

#[test]
fn a_roundover_cuts_in_passes_and_a_dovetail_in_one() {
    let mut doc = routed();
    add_operation(
        &mut doc,
        json!({"kind": {"type": "router_edge", "feature": "F3"}, "tool": 2,
               "depths": {"step_down": 3}}),
    );
    add_operation(
        &mut doc,
        json!({"kind": {"type": "router_edge", "feature": "F4"}, "tool": 3,
               "depths": {"step_down": 2}}),
    );
    let ops = generated(&mut doc);
    for op in &ops {
        assert!(op.get("error").is_none(), "{op}");
    }
    let edge = cut_ends(&ops[0]);
    assert_eq!(edge.len(), 4, "{edge:?}");
    assert!(near(edge[0], [-13.35, -6.35, -3.0]), "{edge:?}");
    assert!(near(edge[3], [113.35, -6.35, -6.0]), "{edge:?}");
    // The groove: from 7 + 1 out of the board's front up the line to its
    // stopped end, 8 deep, in one pass whatever the step down.
    let groove = cut_ends(&ops[1]);
    assert_eq!(groove.len(), 2, "{groove:?}");
    assert!(near(groove[0], [50.0, -8.0, -8.0]), "{groove:?}");
    assert!(near(groove[1], [50.0, 40.0, -8.0]), "{groove:?}");

    // The stock as cut: down to the groove's floor, the dovetail flat
    // across its 14 mm there.
    let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    assert!(
        (number(&sim["lowest"]) + 8.0).abs() < 1e-6,
        "{}",
        sim["lowest"]
    );
    assert!(number(&sim["removed"]) > 0.0, "{}", sim["removed"]);
}

#[test]
fn another_bit_a_feature_that_is_no_router_edge_and_picks_are_refused() {
    let mut doc = routed();
    // The 3 mm roundover is not the Router Edge's 6 mm one.
    add_operation(
        &mut doc,
        json!({"kind": {"type": "router_edge", "feature": "F3"}, "tool": 4}),
    );
    // A flat end mill is no router bit.
    add_operation(
        &mut doc,
        json!({"kind": {"type": "router_edge", "feature": "F4"}, "tool": 1}),
    );
    let ops = generated(&mut doc);
    for (op, why) in ops.iter().zip([
        "not the router bit its Router Edge cuts with",
        "is not a router bit",
    ]) {
        let error = op["error"].as_str().unwrap_or_else(|| panic!("{op}"));
        assert!(error.contains(why), "{error}");
    }
    let box_feature = refused(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "router_edge", "feature": "F1"}, "tool": 2}}),
    );
    assert!(box_feature.contains("runs a Router Edge"), "{box_feature}");
    let picks = refused(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "router_edge", "feature": "F3"}, "tool": 2,
            "inputs": [{"kind": "stock"}]}}),
    );
    assert!(picks.contains("no picks of its own"), "{picks}");
    let bottom = refused(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "router_edge", "feature": "F3"}, "tool": 2,
            "depths": {"bottom": -3}}}),
    );
    assert!(bottom.contains("leave Top and Bottom empty"), "{bottom}");
}

/// The names, tools and step downs of a setup's operations.
fn listed(doc: &Document<MockKernel>, setup: u32) -> Vec<Value> {
    let answer = query(doc, json!({"query": "cam_operations", "setup": setup}));
    answer["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|op| json!([op["name"], op["tool"], op["depths"]["step_down"]]))
        .collect()
}

/// Edited into a setup on a machine whose numbers are others, the
/// operation takes that machine's bit like its Router Edge's (mitcad#6642).
#[test]
fn an_operation_edited_into_another_setup_takes_the_bit_of_its_machine() {
    let mut doc = routed();
    let id = add_operation(
        &mut doc,
        json!({"kind": {"type": "router_edge", "feature": "F3"}}),
    );
    let machine = |id: &str, tools: Value| {
        json!({"cmd": "cam_machine_put", "machine": {
            "id": id,
            "machine": {
                "name": id,
                "controller": "grbl",
                "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
                "spindle": {"min_rpm": 8000, "max_rpm": 24000, "nose_diameter": 50, "nose_length": 80},
                "max_feed": 5000,
                "rapid_feed": 6000
            },
            "tools": {"tools": tools}
        }})
    };
    let cutting = json!({"spindle_rpm": 16000, "feed": 1500, "plunge_feed": 400});
    let flat = json!({"number": 11, "shape": {"kind": "flat"}, "diameter": 6,
                      "flute_length": 18, "length": 25, "cutting": cutting});
    let roundover = json!({"number": 12, "shape": {"kind": "router",
                             "bit": {"profile": "roundover", "radius": 6, "bearing": 12.7}},
                           "diameter": 24.7, "flute_length": 13, "length": 40, "cutting": cutting});
    command(&mut doc, machine("large", json!([flat, roundover])));
    command(&mut doc, machine("bare", json!([flat])));
    for name in ["large", "bare"] {
        command(
            &mut doc,
            json!({"cmd": "cam_setup_add", "setup": {
                "machine": name, "stock": {"kind": "around_bodies"}}}),
        );
    }
    let setups = query(&doc, json!({"query": "cam_setups"}));
    let setup = |k: usize| setups["setups"][k]["id"].as_u64().unwrap() as u32;
    let (first, large, bare) = (setup(0), setup(1), setup(2));
    let before = listed(&doc, first);
    assert_eq!(before, [json!(["Router Edge 1", 2, null])]);

    // No tool named, and the other machine's named: its bit 12, one step.
    for changes in [
        json!({"depths": {"step_down": 2.5}}),
        json!({"depths": {"step_down": 2.5}, "tool": 12}),
    ] {
        let depth = doc.undo_depth();
        command(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": id, "setup": large, "changes": changes}),
        );
        assert!(listed(&doc, first).is_empty(), "{changes}");
        assert_eq!(listed(&doc, large), [json!(["Router Edge 1", 12, 2.5])]);
        assert_eq!(doc.undo_depth(), depth + 1);
        command(&mut doc, json!({"cmd": "undo"}));
        assert_eq!(listed(&doc, first), before);
        assert!(listed(&doc, large).is_empty(), "{changes}");
    }

    // A machine without such a bit: refused, nothing changed.
    let none = refused(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "setup": bare,
               "changes": {"depths": {"step_down": 2.5}}}),
    );
    assert!(none.contains("has no router bit like the one"), "{none}");
    assert_eq!(listed(&doc, first), before);

    // Its own setup named: the tool it has stays, here a bit chosen by hand.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": {"tool": 4}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "setup": first,
               "changes": {"depths": {"step_down": 2.5}}}),
    );
    assert_eq!(listed(&doc, first), [json!(["Router Edge 1", 4, 2.5])]);
}
