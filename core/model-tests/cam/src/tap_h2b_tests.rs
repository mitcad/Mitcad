// SPDX-License-Identifier: MIT
//! H2b tapping and the H3 "drilled first?" check in the model: a tap taps
//! (Auto and no cycle alike), at the speed times the pitch, the spindle
//! the tap's way; rigid on LinuxCNC as `G33.1`, a floating holder as
//! `G84` / `G74`; refused where the earlier operations drilled no hole for
//! it, or where the controller can't tap.

use super::*;
use mitcad_model::notice::{FeatureError, NoticePlace};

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
    // The person reads the heights with their unit and no coordinates; the
    // hole is the refusal's place, where the stock stands (mitcad#6648).
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let tap = op_id(&doc, 3);
    let refused = paths["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == tap)
        .unwrap()["error"]
        .as_str()
        .unwrap()
        .to_owned();
    let refused = FeatureError::from_text(&refused);
    let stands: f64 = refused
        .message
        .strip_prefix("Tool 3 would cut into undrilled material: the stock there is at Z")
        .and_then(|rest| {
            rest.strip_suffix(
                " mm, it goes to Z-8 mm. Drill Ø5 below Z-8 mm first, in an earlier operation of this setup.",
            )
        })
        .and_then(|z| z.parse().ok())
        .unwrap_or_else(|| panic!("{refused:?}"));
    // The work zero is 11 up in the design.
    let [NoticePlace::Point { at }] = refused.places.as_slice() else {
        panic!("{:?}", refused.places);
    };
    assert!(
        (at[0] - 20.0).abs() < 1e-6
            && (at[1] - 15.0).abs() < 1e-6
            && (at[2] - (11.0 + stands)).abs() < 2e-3,
        "{refused:?}"
    );
}

/// A drill shorter in its flutes than the hole: told in the same words for
/// agents, with a unit after the height for the person (mitcad#6648).
#[test]
fn a_hole_deeper_than_the_flutes_is_told_with_its_height() {
    let mut doc = tapped("linuxcnc", json!({"type": "drill"}));
    let mut m = tapping_machine("linuxcnc");
    m["tools"]["tools"][1]["flute_length"] = json!(3);
    command(&mut doc, json!({"cmd": "cam_machine_put", "machine": m}));
    let id = op_id(&doc, 2);
    let made = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let drilling = made["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == id)
        .unwrap()
        .clone();
    assert_eq!(drilling["state"], json!("up_to_date"), "{drilling}");
    let told: Vec<FeatureError> = drilling["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| FeatureError::from_text(n.as_str().unwrap()))
        .filter(|n| n.message.starts_with("The holes go "))
        .collect();
    let [note] = told.as_slice() else {
        panic!("{drilling}");
    };
    assert!(
        note.message.contains(" mm, past the tool's 3 mm flutes: "),
        "{note:?}"
    );
    assert_eq!(
        note.agent_text(),
        note.message
            .replace(" mm, past the tool's", ", past the tool's")
    );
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

/// A rigid tap starts three pitches above the hole by itself, as on a
/// lathe: its feed is in step with the spindle before it cuts. A typed
/// Retract Height nearer than that is told of; a floating holder gives.
#[test]
fn a_rigid_tap_starts_three_pitches_above_the_hole() {
    let edited = |kind: Value, changes: Value| {
        let mut doc = tapped("linuxcnc", kind);
        let tap = op_id(&doc, 3);
        command(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": tap, "changes": changes}),
        );
        doc
    };
    let auto = |doc: &Document<MockKernel>| {
        let auto = query(
            doc,
            json!({"query": "cam_operation_auto", "setup": 1, "operation": op_id(doc, 3)}),
        );
        auto["values"]["retract"]["value"].as_f64().unwrap()
    };
    let rigid = json!({"type": "drill"});
    // (An edit's depths replace them all: the Bottom with them.)
    let top = json!({"depths": {"top": 0, "bottom": -8}});
    let doc = edited(rigid.clone(), top.clone());
    let text = post_text(&doc).unwrap();
    assert!(text.contains("Z3\nG33.1 Z-8 K1"), "{text}");
    assert_eq!(auto(&doc), 3.0);
    let told = tap_notes(doc);
    assert!(!told.contains("The tap starts"), "{told}");

    // Auto Top, where the facing left the stock: three pitches over that.
    let doc = tapped("linuxcnc", rigid.clone());
    let text = post_text(&doc).unwrap();
    let told = tap_notes(doc);
    let (_, from) = told
        .split_once("Starts at Z")
        .unwrap_or_else(|| panic!("{told}"));
    let from: f64 = from.split_once(" mm,").unwrap().0.parse().unwrap();
    let start = format!("Z{}\nG33.1 Z-8 K1", from + 3.0);
    assert!(text.contains(&start), "{start}: {text}");

    let near = json!({"depths": {"top": 0, "bottom": -8}, "heights": {"retract": 2}});
    let doc = edited(rigid, near);
    assert!(post_text(&doc).unwrap().contains("Z2\nG33.1 Z-8 K1"));
    let told = tap_notes(doc);
    assert!(
        told.contains("The tap starts 2 mm above the hole"),
        "{told}"
    );

    let floating = json!({"type": "drill", "rigid_tapping": false});
    assert_eq!(auto(&edited(floating, top)), 2.0);
}
