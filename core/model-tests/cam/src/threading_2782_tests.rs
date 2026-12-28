// SPDX-License-Identifier: MIT
//! Turn Threading from the thread table and the picked face (mitcad#2782,
//! GitHub mitcad/Mitcad#852), through the JSON api on the mock kernel: a
//! block 40 x 30 x 10 turned about Z (a part 40 mm across, from Z 0 to
//! -10). A standard thread's numbers for the panel (`cam_thread_standard`),
//! the face's Z range and diameter (`cam_turn_face`) as the generation
//! measures it, the depth from the thread's form and a partial-profile
//! insert's tip, a taper pipe thread's automatic X2 from the X1 and the Z
//! span in use, an explicit X2 and depth winning, the tapered passes along
//! the cone written as moves on both turning posts and read back, and a
//! straight thread typed as before keeping its depth and its G76.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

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

fn query_refused(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3
}

/// The block on a lathe (`controller`) with a full-profile threading tool
/// (1), a partial-profile one (2, tip radius 0.05), a manual 55-degree one
/// (3) and an inside one (4); cycles on.
pub(crate) fn threaded(controller: &str) -> Document<MockKernel> {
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
                "name": "Lathe", "controller": controller,
                "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
                "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
                "max_feed": 5000, "rapid_feed": 20000,
                "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50}
            },
            "tools": {"tools": [
                {"number": 1, "name": "Full", "shape": {"kind": "threading", "angle": 60},
                 "diameter": 16, "flute_length": 3, "length": 30},
                {"number": 2, "name": "Partial", "shape": {"kind": "threading", "angle": 60, "tip_radius": 0.05},
                 "diameter": 16, "flute_length": 3, "length": 30},
                {"number": 3, "name": "Whitworth", "shape": {"kind": "threading", "angle": 55},
                 "diameter": 16, "flute_length": 3, "length": 30},
                {"number": 4, "name": "Inside", "shape": {"kind": "threading", "angle": 60, "inside": true},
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

/// The block with one threading operation, generated: its state checked.
fn with_thread(controller: &str, operation: Value) -> Document<MockKernel> {
    let mut doc = threaded(controller);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert_eq!(
        generated["setups"][0]["operations"][0]["state"],
        json!("up_to_date"),
        "{generated}"
    );
    doc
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

fn deepest(passes: &[([f64; 2], [f64; 2])], crest_end: f64) -> f64 {
    passes
        .iter()
        .map(|(_, to)| crest_end - to[0])
        .fold(0.0, f64::max)
}

/// The face picked: the block's side (named, as the mock names it, with
/// its neighbours), measured outside and in a bore.
pub(crate) fn face_input() -> Value {
    json!({"kind": "face", "body": "F2.b0", "face": "F2:side(c1[c4,c2])"})
}

/// The thread table's numbers for the panel: X1, X2, the pitch and the
/// depth of the form, a partial profile's depth; refused in words.
#[test]
fn a_standard_threads_numbers_for_the_panel() {
    let doc = threaded("fanuc_turning");
    let m20 = query(
        &doc,
        json!({"query": "cam_thread_standard", "standard": "iso_metric", "designation": "M20x1.5"}),
    );
    assert_eq!(m20["diameter"], json!(20.0), "{m20}");
    assert_eq!(m20["diameter_end"], json!(20.0), "{m20}");
    assert_eq!(m20["pitch"], json!(1.5), "{m20}");
    assert_eq!(m20["taper"], json!(0.0), "{m20}");
    assert_eq!(m20["form"], json!("iso"), "{m20}");
    // The depth Threading always took from the pitch.
    assert!(near(m20["depth"].as_f64().unwrap(), 0.6134 * 1.5), "{m20}");
    let m36 = query(
        &doc,
        json!({"query": "cam_thread_standard", "standard": "iso_metric", "designation": "M36x2"}),
    );
    assert_eq!(m36["diameter"], json!(36.0), "{m36}");
    assert_eq!(m36["pitch"], json!(2.0), "{m36}");
    // A partial-profile insert: deeper by (H/6 - r) on the 60-degree form.
    let partial = query(
        &doc,
        json!({"query": "cam_thread_standard", "standard": "iso_metric", "designation": "M20x1.5",
               "tip_radius": 0.05, "tool_angle": 60}),
    );
    assert!(
        near(
            partial["depth"].as_f64().unwrap(),
            0.6134 * 1.5 + 0.866025 * 1.5 / 6.0 - 0.05
        ),
        "{partial}"
    );
    // The depth at an edited pitch follows the form.
    let edited = query(
        &doc,
        json!({"query": "cam_thread_standard", "standard": "whitworth", "designation": "G 1/2",
               "pitch": 1.5}),
    );
    assert!(
        near(edited["depth"].as_f64().unwrap(), 0.640327 * 1.5),
        "{edited}"
    );
    assert_eq!(edited["form"], json!("whitworth"));
    // A taper pipe thread: 1:16 over the length asked for.
    let npt = query(
        &doc,
        json!({"query": "cam_thread_standard", "standard": "npt", "designation": "1/2-14 NPT",
               "length": 16}),
    );
    assert!(
        near(
            npt["diameter_end"].as_f64().unwrap() - npt["diameter"].as_f64().unwrap(),
            1.0
        ),
        "{npt}"
    );
    assert_eq!(npt["taper"], json!(0.0625), "{npt}");
    assert_eq!(npt["form"], json!("npt"));
    assert!(
        near(npt["depth"].as_f64().unwrap(), 0.8 * 25.4 / 14.0),
        "{npt}"
    );
    // Its standard length when none is asked for.
    let standard = query(
        &doc,
        json!({"query": "cam_thread_standard", "standard": "npt", "designation": "1/2-14 NPT"}),
    );
    assert!(standard["length"].as_f64().unwrap() > 10.0, "{standard}");
    // Trapezoidal: 0.5 P plus the crest clearance.
    let tr = query(
        &doc,
        json!({"query": "cam_thread_standard", "standard": "trapezoidal", "designation": "Tr16x4"}),
    );
    assert!(near(tr["depth"].as_f64().unwrap(), 2.25), "{tr}");
    // A partial-profile insert the form has no correction for: no depth,
    // the reason in words.
    let unknown = query(
        &doc,
        json!({"query": "cam_thread_standard", "standard": "trapezoidal", "designation": "Tr16x4",
               "tip_radius": 0.1, "tool_angle": 30}),
    );
    assert!(unknown.get("depth").is_none(), "{unknown}");
    assert_eq!(
        unknown["depth_problem"],
        json!(
            "A partial-profile insert's depth is not known for a trapezoidal thread: give the thread's depth."
        )
    );
    let wrong_angle = query(
        &doc,
        json!({"query": "cam_thread_standard", "standard": "whitworth", "designation": "G 1/2",
               "tip_radius": 0.1, "tool_angle": 60}),
    );
    assert!(wrong_angle.get("depth").is_none(), "{wrong_angle}");
    // Sizes the table does not have, multi-start threads, threads of a
    // size of their own: refused in words.
    assert_eq!(
        query_refused(
            &doc,
            json!({"query": "cam_thread_standard", "standard": "iso_metric", "designation": "M21x7"})
        ),
        "The thread's size is not in the thread table."
    );
    assert_eq!(
        query_refused(
            &doc,
            json!({"query": "cam_thread_standard", "standard": "trapezoidal",
                   "designation": "Tr10x4(P2)"})
        ),
        "The thread has more than one start: Threading cuts single-start threads."
    );
    assert!(
        query_refused(
            &doc,
            json!({"query": "cam_thread_standard", "standard": "custom", "designation": "M20x1.5"})
        )
        .contains("size of its own")
    );
}

/// The picked face's Z range and diameter, as the panel fills Z Start, Z
/// End and X1 from it, are the ones the generation takes for the values
/// left out: outside the largest radius, in a bore the smallest. A size
/// chosen after the face keeps its Z span and fills X1 and the pitch: the
/// operation as the panel then sends it cuts there.
#[test]
fn the_face_fills_what_the_generation_uses() {
    let doc = threaded("fanuc_turning");
    let outside = query(
        &doc,
        json!({"query": "cam_turn_face", "setup": 1, "input": face_input()}),
    );
    let number = |v: &Value, key: &str| v[key].as_f64().unwrap_or_else(|| panic!("{v}"));
    assert!(near(number(&outside, "z_start"), 0.0), "{outside}");
    assert!(near(number(&outside, "z_end"), -10.0), "{outside}");
    assert!(near(number(&outside, "diameter"), 40.0), "{outside}");
    let bore = query(
        &doc,
        json!({"query": "cam_turn_face", "setup": 1, "input": face_input(), "inside": true}),
    );
    assert!(near(number(&bore, "z_start"), 0.0), "{bore}");
    assert!(near(number(&bore, "z_end"), -10.0), "{bore}");
    assert!(number(&bore, "diameter") < 40.0, "{bore}");
    assert!(
        query_refused(
            &doc,
            json!({"query": "cam_turn_face", "setup": 1,
                   "input": {"kind": "face", "body": "F9.b0", "face": "F9:side(c1)"}})
        )
        .contains("not in the design")
    );

    // The face alone: the generation's own fallback for the blank values.
    let from_face = with_thread(
        "fanuc_turning",
        json!({"kind": {"type": "turn_thread", "pitch": 1.5}, "tool": 1, "inputs": [face_input()]}),
    );
    let face_passes = passes(&from_face);
    // The values the panel fills from the face, sent as typed: the same
    // passes.
    let typed = with_thread(
        "fanuc_turning",
        json!({"kind": {"type": "turn_thread", "pitch": 1.5, "diameter": 40, "z_start": 0,
                        "z_end": -10}, "tool": 1, "inputs": [face_input()]}),
    );
    let typed_passes = passes(&typed);
    assert_eq!(typed_passes.len(), face_passes.len());
    for ((a, b), (c, d)) in typed_passes.iter().zip(&face_passes) {
        assert!(
            [a[0] - c[0], a[1] - c[1], b[0] - d[0], b[1] - d[1]]
                .iter()
                .all(|e| e.abs() < 1e-9),
            "{typed_passes:?} {face_passes:?}"
        );
    }
    // Then M36x2: X1 36 and the pitch 2 from the size, the face's Z span
    // kept; its depth the form's.
    let m36 = with_thread(
        "fanuc_turning",
        json!({"kind": {"type": "turn_thread", "pitch": 2, "diameter": 36, "z_start": 0,
                        "z_end": -10, "thread": {"standard": "iso_metric", "designation": "M36x2"}},
               "tool": 1, "inputs": [face_input()]}),
    );
    let m36_passes = passes(&m36);
    for (from, to) in &m36_passes {
        assert!(near(from[1], 6.0) && near(to[1], -10.0), "{from:?} {to:?}");
    }
    assert!(
        near(deepest(&m36_passes, 18.0), 0.6134 * 2.0),
        "{m36_passes:?}"
    );
    // Reopened: the values and the standard as sent.
    let ops = query(&m36, json!({"query": "cam_operations", "setup": 1}));
    let kind = &ops["operations"][0]["kind"];
    assert_eq!(kind["diameter"], json!(36.0), "{kind}");
    assert_eq!(kind["z_start"], json!(0.0), "{kind}");
    assert_eq!(kind["z_end"], json!(-10.0), "{kind}");
    assert_eq!(
        kind["thread"],
        json!({"standard": "iso_metric", "designation": "M36x2"})
    );
    assert!(kind.get("diameter_end").is_none(), "{kind}");
}

/// The depth from the thread's form when none is given (Whitworth), a
/// partial-profile insert's correction on it, an explicit depth winning;
/// the G76 cycle for a straight thread. A thread typed as before, with a
/// manual 55-degree tool, keeps the depth from the pitch.
#[test]
fn the_depth_follows_the_form_and_the_insert() {
    let pitch = 25.4 / 19.0;
    let whitworth = with_thread(
        "fanuc_turning",
        json!({"kind": {"type": "turn_thread", "pitch": pitch, "diameter": 20.955,
                        "z_start": 2, "z_end": -8,
                        "thread": {"standard": "whitworth", "designation": "G 1/2"}},
               "tool": 3}),
    );
    let whitworth_passes = passes(&whitworth);
    assert!(
        near(deepest(&whitworth_passes, 20.955 / 2.0), 0.640327 * pitch),
        "{whitworth_passes:?}"
    );
    let post = query(&whitworth, json!({"query": "cam_post", "setup": 1}));
    assert!(post["text"].as_str().unwrap().contains("G76"), "{post}");

    // The same thread typed, without the standard, with the same manual
    // 55-degree tool: the depth from the pitch as before mitcad#2782.
    let typed = with_thread(
        "fanuc_turning",
        json!({"kind": {"type": "turn_thread", "pitch": pitch, "diameter": 20.955,
                        "z_start": 2, "z_end": -8}, "tool": 3}),
    );
    let typed_passes = passes(&typed);
    assert!(
        near(deepest(&typed_passes, 20.955 / 2.0), 0.6134 * pitch),
        "{typed_passes:?}"
    );
    let typed_post = query(&typed, json!({"query": "cam_post", "setup": 1}));
    assert!(
        typed_post["text"].as_str().unwrap().contains("G76"),
        "{typed_post}"
    );

    // A partial-profile insert on M20x1.5: deeper by H/6 - r.
    let partial = with_thread(
        "fanuc_turning",
        json!({"kind": {"type": "turn_thread", "pitch": 1.5, "diameter": 20,
                        "z_start": 0, "z_end": -8,
                        "thread": {"standard": "iso_metric", "designation": "M20x1.5"}},
               "tool": 2}),
    );
    assert!(
        near(
            deepest(&passes(&partial), 10.0),
            0.6134 * 1.5 + 0.866025 * 1.5 / 6.0 - 0.05
        ),
        "{:?}",
        passes(&partial)
    );
    // An explicit depth wins over the form's and the insert's.
    let explicit = with_thread(
        "fanuc_turning",
        json!({"kind": {"type": "turn_thread", "pitch": 1.5, "diameter": 20,
                        "z_start": 0, "z_end": -8, "depth": 0.7,
                        "thread": {"standard": "iso_metric", "designation": "M20x1.5"}},
               "tool": 2}),
    );
    assert!(near(deepest(&passes(&explicit), 10.0), 0.7));
    // The trapezoidal form's depth: 0.5 P plus the crest clearance.
    let tr = with_thread(
        "fanuc_turning",
        json!({"kind": {"type": "turn_thread", "pitch": 4, "diameter": 16,
                        "z_start": 0, "z_end": -8,
                        "thread": {"standard": "trapezoidal", "designation": "Tr16x4"}},
               "tool": 1}),
    );
    assert!(near(deepest(&passes(&tr), 8.0), 2.25));

    // Refused in words at Generate: a multi-start thread, a
    // partial-profile insert on a trapezoidal thread without its depth.
    for (kind, tool, error) in [
        (
            json!({"type": "turn_thread", "pitch": 2, "diameter": 10, "z_start": 0, "z_end": -8,
                   "thread": {"standard": "trapezoidal", "designation": "Tr10x4(P2)"}}),
            1,
            "The thread has more than one start: Threading cuts single-start threads.",
        ),
        (
            json!({"type": "turn_thread", "pitch": 4, "diameter": 16, "z_start": 0, "z_end": -8,
                   "thread": {"standard": "trapezoidal", "designation": "Tr16x4"}}),
            2,
            "The partial-profile insert's angle is not the thread's: give the thread's depth.",
        ),
    ] {
        let mut doc = threaded("fanuc_turning");
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1,
                   "operation": {"kind": kind, "tool": tool}}),
        );
        let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let op = &generated["setups"][0]["operations"][0];
        assert_eq!(op["state"], json!("failed"), "{op}");
        assert_eq!(op["error"], json!(error), "{op}");
    }
}

/// A taper pipe thread on a shaft's span (Z -2 to -62.467) from an X1
/// of its own (the face's, 36.657): the automatic X2 keeps 1:16 on the
/// diameter from that X1 over that span, every pass along the cone from
/// the run-in, the tool coming away along X clear of the larger end and
/// back along Z; written as moves, G32 on the Fanuc post and G33 with the
/// lead along the move on LinuxCNC, each read back. An explicit X2 wins.
#[test]
fn an_automatic_taper_follows_the_x1_and_the_z_span_in_use() {
    let lead = 25.4 / 14.0;
    let (x1, start, end) = (36.657, -2.0, -62.467);
    let x2 = x1 + (start - end) / 16.0;
    let kind = json!({"type": "turn_thread", "pitch": lead, "diameter": x1,
                      "z_start": start, "z_end": end,
                      "thread": {"standard": "npt", "designation": "1/2-14 NPT"}});
    for controller in ["fanuc_turning", "linuxcnc_turning"] {
        let doc = with_thread(controller, json!({"kind": kind, "tool": 1}));
        let thread_passes = passes(&doc);
        assert!(thread_passes.len() > 3, "{thread_passes:?}");
        for (from, to) in &thread_passes {
            // From the run-in, three leads before the start, to the end.
            assert!(near(from[1], start + 3.0 * lead), "{from:?}");
            assert!(near(to[1], end), "{to:?}");
            // 1:32 on the radius.
            let slope = (to[0] - from[0]) / (from[1] - to[1]);
            assert!((slope - 1.0 / 32.0).abs() < 1e-7, "{from:?} {to:?}");
        }
        // The last pass at NPT's 0.8 P below X2 at the end.
        assert!(
            near(deepest(&thread_passes, x2 / 2.0), 0.8 * lead),
            "{thread_passes:?}"
        );
        // Every rapid after a pass: away along X at the end, clear of the
        // larger end (2 mm clearance), then back along Z.
        let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
        let moves = paths["operations"][0]["toolpath"]["moves"]
            .as_array()
            .unwrap()
            .clone();
        for (i, m) in moves.iter().enumerate() {
            if m["kind"] != json!("line") {
                continue;
            }
            let (away, back) = (&moves[i + 1], &moves[i + 2]);
            assert_eq!(away["kind"], json!("rapid"));
            assert_eq!(away["to"][2], m["to"][2], "{away}");
            assert!(
                away["to"][0].as_f64().unwrap() >= x2 / 2.0 + 2.0 - 1e-9,
                "{away}"
            );
            assert_eq!(back["to"][0], away["to"][0], "{back}");
        }
        let post = query(&doc, json!({"query": "cam_post", "setup": 1}));
        let text = post["text"].as_str().unwrap();
        assert!(!text.contains("G76"), "{text}");
        if controller == "fanuc_turning" {
            assert!(text.contains("G32 X"), "{text}");
        } else {
            assert!(text.contains("G33 X") && text.contains(" K"), "{text}");
        }
    }
    // Reopened: X2 left out stays automatic.
    let doc = with_thread("fanuc_turning", json!({"kind": kind, "tool": 1}));
    let ops = query(&doc, json!({"query": "cam_operations", "setup": 1}));
    assert!(ops["operations"][0]["kind"].get("diameter_end").is_none());

    // An explicit X2 wins: the same as X1 cuts straight, with G76.
    let mut straight = kind.clone();
    straight["diameter_end"] = json!(x1);
    let doc = with_thread("fanuc_turning", json!({"kind": straight, "tool": 1}));
    for (from, to) in passes(&doc) {
        assert!(near(from[0], to[0]), "{from:?} {to:?}");
    }
    let post = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert!(post["text"].as_str().unwrap().contains("G76"), "{post}");

    // No Z End and no face: the standard length from Z Start.
    let mut open = kind.clone();
    open.as_object_mut().unwrap().remove("z_end");
    let doc = with_thread("fanuc_turning", json!({"kind": open, "tool": 1}));
    let length = query(
        &doc,
        json!({"query": "cam_thread_standard", "standard": "npt", "designation": "1/2-14 NPT"}),
    )["length"]
        .as_f64()
        .unwrap();
    for (_, to) in passes(&doc) {
        assert!(near(to[1], start - length), "{to:?}");
    }
}

/// A taper thread in a bore (Rc): the automatic X2 narrows 1:16 into the
/// part from the X1 in use, the tool coming away inside the smaller end.
#[test]
fn a_bore_taper_narrows_into_the_part() {
    let lead = 25.4 / 14.0;
    let (x1, start, end) = (18.0, 0.0, -8.0);
    let doc = with_thread(
        "fanuc_turning",
        json!({"kind": {"type": "turn_thread", "side": "inside", "pitch": lead, "diameter": x1,
                        "z_start": start, "z_end": end,
                        "thread": {"standard": "iso_taper", "designation": "Rc 1/2"}},
               "tool": 4}),
    );
    let x2 = x1 - (start - end) / 16.0;
    let thread_passes = passes(&doc);
    for (from, to) in &thread_passes {
        let slope = (to[0] - from[0]) / (from[1] - to[1]);
        assert!((slope + 1.0 / 32.0).abs() < 1e-7, "{from:?} {to:?}");
    }
    // The Whitworth form's depth out from X2 at the end.
    let deepest_bore = thread_passes
        .iter()
        .map(|(_, to)| to[0] - x2 / 2.0)
        .fold(0.0, f64::max);
    assert!(near(deepest_bore, 0.640327 * lead), "{thread_passes:?}");
}

/// The G sizes of the older British Standard Pipe series beside ISO
/// 228-1's (mitcad#3569, GitHub mitcad/Mitcad#1204): the Whitworth
/// catalogue Threading reads (`thread_sizes`) offers them in nominal size
/// order, and the standard query fills their pitch, 25.4/11 mm, and their
/// major diameter outside, their basic minor diameter inside.
#[test]
fn the_older_g_pipe_sizes_are_in_the_catalogue_and_fill_the_panel() {
    let doc = threaded("fanuc_turning");
    let table = query(
        &doc,
        json!({"query": "thread_sizes", "standard": "whitworth"}),
    );
    let designations: Vec<&str> = table["standards"][0]["sizes"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["designations"].as_array().unwrap())
        .filter_map(Value::as_str)
        .filter(|d| d.starts_with("G "))
        .collect();
    for (before, size, after) in [
        ("G 1 1/4", "G 1 3/8", "G 1 1/2"),
        ("G 3", "G 3 1/4", "G 3 1/2"),
        ("G 3 1/2", "G 3 3/4", "G 4"),
        ("G 2 1/4", "G 2 3/8", "G 2 1/2"),
    ] {
        let at = designations
            .iter()
            .position(|d| *d == size)
            .unwrap_or_else(|| panic!("{size} not in {designations:?}"));
        assert_eq!(
            (designations[at - 1], designations[at + 1]),
            (before, after),
            "{designations:?}"
        );
    }
    for (designation, major, minor) in [
        ("G 1 3/8", 44.323, 41.366),
        ("G 3 1/4", 93.98, 91.023),
        ("G 3 3/4", 106.68, 103.723),
        // Derived from a supplier's chart, no standard (mitcad#3676).
        ("G 2 3/8", 69.397, 66.44),
    ] {
        let outside = query(
            &doc,
            json!({"query": "cam_thread_standard", "standard": "whitworth",
                   "designation": designation}),
        );
        assert_eq!(outside["designation"], json!(designation), "{outside}");
        assert_eq!(outside["form"], json!("whitworth"), "{outside}");
        assert!(
            near(outside["pitch"].as_f64().unwrap(), 25.4 / 11.0),
            "{outside}"
        );
        assert!(
            near(outside["diameter"].as_f64().unwrap(), major),
            "{outside}"
        );
        assert_eq!(outside["taper"], json!(0.0), "{outside}");
        let bore = query(
            &doc,
            json!({"query": "cam_thread_standard", "standard": "whitworth",
                   "designation": designation, "inside": true}),
        );
        assert!(near(bore["diameter"].as_f64().unwrap(), minor), "{bore}");
    }
}

/// The finer ISO metric pitches of ISO 261's clause 5.4 (mitcad#7006): the
/// standard query fills their pitch, their major diameter outside and their
/// basic minor diameter inside; a size past the clause's limits is refused.
#[test]
fn the_clause_5_4_pitches_fill_the_panel() {
    let doc = threaded("fanuc_turning");
    for (designation, major, minor, pitch) in [
        ("M10x0.5", 10.0, 9.458734, 0.5),
        ("M50x1", 50.0, 48.917468, 1.0),
        ("M160x2", 160.0, 157.834936, 2.0),
    ] {
        let outside = query(
            &doc,
            json!({"query": "cam_thread_standard", "standard": "iso_metric",
                   "designation": designation}),
        );
        assert_eq!(outside["pitch"], json!(pitch), "{outside}");
        assert_eq!(outside["diameter"], json!(major), "{outside}");
        let bore = query(
            &doc,
            json!({"query": "cam_thread_standard", "standard": "iso_metric",
                   "designation": designation, "inside": true}),
        );
        assert!(near(bore["diameter"].as_f64().unwrap(), minor), "{bore}");
    }
    query_refused(
        &doc,
        json!({"query": "cam_thread_standard", "standard": "iso_metric", "designation": "M160x1.5"}),
    );
}
