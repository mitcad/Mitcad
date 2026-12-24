// SPDX-License-Identifier: MIT
//! The milling tool kinds no operation cuts with yet (face mills,
//! slot mills, probes...) sit in a machine's library and are put with
//! `cam_tool_put`, but an operation given one is refused in words; a spot
//! drill drills. On the mock kernel's box (40 x 30 x 10).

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

/// A router with a 6 mm flat end mill (1), a 10 mm spot drill (2), an M10
/// tap (3), a 50 mm face mill (4) and a probe (5).
fn router() -> Value {
    json!({
        "id": "router",
        "machine": {
            "name": "Bench router",
            "controller": "grbl",
            "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
            "spindle": {"min_rpm": 100, "max_rpm": 24000, "spin_up_seconds": 2,
                        "nose_diameter": 50, "nose_length": 80},
            "max_feed": 5000,
            "rapid_feed": 6000,
            "tool_changer": {"kind": "manual"}
        },
        "tools": {"tools": [
            {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
             "flute_length": 25, "length": 30,
             "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}},
            {"number": 2, "name": "", "shape": {"kind": "spot_drill", "point_angle": 90}, "diameter": 10,
             "flute_length": 10, "length": 40,
             "cutting": {"spindle_rpm": 3000, "feed": 300, "plunge_feed": 100}},
            {"number": 3, "name": "", "shape": {"kind": "tap", "pitch": 1.5, "tap_drill": 8.5},
             "diameter": 10, "flute_length": 20, "length": 50, "tool_material": "hss",
             "cutting": {"spindle_rpm": 300, "feed": 450, "plunge_feed": 450}},
            {"number": 4, "name": "", "shape": {"kind": "face_mill", "corner_radius": 0.8},
             "diameter": 50, "flute_length": 6, "length": 40, "tool_material": "insert",
             "cutting": {"spindle_rpm": 2000, "feed": 800, "plunge_feed": 200}},
            {"number": 5, "name": "", "shape": {"kind": "probe"}, "diameter": 4,
             "flute_length": 30, "length": 50,
             "cutting": {"spindle_rpm": 0, "feed": 300, "plunge_feed": 100}}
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
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {}},
        ]),
    );
    doc
}

/// The last operation's toolpath error, if any.
fn drill_with(doc: &mut Document<MockKernel>, tool: u32) -> Option<String> {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "drill"}, "tool": tool, "depths": {"bottom": -2},
            "inputs": [{"kind": "point", "at": {"point": [20, 15, 10]}}]}}),
    );
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let last = paths["operations"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    last.get("error").and_then(Value::as_str).map(str::to_owned)
}

#[test]
fn a_spot_drill_drills_and_the_others_are_refused_in_words() {
    let mut doc = part();
    assert_eq!(drill_with(&mut doc, 2), None);
    // A drilling taps with a tap (H2b), here refused as the hole is not
    // drilled for it (H3): the spot drill's 2 mm deep point only.
    let tap = drill_with(&mut doc, 3).expect("an undrilled tapping is refused");
    assert!(
        tap.contains("Tool 3 would cut into undrilled material"),
        "{tap}"
    );
    let face = drill_with(&mut doc, 4).expect("a face mill is refused");
    assert!(face.contains("Tool 4 is a face mill"), "{face}");
    let probe = drill_with(&mut doc, 5).expect("a probe is refused");
    assert!(
        probe.contains("Tool 5 is a probe, which never cuts."),
        "{probe}"
    );
}

#[test]
fn the_new_kinds_are_kept_in_the_library() {
    let mut doc = part();
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
            "number": 6, "shape": {"kind": "slot_mill", "corner_radius": 0.2},
            "diameter": "20 mm", "flute_length": 6, "length": 45,
            "neck": {"diameter": 8, "length": 15}, "tool_material": "carbide",
            "catalog": {"vendor": "Shop", "part_number": "TS-20x6"}}}),
    );
    let machines = query(&doc, json!({"query": "cam_machines"}));
    let text = machines.to_string();
    assert!(text.contains("\"slot_mill\""), "{text}");
    assert!(text.contains("TS-20x6"), "{text}");
    assert!(text.contains("\"neck\""), "{text}");
}
