// SPDX-License-Identifier: MIT
//! H2c reaming and boring in the model: Auto picks Reaming for a reamer
//! and Boring for a boring head; LinuxCNC writes G85 and G89, never G86
//! (user 2026-12-15); a reamer or a boring head is not checked for a
//! drilled hole (user 2026-12-15); elsewhere they are refused.

use super::*;

/// The block's machine on LinuxCNC with a 5 mm reamer (tool 4) and a
/// boring head set to 5 mm, 4 to 20 (tool 5); tool 2, the 5 mm drill,
/// drills the hole at (20, 15) through.
fn boring_doc(kind: Value, tool: u32) -> Document<MockKernel> {
    let mut m = router();
    m["machine"]["controller"] = json!("linuxcnc");
    m["machine"]["spindle"]["min_rpm"] = json!(100);
    let tools = m["tools"]["tools"].as_array_mut().unwrap();
    tools.push(json!(
        {"number": 4, "shape": {"kind": "reamer"}, "diameter": 5,
         "flute_length": 15, "length": 30,
         "cutting": {"spindle_rpm": 400, "feed": 100, "plunge_feed": 100}}));
    tools.push(json!(
        {"number": 5, "shape": {"kind": "boring_head", "min_diameter": 4, "max_diameter": 20},
         "diameter": 5, "flute_length": 15, "length": 30,
         "cutting": {"spindle_rpm": 400, "feed": 60, "plunge_feed": 60}}));
    let mut doc = machined();
    command(&mut doc, json!({"cmd": "cam_machine_put", "machine": m}));
    // Canned cycles on, as a LinuxCNC user would have them.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"post": {"canned_cycles": true}}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation":
               {"kind": kind, "tool": tool,
                "inputs": [{"kind": "point", "at": {"point": [20, 15, 10]}}],
                "depths": {"bottom": -8}}}),
    );
    doc
}

fn post_text(doc: &Document<MockKernel>) -> Result<String, String> {
    match doc.query(&json!({"query": "cam_post", "setup": 1}).to_string()) {
        Ok(v) => {
            let v: Value = serde_json::from_str(&v).unwrap();
            v["text"]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| v.to_string())
        }
        Err(e) => Err(format!("{e:?}")),
    }
}

fn op_id(doc: &Document<MockKernel>, tool: u64) -> Value {
    operations(doc)
        .iter()
        .find(|o| o["tool"] == json!(tool))
        .map(|o| o["id"].clone())
        .unwrap()
}

#[test]
fn a_reamer_reams_with_g85_after_the_drill() {
    let doc = boring_doc(json!({"type": "drill", "cycle": "auto"}), 4);
    let text = post_text(&doc).unwrap();
    assert!(
        text.contains("G98 G85 X20 Y15 Z-8 R") && text.contains(" F100"),
        "{text}"
    );
    let auto = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1,
               "changes": {"kind": {"type": "drill", "cycle": "auto"}, "tool": 4,
                           "inputs": [{"kind": "point", "at": {"point": [20, 15, 10]}}],
                           "depths": {"bottom": -8}}}),
    );
    assert_eq!(
        auto["values"]["drill_cycle"]["value"],
        json!("reaming"),
        "{auto}"
    );
}

#[test]
fn a_boring_head_bores_with_g89_never_g86() {
    let doc = boring_doc(json!({"type": "drill", "cycle": "boring", "dwell": 0.5}), 5);
    let text = post_text(&doc).unwrap();
    assert!(
        text.contains("G89 X20 Y15 Z-8 R") && text.contains(" P0.5 F60"),
        "{text}"
    );
    // Boring without a dwell is G85.
    let doc = boring_doc(json!({"type": "drill"}), 5);
    assert!(post_text(&doc).unwrap().contains("G85 X20 Y15 Z-8"));
    // Stop Boring: never G86 (user 2026-12-15), its moves.
    let mut doc = boring_doc(json!({"type": "drill", "cycle": "stop_boring"}), 5);
    let text = post_text(&doc).unwrap();
    assert!(!text.contains("G86"), "{text}");
    assert!(text.contains("Z-8"), "{text}");
    // Nothing stops the spindle before the rapid out (`G1 Z-8`, `G0 Z1`), so
    // the operation says that it turns (mitcad#6477).
    let bored = &text[text.rfind("Z-8").unwrap()..];
    let out = bored.find("\nG0 Z").unwrap_or_else(|| panic!("{text}"));
    assert!(!bored[..out].contains("M5"), "{text}");
    let made = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let last = made["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .last()
        .unwrap();
    assert!(
        last["notes"]
            .to_string()
            .contains("at the rapid with the spindle turning"),
        "{last}"
    );
}

#[test]
fn a_reamer_is_not_checked_for_a_drilled_hole() {
    // No drilled-first check for a reamer or a boring head (user
    // 2026-12-15: "don't check this stuff it's going too far").
    let mut doc = boring_doc(json!({"type": "drill", "cycle": "reaming"}), 4);
    let drill = op_id(&doc, 2);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": drill, "changes": {"suppressed": true}}),
    );
    assert!(post_text(&doc).unwrap().contains("G85 X20 Y15 Z-8"));
}

#[test]
fn a_drill_reams_without_the_check_and_moves_elsewhere_come_out_at_the_feed() {
    // Reaming with the drill itself (any tool may): no drilled-first check.
    let doc = boring_doc(json!({"type": "drill", "cycle": "reaming"}), 2);
    assert!(post_text(&doc).unwrap().contains("G85 X20 Y15 Z-8"));
    // grbl: the moves, out at the feed.
    let mut doc = boring_doc(json!({"type": "drill", "cycle": "reaming"}), 4);
    let mut m = router();
    m["machine"]["spindle"]["min_rpm"] = json!(100);
    m["tools"]["tools"].as_array_mut().unwrap().push(
        json!({"number": 4, "shape": {"kind": "reamer"}, "diameter": 5,
                     "flute_length": 15, "length": 30,
                     "cutting": {"spindle_rpm": 400, "feed": 100, "plunge_feed": 100}}),
    );
    command(&mut doc, json!({"cmd": "cam_machine_put", "machine": m}));
    let text = post_text(&doc).unwrap();
    assert!(!text.contains("G85"), "{text}");
    assert!(text.contains("G1 Z-8 F100\nG1 Z"), "{text}");
}

#[test]
fn a_reamer_is_refused_outside_a_drilling() {
    let mut doc = machined();
    let mut m = router();
    m["tools"]["tools"].as_array_mut().unwrap().push(json!(
        {"number": 4, "shape": {"kind": "reamer"}, "diameter": 5, "flute_length": 15, "length": 30,
         "cutting": {"spindle_rpm": 400, "feed": 100, "plunge_feed": 100}}));
    command(&mut doc, json!({"cmd": "cam_machine_put", "machine": m}));
    let pocket = operations(&doc)
        .iter()
        .find(|o| o["kind"]["type"] == json!("pocket"))
        .map(|o| o["id"].clone())
        .unwrap();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": pocket, "changes": {"tool": 4}}),
    );
    let e = post_text(&doc).unwrap_err();
    assert!(
        e.contains("Tool 4 is a reamer: only a drilling reams with it"),
        "{e}"
    );
}
