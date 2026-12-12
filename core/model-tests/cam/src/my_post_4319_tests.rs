// SPDX-License-Identifier: MIT
//! A milling post of the user's own without a first move up and with the
//! length offset's height kept to the first entry (mitcad#4319, follow-up
//! of mitcad#4261, GitHub mitcad/Mitcad#1480) through the JSON api on the
//! mock kernel: a metric router with a changer, its Mach3 post saved as a
//! post of its own with the first move up disabled and the first tool's
//! length offset at a clearance of 50.8 mm; the program writes the tool
//! change, the length offset at the clearance, the move across and the
//! descent to the operation's entry height in this order with no move in Z
//! before them; both choices survive a reopened design, which writes the
//! same program.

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

/// A metric router whose controller changes the tools, with a 6 mm flat
/// end mill (1) and a 5 mm drill (2).
fn router(controller: &str) -> Value {
    json!({
        "id": "router",
        "machine": {
            "name": "Router with a changer",
            "controller": controller,
            "travel": {"min": [0, 0, -120], "max": [1200, 2400, 0]},
            "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                        "nose_diameter": 50, "nose_length": 80},
            "max_feed": 5000,
            "rapid_feed": 6000,
            "tool_changer": {"kind": "controller"}
        },
        "tools": {"tools": [
            {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
             "flute_length": 18, "length": 25,
             "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}},
            {"number": 2, "name": "5 mm drill", "shape": {"kind": "drill", "point_angle": 118},
             "diameter": 5, "flute_length": 15, "length": 25,
             "cutting": {"spindle_rpm": 10000, "feed": 400, "plunge_feed": 200}}
        ]}
    })
}

/// A 40 x 30 block 10 high on the router: an outside contour and a hole.
fn milled() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": router("mach3")}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 1}}}),
    );
    for operation in [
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

fn text(doc: &Document<MockKernel>) -> String {
    let posted = query(doc, json!({"query": "cam_post", "setup": 1}));
    posted["text"].as_str().unwrap().to_owned()
}

/// Whether a program line moves the machine.
fn moves(line: &str) -> bool {
    ["G0", "G1", "G2", "G3", "G28", "G30", "G53"]
        .iter()
        .any(|g| line.split_whitespace().any(|w| w == *g))
}

#[test]
fn a_post_without_a_first_move_up_keeps_the_clearance_to_the_first_entry_and_after_reopening() {
    let mut doc = milled();
    // As it is copied: up to machine zero before the first change.
    let template = query(
        &doc,
        json!({"query": "cam_my_post_template", "dialect": "mach3", "name": "Shop router"}),
    );
    let id = template["id"].as_str().unwrap().to_owned();
    let mut post = template["post"].clone();
    let milling = post["milling"].as_object_mut().unwrap();
    assert!(milling.get("first_retract_disabled").is_none());
    assert!(milling.get("offset_clearance").is_none());
    // The reported start: no first move up; the changer's T M06, then the
    // length offset at a clearance of 50.8 mm.
    milling.remove("first_retract");
    milling.insert("first_retract_disabled".into(), json!(true));
    milling.insert("tool_change".into(), json!(["T{tool} M06"]));
    milling.insert("length_offset".into(), json!(["G43 H{tool} Z{clearance}"]));
    milling.insert("offset_clearance".into(), json!(50.8));
    let put = command(
        &mut doc,
        json!({"cmd": "cam_my_post_put", "id": id, "post": post}),
    );
    let controller = put["controller"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": router(&controller)}),
    );
    let written = text(&doc);
    let lines: Vec<&str> = written.lines().collect();
    let at = |line: &str| {
        lines
            .iter()
            .position(|l| *l == line)
            .unwrap_or_else(|| panic!("no {line}: {written}"))
    };
    // Nothing moves between the header's work offset and the change.
    let (header_end, change, offset) = (at("G54"), at("T1 M06"), at("G43 H1 Z50.8"));
    assert!(header_end < change && change < offset, "{written}");
    assert!(
        !lines[..change].iter().any(|l| moves(l)),
        "a move before the first tool change: {written}"
    );
    // Across at the clearance first, then down to the entry height.
    let across = offset + lines[offset..].iter().position(|l| moves(l)).unwrap();
    assert!(lines[across].starts_with("G0 X"), "{written}");
    assert!(!lines[across].contains('Z'), "{written}");
    let down = lines[across + 1];
    let entry: f64 = down
        .strip_prefix("G0 Z")
        .unwrap_or_else(|| panic!("no descent after the move across: {written}"))
        .parse()
        .unwrap();
    assert!(entry < 50.8, "{written}");
    // The tool change by the second tool goes up to the safe height after
    // its length offset, as before.
    let second = at("G43 H2 Z50.8");
    assert!(lines[second + 1].starts_with("G0 Z"), "{written}");
    // Saved and reopened: both choices kept, the same program.
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let stored = file["cam"]["posts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == json!(id))
        .unwrap();
    assert_eq!(
        stored["post"]["milling"]["first_retract_disabled"],
        json!(true)
    );
    assert_eq!(stored["post"]["milling"]["offset_clearance"], json!(50.8));
    assert!(stored["post"]["milling"].get("first_retract").is_none());
    let mut reopened = Document::from_json(&file.to_string(), MockKernel::default())
        .unwrap_or_else(|e| panic!("the design does not open: {e}"));
    reopened.recompute();
    let again = query(
        &reopened,
        json!({"query": "cam_my_post_template", "dialect": controller}),
    );
    assert_eq!(
        again["post"]["milling"]["first_retract_disabled"],
        json!(true)
    );
    assert_eq!(again["post"]["milling"]["offset_clearance"], json!(50.8));
    assert_eq!(text(&reopened), written);
}
