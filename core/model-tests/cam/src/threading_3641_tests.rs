// SPDX-License-Identifier: MIT
//! Insert Tip Radius on Turn Threading and the partial-profile depth
//! without a standard (mitcad#3641, GitHub mitcad/Mitcad#1253), through the
//! JSON api on the mock kernel: a block 40 x 30 x 10 turned about Z (a part
//! 40 mm across, from Z 0 to -10). The reported 1/2-13 UNC case with a
//! full-profile tool and a 0.05 mm tip, with and without the standard; the
//! operation's tip in place of the tool's, kept, cleared and reopened; 60
//! and 55-degree inserts outside and in a bore and another angle refused;
//! a sharp tip and a tip below zero; the panel's pitch-only query agreeing
//! with Generate; and an operation saved before keeping its program byte
//! for byte until it takes up the correction.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// 1/2-13 UNC: its pitch, its major diameter.
const UNC_PITCH: f64 = 25.4 / 13.0;
const UNC_MAJOR: f64 = 12.7;

const NEGATIVE_TIP: &str = "The Insert Tip Radius must be zero or more.";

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

fn query_refused(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3
}

/// The block on a Fanuc lathe with threading tools: a partial-profile
/// 60-degree insert (1, tip 0.05), a partial-profile 55-degree one (2, tip
/// 0.1), an inside partial-profile 60-degree one (3, tip 0.05), the
/// reporter's full-profile 60-degree T4 (4) and a partial-profile
/// 29-degree one (5, tip 0.1); cycles on.
fn threaded() -> Document<MockKernel> {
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
            "id": "lathe",
            "machine": {
                "name": "Lathe", "controller": "fanuc_turning",
                "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
                "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
                "max_feed": 5000, "rapid_feed": 20000,
                "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50}
            },
            "tools": {"tools": [
                {"number": 1, "name": "Partial", "shape": {"kind": "threading", "angle": 60, "tip_radius": 0.05},
                 "diameter": 16, "flute_length": 3, "length": 30},
                {"number": 2, "name": "Whitworth", "shape": {"kind": "threading", "angle": 55, "tip_radius": 0.1},
                 "diameter": 16, "flute_length": 3, "length": 30},
                {"number": 3, "name": "Inside", "shape": {"kind": "threading", "angle": 60, "tip_radius": 0.05,
                 "inside": true},
                 "diameter": 16, "flute_length": 3, "length": 30},
                {"number": 4, "name": "Full", "shape": {"kind": "threading", "angle": 60},
                 "diameter": 16, "flute_length": 3, "length": 30},
                {"number": 5, "name": "Acme", "shape": {"kind": "threading", "angle": 29, "tip_radius": 0.1},
                 "diameter": 16, "flute_length": 3, "length": 30}
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {
            "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5},
            "post": {"canned_cycles": true}
        }}),
    );
    doc
}

/// Generates setup 1: its first operation's state and error.
fn generate(doc: &mut Document<MockKernel>) -> (String, Value) {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let op = &generated["setups"][0]["operations"][0];
    (
        op["state"].as_str().unwrap().to_owned(),
        op["error"].clone(),
    )
}

/// The block with one threading operation, generated up to date.
fn with_thread(operation: Value) -> Document<MockKernel> {
    let mut doc = threaded();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    );
    let (state, error) = generate(&mut doc);
    assert_eq!(state, "up_to_date", "{error}");
    doc
}

/// The 1/2-13 UNC outside thread (Z 5 to -8 on X1 12.7) with `extra`
/// kind fields, cut with `tool`.
fn unc(tool: u32, extra: Value) -> Value {
    let mut kind = json!({"type": "turn_thread", "pitch": UNC_PITCH, "diameter": UNC_MAJOR,
                          "z_start": 5, "z_end": -8});
    for (key, value) in extra.as_object().unwrap() {
        kind[key] = value.clone();
    }
    json!({"kind": kind, "tool": tool})
}

/// The threading passes: each from where it starts to where it ends (X a
/// radius, Z), in work coordinates.
fn passes(doc: &Document<MockKernel>) -> Vec<([f64; 2], [f64; 2])> {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let moves = paths["operations"][0]["toolpath"]["moves"]
        .as_array()
        .unwrap_or_else(|| panic!("{paths}"))
        .clone();
    let at = |m: &Value| [m["to"][0].as_f64().unwrap(), m["to"][2].as_f64().unwrap()];
    moves
        .iter()
        .enumerate()
        .filter(|(_, m)| m["kind"] == json!("line"))
        .map(|(i, m)| (at(&moves[i - 1]), at(m)))
        .collect()
}

