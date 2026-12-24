// SPDX-License-Identifier: MIT
//! H2b tapping and the H3 "drilled first?" check in the model: a tap taps
//! (Auto and no cycle alike), at the speed times the pitch, the spindle
//! the tap's way; rigid on LinuxCNC as `G33.1`, a floating holder as
//! `G84` / `G74`; refused where the earlier operations drilled no hole for
//! it, or where the controller can't tap.

use super::*;

/// The block's machine with a slow spindle and an M6 x 1 tap (tool 3,
/// tap drill 5 mm: tool 2).
fn tapping_machine(controller: &str) -> Value {
    let mut m = router();
    m["machine"]["controller"] = json!(controller);
    m["machine"]["spindle"]["min_rpm"] = json!(100);
    m["tools"]["tools"].as_array_mut().unwrap().push(json!(
        {"number": 3, "shape": {"kind": "tap", "pitch": 1}, "diameter": 6,
         "flute_length": 15, "length": 30,
         "cutting": {"spindle_rpm": 300, "feed": 300, "plunge_feed": 300}}));
    m
}

/// [`machined`] on `controller`, the hole at (20, 15) drilled through
/// (tool 2, to Z-11) and then tapped 8 deep with `kind` (tool 3).
fn tapped(controller: &str, kind: Value) -> Document<MockKernel> {
    let mut doc = machined();
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": tapping_machine(controller)}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation":
               {"kind": kind, "tool": 3,
                "inputs": [{"kind": "point", "at": {"point": [20, 15, 10]}}],
                "depths": {"bottom": -8}}}),
    );
    doc
}

fn post_text(doc: &Document<MockKernel>) -> Result<String, String> {
    let out = doc.query(&json!({"query": "cam_post", "setup": 1}).to_string());
    match out {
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
fn a_drilled_hole_is_tapped_rigid_with_g33_1_on_linuxcnc() {
    let doc = tapped("linuxcnc", json!({"type": "drill"}));
    let text = post_text(&doc).unwrap();
    // Above the hole at the retract height, then the synchronised move.
    let at = text
        .find("G33.1 Z-8 K1")
        .unwrap_or_else(|| panic!("{text}"));
    let before: Vec<&str> = text[..at].lines().rev().take(3).collect();
    assert!(before[0].starts_with("G0 X20 Y15 Z"), "{text}");
    assert!(text[..at].rfind("S300 M3").is_some(), "{text}");
    // Never fed out as plain moves.
    assert!(
        !text.contains("G1 X20 Y15 Z-8") && !text.contains("G1 Z-8"),
        "{text}"
    );
}

#[test]
fn auto_picks_tapping_for_a_tap() {
    let doc = tapped("linuxcnc", json!({"type": "drill", "cycle": "auto"}));
    assert!(post_text(&doc).unwrap().contains("G33.1 Z-8 K1"));
    let auto = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1,
               "changes": {"kind": {"type": "drill", "cycle": "auto"}, "tool": 3,
                           "inputs": [{"kind": "point", "at": {"point": [20, 15, 10]}}],
                           "depths": {"bottom": -8}}}),
    );
    assert_eq!(
        auto["values"]["drill_cycle"]["value"],
        json!("tapping"),
        "{auto}"
    );
}

#[test]
fn a_floating_holder_taps_with_g84_its_dwell_and_the_feed() {
    let doc = tapped(
        "linuxcnc",
        json!({"type": "drill", "cycle": "tapping", "rigid_tapping": false, "dwell": 0.2}),
    );
    let text = post_text(&doc).unwrap();
    // 300 rpm x 1 mm.
    assert!(
        text.contains("G84 X20 Y15 Z-8 R") && text.contains(" P0.2 F300"),
        "{text}"
    );
}

#[test]
fn a_left_hand_tap_turns_the_spindle_counter_clockwise() {
    let mut m = tapping_machine("linuxcnc");
    m["tools"]["tools"][2]["shape"]["left_hand"] = json!(true);
    let mut doc = tapped("linuxcnc", json!({"type": "drill"}));
    command(&mut doc, json!({"cmd": "cam_machine_put", "machine": m}));
    let text = post_text(&doc).unwrap();
    assert!(
        text.contains("S300 M4") && text.contains("G33.1 Z-8 K1"),
        "{text}"
    );
}

