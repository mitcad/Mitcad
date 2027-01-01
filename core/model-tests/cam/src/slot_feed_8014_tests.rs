// SPDX-License-Identifier: MIT
//! Slot Feedrate and Feed Reduction (mitcad#8014) through the commands: a
//! slot through the setup's stock slowed in the toolpath, the program and
//! the time; refused values; nothing changed without it.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

use crate::finishing_passes_tests::{block, command, query};

fn generate(doc: &mut Document<MockKernel>) -> (Value, String, f64) {
    let made = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let state = &made["setups"][0]["operations"][0];
    assert_eq!(state["state"], json!("up_to_date"), "{state}");
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let path = paths["operations"][0]["toolpath"].clone();
    let program = query(doc, json!({"query": "cam_post", "setup": 1}));
    let text = program["text"].as_str().unwrap().to_owned();
    let minutes = path["moves"]
        .as_array()
        .unwrap()
        .windows(2)
        .filter_map(|w| {
            let end = |k: usize, i: usize| w[k]["to"][i].as_f64().unwrap();
            let long = (0..3).map(|i| (end(1, i) - end(0, i)).powi(2)).sum::<f64>();
            Some(long.sqrt() / w[1]["feed"].as_f64()?)
        })
        .sum();
    (path, text, minutes)
}

#[test]
fn a_slot_feedrate_reaches_the_toolpath_and_the_program_and_leaves_without_a_trace() {
    let mut doc = block();
    // The rectangle on the block, the tool on its line, two depths.
    let region = crate::finishing_passes_tests::outside(json!({}))["inputs"].clone();
    let added = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "contour", "side": "on"}, "tool": 1, "inputs": region,
            "depths": {"bottom": -2, "step_down": 1}}}),
    );
    let id = added["operation"].clone();
    let (plain, program, minutes) = generate(&mut doc);
    let saved = doc.to_json();
    let edit = |doc: &mut Document<MockKernel>, changes: Value| {
        doc.command(
            &json!({"cmd": "cam_operation_edit", "operation": id, "changes": changes}).to_string(),
        )
    };

    edit(&mut doc, json!({"slot_feedrate": "450 mm"})).unwrap();
    let state = query(&doc, json!({"query": "cam_operations", "setup": 1})).to_string();
    assert!(state.contains("out_of_date"), "{state}");
    let (slow, text, longer) = generate(&mut doc);
    let at = |feed: f64| {
        let moves = slow["moves"].as_array().unwrap();
        moves.iter().filter(|m| m["feed"] == json!(feed)).count()
    };
    assert!(at(450.0) >= 8 && at(300.0) >= 2, "{slow}");
    assert!(text.contains("F450"), "{text}");
    assert!(!program.contains("F450"));
    assert!(longer > minutes * 1.5, "{longer} {minutes}");

    // The other way takes the toolpath out of date; it is not kept without
    // the feed, nor when it is the usual one.
    edit(&mut doc, json!({"feed_reduction": "by_engagement"})).unwrap();
    let state = query(&doc, json!({"query": "cam_operations", "setup": 1})).to_string();
    assert!(state.contains("out_of_date"), "{state}");
    assert!(doc.to_json().contains("\"feed_reduction\""));
    edit(&mut doc, json!({"feed_reduction": "slots_only"})).unwrap();
    assert!(!doc.to_json().contains("\"feed_reduction\""));

    for bad in [json!(0), json!("-5 mm")] {
        assert!(edit(&mut doc, json!({"slot_feedrate": bad})).is_err());
    }
    let facing = json!({"kind": {"type": "facing"}, "tool": 1, "slot_feedrate": 450});
    let add = json!({"cmd": "cam_operation_add", "setup": 1, "operation": facing});
    assert!(doc.command(&add.to_string()).is_err());

    // Cleared: the path, the program, its fingerprint and the file of before.
    edit(
        &mut doc,
        json!({"slot_feedrate": null, "feed_reduction": "by_engagement"}),
    )
    .unwrap();
    let (path, text, _) = generate(&mut doc);
    assert_eq!(path, plain);
    assert_eq!(text, program);
    assert_eq!(doc.to_json(), saved);
}