/// How deep the deepest pass cuts below an outside crest (a radius).
fn deepest(doc: &Document<MockKernel>, crest: f64) -> f64 {
    passes(doc)
        .iter()
        .map(|(_, to)| crest - to[0])
        .fold(0.0, f64::max)
}

/// The diameter of the last, deepest pass of an outside thread.
fn final_diameter(doc: &Document<MockKernel>) -> f64 {
    2.0 * passes(doc)
        .iter()
        .map(|(_, to)| to[0])
        .fold(f64::INFINITY, f64::min)
}

fn kind(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0]["kind"].clone()
}

fn post(doc: &Document<MockKernel>) -> String {
    query(doc, json!({"query": "cam_post", "setup": 1}))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The 60-degree ISO correction of a tip `r` outside: 0.6134 P + H/6 - r.
fn iso_outside(pitch: f64, r: f64) -> f64 {
    0.6134 * pitch + 0.866025 * pitch / 6.0 - r
}

/// The reported case (GitHub mitcad/Mitcad#1253): 1/2-13 UNC with the
/// full-profile T4 is 1.1985 deep (last pass on 10.303); a 0.05 mm Insert
/// Tip Radius on the operation makes it 1.4305 (9.839), with the Unified
/// standard and without any standard alike; the panel's queries give the
/// depths Generate cuts.
#[test]
fn the_reported_unc_thread() {
    let unified = json!({"standard": "unified", "designation": "1/2-13 UNC"});
    for thread in [Some(unified), None] {
        let extra = |tip: Option<&str>| {
            let mut extra = json!({});
            if let Some(thread) = &thread {
                extra["thread"] = thread.clone();
            }
            if let Some(tip) = tip {
                extra["tip_radius"] = json!(tip);
            }
            extra
        };
        let full = with_thread(unc(4, extra(None)));
        assert!(near(deepest(&full, UNC_MAJOR / 2.0), 1.1985), "{thread:?}");
        assert!(near(final_diameter(&full), 10.303), "{thread:?}");
        let tipped = with_thread(unc(4, extra(Some("0.05 mm"))));
        assert!(
            near(deepest(&tipped, UNC_MAJOR / 2.0), 1.4305),
            "{thread:?}"
        );
        assert!(near(final_diameter(&tipped), 9.839), "{thread:?}");
        // The tool library is not changed: T4 stays full-profile.
        let machines = query(&tipped, json!({"query": "cam_machines"}));
        let t4 = machines["machines"][0]["tools"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["number"] == json!(4))
            .unwrap()
            .clone();
        assert!(t4["shape"].get("tip_radius").is_none(), "{t4}");
    }
    // The panel's numbers: with the standard (tool 4's angle, the typed
    // tip) and without one (the pitch alone), as Generate cut them.
    let doc = threaded();
    let designated = query(
        &doc,
        json!({"query": "cam_thread_standard", "standard": "unified", "designation": "1/2-13 UNC",
               "tool_angle": 60, "tip_radius": 0.05}),
    );
    assert!(
        near(designated["depth"].as_f64().unwrap(), 1.4305),
        "{designated}"
    );
    let typed = query(
        &doc,
        json!({"query": "cam_thread_standard", "pitch": UNC_PITCH, "tool_angle": 60, "tip_radius": 0.05}),
    );
    assert!(near(typed["depth"].as_f64().unwrap(), 1.4305), "{typed}");
    assert!(
        near(typed["full_depth"].as_f64().unwrap(), 1.1985),
        "{typed}"
    );
    assert!(typed.get("designation").is_none(), "{typed}");
    let full = query(
        &doc,
        json!({"query": "cam_thread_standard", "pitch": UNC_PITCH, "tool_angle": 60}),
    );
    assert!(near(full["depth"].as_f64().unwrap(), 1.1985), "{full}");
}

/// The operation's tip in place of the tool's: typed on a full-profile
/// tool it cuts as a partial-profile insert, kept as typed (an expression
/// too) and through a save; cleared, the tool's again, the correction kept
/// for a partial-profile tool and a change of tool followed; 0 a sharp tip.
#[test]
fn the_operations_tip_is_kept_and_cleared() {
    let mut doc = with_thread(unc(4, json!({"tip_radius": "0.05 mm"})));
    assert_eq!(kind(&doc)["tip_radius"], json!("0.05 mm"));
    assert_eq!(kind(&doc)["tip_corrected"], json!(true));
    // Through a save and a reopen.
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let saved_kind = &saved["cam"]["setups"][0]["operations"][0]["kind"];
    assert_eq!(saved_kind["tip_radius"], json!("0.05 mm"), "{saved_kind}");
    let mut reopened = Document::from_json(&saved.to_string(), MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(generate(&mut reopened).0, "up_to_date");
    assert!(near(deepest(&reopened, UNC_MAJOR / 2.0), 1.4305));

    // Cleared, with the partial-profile tool 1: its tip, still corrected
    // without a standard; the field left out of the file.
    let op = query(&doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0]["id"]
        .as_u64()
        .unwrap();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": op, "changes": unc(1, json!({}))}),
    );
    assert!(kind(&doc).get("tip_radius").is_none(), "{}", kind(&doc));
    assert_eq!(kind(&doc)["tip_corrected"], json!(true));
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert!(
        saved["cam"]["setups"][0]["operations"][0]["kind"]
            .get("tip_radius")
            .is_none()
    );
    assert_eq!(generate(&mut doc).0, "up_to_date");
    assert!(near(
        deepest(&doc, UNC_MAJOR / 2.0),
        iso_outside(UNC_PITCH, 0.05)
    ));
    // The full-profile tool 4 again: 0.6134 P as always.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": op, "changes": unc(4, json!({}))}),
    );
    assert_eq!(generate(&mut doc).0, "up_to_date");
    assert!(near(deepest(&doc, UNC_MAJOR / 2.0), 0.6134 * UNC_PITCH));

    // A sharp tip (0) is kept and cuts the deepest; an expression is kept
    // as written and follows its parameter.
    let sharp = with_thread(unc(4, json!({"tip_radius": "0 mm"})));
    assert_eq!(kind(&sharp)["tip_radius"], json!("0 mm"));
    assert!(near(
        deepest(&sharp, UNC_MAJOR / 2.0),
        iso_outside(UNC_PITCH, 0.0)
    ));
    let mut doc = threaded();
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "tip_r", "value": 0.05}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1,
               "operation": unc(4, json!({"tip_radius": "tip_r"}))}),
    );
    assert_eq!(generate(&mut doc).0, "up_to_date");
    assert_eq!(kind(&doc)["tip_radius"], json!("tip_r"));
    assert!(near(deepest(&doc, UNC_MAJOR / 2.0), 1.4305));
    // Taken below zero by its parameter: refused at Generate, in words.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "tip_r", "value": -0.1}),
    );
    let (state, error) = generate(&mut doc);
    assert_eq!(state, "failed");
    assert_eq!(error, json!(NEGATIVE_TIP));
}

