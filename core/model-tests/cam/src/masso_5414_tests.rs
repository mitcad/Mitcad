// SPDX-License-Identifier: MIT
//! A milling machine on the MASSO G3 controller (mitcad#5414) on the mock
//! kernel: the controller is offered with the other milling dialects, a
//! simple setup (an outside contour and a hole with a second tool) posts
//! as a `.nc` file of MASSO's codes in millimetres or inches and in
//! another work offset, and Save as My Post copies it.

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

/// A 40 x 30 block 10 high, a router on MASSO G3 with its own tool
/// changer, a 6 mm flat end mill (1) and a 5 mm drill (2), and a setup
/// with an outside contour of the block and a hole at (20, 15).
fn on_masso() -> Document<MockKernel> {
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
        json!({"cmd": "cam_machine_put", "machine": {
            "id": "router",
            "machine": {
                "name": "Router",
                "controller": "masso",
                "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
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
        }}),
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

#[test]
fn masso_g3_is_a_milling_controller_of_its_own() {
    let doc = on_masso();
    let dialects = query(&doc, json!({"query": "cam_dialects"}));
    assert!(
        dialects["dialects"]
            .as_array()
            .unwrap()
            .contains(&json!({"id": "masso", "label": "MASSO G3", "extension": "nc"})),
        "{dialects}"
    );
}

#[test]
fn a_simple_setup_posts_masso_codes() {
    let mut doc = on_masso();
    let post = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert_eq!(post["dialect"], json!("masso"));
    assert_eq!(post["label"], json!("MASSO G3"));
    assert_eq!(post["extension"], json!("nc"));
    let text = post["text"].as_str().unwrap();
    assert!(
        text.starts_with("(WARNING: MitCad CAM is highly experimental.)\n"),
        "{text}"
    );
    assert!(text.contains("\nG90 G94 G17\nG21\nG54\n"), "{text}");
    // T M6 with no length offset, the spin-up dwell in milliseconds, the
    // spindle stopped before the second change.
    assert!(text.contains("\nT1 M6\n"), "{text}");
    assert!(text.contains("\nS18000 M3\nG4 P2000\n"), "{text}");
    assert!(text.contains("\nM5\nT2 M6\n"), "{text}");
    assert!(text.ends_with("\nM30\n"), "{text}");
    for code in ["G43", "G49", "G4 P2\n", "M6 T"] {
        assert!(!text.contains(code), "{code}: {text}");
    }

    let inches = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "units": "inches"}),
    );
    let text = inches["text"].as_str().unwrap();
    assert!(text.contains("\nG90 G94 G17\nG20\nG54\n"), "{text}");
    assert!(text.contains("\nS18000 M3\nG4 P2000\n"), "{text}");

    // Another work offset.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"work_offset": 2}}),
    );
    let post = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let text = post["text"].as_str().unwrap();
    assert!(text.contains("\nG90 G94 G17\nG21\nG55\n"), "{text}");
}

#[test]
fn save_as_my_post_copies_masso_g3() {
    let doc = on_masso();
    let template = query(
        &doc,
        json!({"query": "cam_my_post_template", "dialect": "masso"}),
    );
    // The copy is a controller of its own, `my:<id>`, not the dialect it
    // was copied from.
    let id = template["id"].as_str().unwrap();
    assert!(!id.is_empty(), "{template}");
    assert_eq!(
        template["controller"],
        json!(format!("my:{id}")),
        "{template}"
    );
    assert_eq!(template["lathe"], json!(false), "{template}");
    let milling = &template["post"]["milling"];
    assert_eq!(milling["dwell"], json!("G4 P{milliseconds}"), "{template}");
    assert_eq!(milling["tool_numbers"], json!([1, 100]), "{template}");
    assert_eq!(milling["length_offset"], json!([]), "{template}");
}