#[test]
fn an_undrilled_hole_is_refused_with_where_and_what_to_drill() {
    let mut doc = tapped("linuxcnc", json!({"type": "drill"}));
    // The drilling suppressed: nothing drilled there.
    let drill = op_id(&doc, 2);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": drill, "changes": {"suppressed": true}}),
    );
    let e = post_text(&doc).unwrap_err();
    assert!(e.contains("undrilled material at X20 Y15"), "{e}");
    assert!(e.contains("Drill Ø5 below Z-8 first"), "{e}");
}

#[test]
fn already_drilled_overrides_the_drilled_first_check() {
    let mut doc = tapped("linuxcnc", json!({"type": "drill"}));
    let drill = op_id(&doc, 2);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": drill, "changes": {"suppressed": true}}),
    );
    assert!(post_text(&doc).is_err());
    let tap = op_id(&doc, 3);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": tap,
               "changes": {"kind": {"type": "drill", "already_drilled": true}}}),
    );
    let text = post_text(&doc).unwrap();
    assert!(text.contains("G33.1 Z-8 K1"), "{text}");
}

#[test]
fn a_hole_drilled_too_shallow_is_refused_once_the_drill_changes() {
    let mut doc = tapped("linuxcnc", json!({"type": "drill"}));
    assert!(post_text(&doc).is_ok());
    // The tapping's result was up to date; the drilling made shallower
    // makes it out of date and refused.
    let drill = op_id(&doc, 2);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": drill, "changes": {"depths": {"bottom": -5}}}),
    );
    let e = post_text(&doc).unwrap_err();
    assert!(e.contains("undrilled material"), "{e}");
}

#[test]
fn a_tap_only_taps_and_tapping_needs_a_tap() {
    let doc = tapped("linuxcnc", json!({"type": "drill", "cycle": "peck"}));
    assert!(post_text(&doc).unwrap_err().contains("A tap only taps"));
    let mut doc = tapped("linuxcnc", json!({"type": "drill"}));
    let drill = op_id(&doc, 2);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": drill,
               "changes": {"kind": {"type": "drill", "cycle": "tapping"}}}),
    );
    assert!(
        post_text(&doc)
            .unwrap_err()
            .contains("Tapping cuts with a tap")
    );
}

#[test]
fn controllers_without_tapping_refuse_rather_than_write_moves() {
    let doc = tapped("grbl", json!({"type": "drill"}));
    let e = post_text(&doc).unwrap_err();
    assert!(e.contains("never written as plain"), "{e}");
}

/// Generate's notes of the tapping.
fn tap_notes(mut doc: Document<MockKernel>) -> String {
    let id = op_id(&doc, 3);
    let made = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let tapping = made["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == id)
        .unwrap();
    assert_eq!(tapping["state"], json!("up_to_date"), "{tapping}");
    tapping["notes"].to_string()
}

/// `G33.1 Z-8 K1` runs on past Z-8 until the spindle has turned back
/// (mitcad#6477): said where the tap ends inside the stock. A floating
/// holder's `G84` and a tap that goes out through the stock are not.
#[test]
fn a_rigid_tap_on_linuxcnc_says_that_it_runs_on() {
    let words = "G33.1 runs on past the tap's Bottom";
    let rigid = tap_notes(tapped("linuxcnc", json!({"type": "drill"})));
    assert!(rigid.contains(words), "{rigid}");
    let floating = json!({"type": "drill", "rigid_tapping": false});
    let floating = tap_notes(tapped("linuxcnc", floating));
    assert!(!floating.contains(words), "{floating}");
    let mut through = tapped("linuxcnc", json!({"type": "drill"}));
    // The hole first, its drill's point out of the stock too.
    for (tool, bottom) in [(2, -14), (3, -11)] {
        let id = op_id(&through, tool);
        command(
            &mut through,
            json!({"cmd": "cam_operation_edit", "operation": id, "changes": {"depths": {"bottom": bottom}}}),
        );
    }
    let through = tap_notes(through);
    assert!(!through.contains(words), "{through}");
}