/// Without a standard a partial-profile insert is corrected as an ISO
/// thread's at 60 degrees, outside and in a bore, and as a Whitworth
/// thread's at 55; another angle is refused until the depth is typed; a
/// full-profile insert keeps 0.6134 P; a tip below zero is refused even
/// with the depth typed; the pitch-only query agrees with Generate.
#[test]
fn the_depth_without_a_standard() {
    // 60 degrees outside: 0.7578 P - r.
    let outside = with_thread(
        json!({"kind": {"type": "turn_thread", "pitch": 1.5, "diameter": 20,
                        "z_start": 0, "z_end": -8}, "tool": 1}),
    );
    let depth = deepest(&outside, 10.0);
    assert!(near(depth, 0.7578 * 1.5 - 0.05), "{depth}");
    let asked = query(
        &outside,
        json!({"query": "cam_thread_standard", "pitch": 1.5, "tool_angle": 60, "tip_radius": 0.05}),
    );
    assert!(near(asked["depth"].as_f64().unwrap(), depth), "{asked}");
    assert!(near(asked["full_depth"].as_f64().unwrap(), 0.6134 * 1.5));

    // 60 degrees in a bore: 0.6495 P - r out from the bore.
    let bore = with_thread(
        json!({"kind": {"type": "turn_thread", "side": "inside", "pitch": 1.5,
                        "diameter": 18, "z_start": 0, "z_end": -8}, "tool": 3}),
    );
    let bore_depth = passes(&bore)
        .iter()
        .map(|(_, to)| to[0] - 9.0)
        .fold(0.0, f64::max);
    assert!(near(bore_depth, 0.6495 * 1.5 - 0.05), "{bore_depth}");
    let asked = query(
        &bore,
        json!({"query": "cam_thread_standard", "pitch": 1.5, "inside": true, "tool_angle": 60,
               "tip_radius": 0.05}),
    );
    assert!(
        near(asked["depth"].as_f64().unwrap(), bore_depth),
        "{asked}"
    );

    // 55 degrees: as the Whitworth thread G 1/2 chosen from the table.
    let pitch = 25.4 / 14.0;
    let typed = with_thread(
        json!({"kind": {"type": "turn_thread", "pitch": pitch, "diameter": 20.955,
                        "z_start": 2, "z_end": -8}, "tool": 2}),
    );
    let chosen = with_thread(
        json!({"kind": {"type": "turn_thread", "pitch": pitch, "diameter": 20.955,
                        "z_start": 2, "z_end": -8,
                        "thread": {"standard": "whitworth", "designation": "G 1/2"}},
               "tool": 2}),
    );
    let crest = 20.955 / 2.0;
    assert!(near(deepest(&typed, crest), deepest(&chosen, crest)));
    assert!(deepest(&typed, crest) > 0.640327 * pitch);

    // Another angle: refused in words with the depth left out, cut with
    // the depth typed; the query says why.
    let mut doc = threaded();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {
            "type": "turn_thread", "pitch": 2, "diameter": 20, "z_start": 0, "z_end": -8}, "tool": 5}}),
    );
    let (state, error) = generate(&mut doc);
    assert_eq!(state, "failed");
    assert_eq!(
        error,
        json!(
            "A partial-profile insert's depth is known for 60 and 55-degree inserts: \
             choose the thread's standard or give the thread's depth."
        )
    );
    let asked = query(
        &doc,
        json!({"query": "cam_thread_standard", "pitch": 2, "tool_angle": 29, "tip_radius": 0.1}),
    );
    assert!(asked.get("depth").is_none(), "{asked}");
    assert_eq!(asked["depth_problem"], error);
    let given = with_thread(
        json!({"kind": {"type": "turn_thread", "pitch": 2, "diameter": 20,
                        "z_start": 0, "z_end": -8, "depth": 1.1}, "tool": 5}),
    );
    assert!(near(deepest(&given, 10.0), 1.1));

    // A full-profile insert: 0.6134 P as always.
    let full = with_thread(
        json!({"kind": {"type": "turn_thread", "pitch": 1.5, "diameter": 20,
                        "z_start": 0, "z_end": -8}, "tool": 4}),
    );
    assert!(near(deepest(&full, 10.0), 0.6134 * 1.5));

    // Below zero: refused when it is set, even with the depth typed.
    let mut doc = threaded();
    let error = refused(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {
            "type": "turn_thread", "pitch": 1.5, "diameter": 20, "z_start": 0, "z_end": -8,
            "depth": 0.9, "tip_radius": -0.1}, "tool": 4}}),
    );
    assert!(error.contains(NEGATIVE_TIP), "{error}");
    // The query keeps the size and the taper and says why in its depth.
    let asked = query(
        &doc,
        json!({"query": "cam_thread_standard", "standard": "npt", "designation": "1/2-14 NPT",
               "tip_radius": -0.1}),
    );
    assert!(
        asked["diameter"].is_number() && asked["taper"].is_number(),
        "{asked}"
    );
    assert!(asked.get("depth").is_none(), "{asked}");
    assert_eq!(asked["depth_problem"], json!(NEGATIVE_TIP));
    // Without a designation the pitch is needed.
    assert!(
        query_refused(
            &doc,
            json!({"query": "cam_thread_standard", "tip_radius": 0.05})
        )
        .contains("Give the thread's pitch.")
    );
}

/// An operation saved before Insert Tip Radius (no `tip_corrected`),
/// without a standard, its depth left out and a partial-profile tool,
/// keeps the program it was posted with, byte for byte, through a reopen,
/// a Generate and an edit of another value; a full-profile one is the same
/// either way. Given an Insert Tip Radius (or `tip_corrected`) it takes up
/// the correction: Generate, the pitch-only query and the saved state then
/// agree, and clearing the radius keeps it.
#[test]
fn an_old_operation_keeps_its_program() {
    // The old program: the depth from the pitch, 0.6134 P, as 0.82 cut it.
    let plain = unc(1, json!({"depth": 0.6134 * UNC_PITCH}));
    let old_program = post(&with_thread(plain));

    // The operation as a file saved before has it.
    let new = with_thread(unc(1, json!({})));
    assert_eq!(kind(&new)["tip_corrected"], json!(true));
    let mut file: Value = serde_json::from_str(&new.to_json()).unwrap();
    file["cam"]["setups"][0]["operations"][0]["kind"]
        .as_object_mut()
        .unwrap()
        .remove("tip_corrected");
    let mut old = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    old.recompute();
    assert!(kind(&old).get("tip_corrected").is_none(), "{}", kind(&old));
    assert_eq!(generate(&mut old).0, "up_to_date");
    assert!(near(deepest(&old, UNC_MAJOR / 2.0), 0.6134 * UNC_PITCH));
    assert_eq!(post(&old), old_program);
    // `tip_corrected: false` given on a new operation is the same.
    let kept = with_thread(unc(1, json!({"tip_corrected": false})));
    assert_eq!(post(&kept), old_program);

    // Edited (its values as the panel sends them, without the field): the
    // same program, still not written.
    let op = query(&old, json!({"query": "cam_operations", "setup": 1}))["operations"][0]["id"]
        .as_u64()
        .unwrap();
    command(
        &mut old,
        json!({"cmd": "cam_operation_edit", "operation": op, "changes": unc(1, json!({}))}),
    );
    assert!(kind(&old).get("tip_corrected").is_none(), "{}", kind(&old));
    assert_eq!(generate(&mut old).0, "up_to_date");
    assert_eq!(post(&old), old_program);
    let resaved: Value = serde_json::from_str(&old.to_json()).unwrap();
    assert!(
        resaved["cam"]["setups"][0]["operations"][0]["kind"]
            .get("tip_corrected")
            .is_none()
    );

    // A full-profile tool: the same program whether it takes up the
    // correction or not.
    let full_new = with_thread(unc(4, json!({})));
    let full_old = with_thread(unc(4, json!({"tip_corrected": false})));
    assert_eq!(post(&full_new), post(&full_old));

    // The tool's tip typed as its Insert Tip Radius: the correction taken
    // up, the generation and the pitch-only query agreeing.
    command(
        &mut old,
        json!({"cmd": "cam_operation_edit", "operation": op,
               "changes": unc(1, json!({"tip_radius": "0.05 mm"}))}),
    );
    assert_eq!(kind(&old)["tip_corrected"], json!(true));
    assert_eq!(generate(&mut old).0, "up_to_date");
    let depth = deepest(&old, UNC_MAJOR / 2.0);
    assert!(near(depth, iso_outside(UNC_PITCH, 0.05)), "{depth}");
    assert_ne!(post(&old), old_program);
    let asked = query(
        &old,
        json!({"query": "cam_thread_standard", "pitch": UNC_PITCH, "tool_angle": 60, "tip_radius": 0.05}),
    );
    assert!(near(asked["depth"].as_f64().unwrap(), depth), "{asked}");
    // Cleared again: the tool's tip, still corrected, saved so.
    command(
        &mut old,
        json!({"cmd": "cam_operation_edit", "operation": op, "changes": unc(1, json!({}))}),
    );
    assert_eq!(generate(&mut old).0, "up_to_date");
    assert!(near(deepest(&old, UNC_MAJOR / 2.0), depth));
    let saved: Value = serde_json::from_str(&old.to_json()).unwrap();
    let saved_kind = &saved["cam"]["setups"][0]["operations"][0]["kind"];
    assert_eq!(saved_kind["tip_corrected"], json!(true), "{saved_kind}");
    assert!(saved_kind.get("tip_radius").is_none(), "{saved_kind}");

    // Or through the api's `tip_corrected`, without a radius.
    let mut other = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    other.recompute();
    command(
        &mut other,
        json!({"cmd": "cam_operation_edit", "operation": op,
               "changes": unc(1, json!({"tip_corrected": true}))}),
    );
    assert_eq!(generate(&mut other).0, "up_to_date");
    assert!(near(deepest(&other, UNC_MAJOR / 2.0), depth));
}
