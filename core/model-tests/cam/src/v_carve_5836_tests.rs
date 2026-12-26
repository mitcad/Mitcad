// SPDX-License-Identifier: MIT
//! V-Carve of text and whole sketches through the model (mitcad#5836), on
//! the mock kernel, whose letters are blocks 0.5 x 0.7 em with an advance
//! of 0.7 em (an `a` and a `d` with a counter 0.2 x 0.3 em, a `C` with a
//! curved top): "MitCad" 10 mm high at (10, 20) on the block's plane.
//!
//! - Picked whole (`r{t<n>}`) it is carved at Sharp Corner Angle 120°,
//!   160° and 170°: every cut within the letters, the counters left
//!   standing, 2.5 mm deep in the 5 mm strokes with a pointed 90° bit.
//! - With a bit whose flat tip is wider than the counters' 1.5 mm strokes,
//!   the `a` and the `d` are named in that order (left to right) with the
//!   text's height, and the other letters are carved.
//! - A whole sketch (`{"kind": "sketch"}`): a frame round "Ca" carves the
//!   frame's area and the island in the `a`'s counter, never the letters
//!   (even-odd); a rectangle drawn later is carved too.
//! - A text that follows a text parameter and a whole sketch regenerate
//!   after save and reopen when the parameter and the sketch change.
//! - A typed text (`{"kind": "text"}`) at a point lays out as the sketch
//!   text does; along a line drawn right to left it reads left to right
//!   above the line; Edit as Sketch (`cam_operation_text_to_sketch`) makes
//!   it a sketch that the V-Carve carves whole, the same cuts, in one undo
//!   step; a typed text in a Pocket and one without words are refused in
//!   words.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

pub(crate) fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

pub(crate) fn refusal(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .expect_err("refused")
        .to_string()
}

pub(crate) fn query(doc: &Document<MockKernel>, query: Value) -> Value {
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

/// A block 100 x 60 x 10 (F2), a router with a 6 mm 90-degree engraver
/// with a sharp tip (2) and an 8 mm 90-degree engraver with a 2 mm flat
/// tip (3), and a setup round the block.
pub(crate) fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 100, "height": 60},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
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
                {"number": 2, "name": "90 degree engraver", "shape": {"kind": "engraver", "angle": 90, "tip_diameter": 0},
                 "diameter": 6, "flute_length": 6, "length": 25,
                 "cutting": {"spindle_rpm": 18000, "feed": 800, "plunge_feed": 200}},
                {"number": 3, "name": "90 degree engraver with a flat tip", "shape": {"kind": "engraver", "angle": 90, "tip_diameter": 2},
                 "diameter": 8, "flute_length": 6, "length": 25,
                 "cutting": {"spindle_rpm": 18000, "feed": 800, "plunge_feed": 200}}
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 0}}}),
    );
    doc
}

/// A sketch (the next feature) with "MitCad" 10 mm high at (10, 20), or
/// with the text of parameter `value` when given; its uid and the text's
/// id.
fn text_sketch(
    doc: &mut Document<MockKernel>,
    words: &str,
    value: Option<&str>,
) -> (String, String) {
    let sketch = command(doc, json!({"cmd": "sketch.create"}))["sketch"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| last_feature(doc));
    let mut add = json!({"cmd": "sketch.add_text", "sketch": sketch, "text": words, "at": [10, 20],
                         "height": 10});
    if let Some(name) = value {
        add = json!({"cmd": "sketch.add_text", "sketch": sketch, "value": name, "at": [10, 20],
                     "height": 10});
    }
    let made = command(doc, add);
    let text = made["texts"][0].as_str().unwrap().to_owned();
    (sketch, text)
}

/// The uid of the timeline's last feature.
pub(crate) fn last_feature(doc: &Document<MockKernel>) -> String {
    query(doc, json!({"query": "timeline"}))["features"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()["uid"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// A V-Carve from Z 0 with `tool` of `inputs` and the kind's `values`.
pub(crate) fn v_carve(tool: u32, inputs: Value, values: Value) -> Value {
    let mut kind = json!({"type": "v_carve"});
    for (k, v) in values.as_object().unwrap() {
        kind[k] = v.clone();
    }
    json!({"kind": kind, "tool": tool, "inputs": inputs, "depths": {"top": 0}})
}

pub(crate) fn add(doc: &mut Document<MockKernel>, op: Value) -> u32 {
    let added = command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": op}),
    );
    u32::try_from(
        added["operation"]
            .as_u64()
            .unwrap_or_else(|| panic!("{added}")),
    )
    .unwrap()
}

/// The setup's last operation as the toolpaths query gives it.
pub(crate) fn last_toolpath(doc: &Document<MockKernel>) -> Value {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    paths["operations"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone()
}

/// The ends of the cutting moves of the setup's last operation, or its
/// error.
pub(crate) fn cuts(doc: &Document<MockKernel>) -> Result<Vec<[f64; 3]>, String> {
    let op = last_toolpath(doc);
    if let Some(e) = op.get("error").and_then(Value::as_str) {
        return Err(e.to_owned());
    }
    Ok(op["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["kind"] != json!("rapid"))
        .map(|m| {
            let to = &m["to"];
            [number(&to[0]), number(&to[1]), number(&to[2])]
        })
        .collect())
}

/// The notes Generate gives the setup's last operation.
fn notes(doc: &mut Document<MockKernel>) -> Vec<String> {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let ops = generated["setups"][0]["operations"].as_array().unwrap();
    let op = ops.last().unwrap();
    op.get("notes")
        .and_then(Value::as_array)
        .map(|n| n.iter().map(|n| n.as_str().unwrap().to_owned()).collect())
        .unwrap_or_default()
}

fn deepest(cuts: &[[f64; 3]]) -> f64 {
    cuts.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min)
}

/// The cuts below the top.
fn below(cuts: &[[f64; 3]]) -> Vec<[f64; 3]> {
    cuts.iter().copied().filter(|p| p[2] < -1e-6).collect()
}

/// Whether `p` lies in the ink of "MitCad" (or its first letters) laid out
/// 10 mm high from (x, y): in a letter's block (a `C`'s curved top up to
/// 0.95 em), not in the counter of the `a` (4) or the `d` (5).
fn in_ink(p: [f64; 3], x: f64, y: f64) -> bool {
    const T: f64 = 0.011;
    (0..6).any(|k| {
        let x0 = x + 7.0 * f64::from(k);
        let in_block =
            p[0] >= x0 + 1.0 - T && p[0] <= x0 + 6.0 + T && p[1] >= y - T && p[1] <= y + 9.5 + T;
        let in_counter = (k == 4 || k == 5)
            && p[0] > x0 + 2.5 + T
            && p[0] < x0 + 4.5 - T
            && p[1] > y + 2.0 + T
            && p[1] < y + 5.0 - T;
        in_block && !in_counter
    })
}

#[test]
fn mitcad_is_carved_at_120_160_and_170_degrees_inside_its_letters() {
    for angle in [120, 160, 170] {
        let mut doc = design();
        let (sketch, text) = text_sketch(&mut doc, "MitCad", None);
        let whole = json!([{"kind": "region", "sketch": sketch, "region": format!("r{{{text}}}")}]);
        add(
            &mut doc,
            v_carve(2, whole, json!({"sharp_corner_angle": angle})),
        );
        let cuts = cuts(&doc).unwrap_or_else(|e| panic!("{angle}°: {e}"));
        // The 5 mm strokes 2.5 mm deep (half their width, 90 degrees).
        assert!(
            (deepest(&cuts) + 2.5).abs() < 0.02,
            "{angle}°: {}",
            deepest(&cuts)
        );
        let cut = below(&cuts);
        assert!(!cut.is_empty(), "{angle}°");
        for p in &cut {
            assert!(
                in_ink(*p, 10.0, 20.0),
                "{angle}°: {p:?} outside the letters"
            );
        }
        // The C's top turns by 135 degrees at its two shoulders: followed
        // up to the top there when that counts as a sharp corner.
        for shoulder in [32.0, 37.0] {
            let reached = cuts
                .iter()
                .any(|p| p[2] < 1e-6 && (p[0] - shoulder).hypot(p[1] - 27.0) < 0.1);
            assert_eq!(reached, angle > 135, "{angle}°: the shoulder at {shoulder}");
        }
        // Every letter is carved, the d last of them included.
        for k in 0..6 {
            let x0 = 10.0 + 7.0 * f64::from(k);
            assert!(
                cut.iter().any(|p| p[0] > x0 && p[0] < x0 + 7.0),
                "{angle}°: letter {k} not carved"
            );
        }
        // A pointed bit leaves no letter uncut.
        let notes = notes(&mut doc);
        assert!(
            !notes
                .iter()
                .any(|n| n.starts_with("Strokes of the letter") || n.starts_with("Some strokes")),
            "{angle}°: {notes:?}"
        );
    }
}

#[test]
fn letters_narrower_than_the_tip_are_named_left_to_right_with_the_height() {
    let mut doc = design();
    let (sketch, text) = text_sketch(&mut doc, "MitCad", None);
    let whole = json!([{"kind": "region", "sketch": sketch, "region": format!("r{{{text}}}")}]);
    add(&mut doc, v_carve(3, whole, json!({})));
    let cut = below(&cuts(&doc).unwrap());
    // The wide letters are carved.
    assert!(cut.iter().any(|p| p[0] > 10.0 && p[0] < 17.0), "M");
    let notes = notes(&mut doc);
    let named: Vec<&String> = notes
        .iter()
        .filter(|n| n.starts_with("Strokes of the letter"))
        .collect();
    assert_eq!(named.len(), 2, "{notes:?}");
    assert!(
        named[0].contains("“a”") && named[0].contains("10 mm high"),
        "{named:?}"
    );
    assert!(named[1].contains("“d”"), "{named:?}");
    assert!(
        !notes.iter().any(|n| n.starts_with("Some strokes")),
        "{notes:?}"
    );
}

/// A sketch with a frame 60 x 20 at (5, 15) round "Ca" 10 mm high at
/// (10, 20); its uid.
fn framed_sketch(doc: &mut Document<MockKernel>) -> String {
    let (sketch, _) = text_sketch(doc, "Ca", None);
    command(
        doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [5, 15],
               "width": 60, "height": 20}),
    );
    sketch
}

#[test]
fn a_whole_sketch_carves_its_areas_even_odd_and_what_is_drawn_later() {
    let mut doc = design();
    let sketch = framed_sketch(&mut doc);
    add(
        &mut doc,
        v_carve(2, json!([{"kind": "sketch", "sketch": sketch}]), json!({})),
    );
    let cut = below(&cuts(&doc).unwrap());
    // Never in a letter's stroke (depth 1: the C at x 11..16, the a at
    // 18..23 but for its counter), always in the frame.
    const T: f64 = 0.011;
    let in_stroke = |p: [f64; 3]| {
        let c = p[0] > 11.0 + T && p[0] < 16.0 - T && p[1] > 20.0 + T && p[1] < 27.0 - T;
        let a = p[0] > 18.0 + T && p[0] < 23.0 - T && p[1] > 20.0 + T && p[1] < 27.0 - T;
        let counter = p[0] > 19.5 - T && p[0] < 21.5 + T && p[1] > 22.0 - T && p[1] < 25.0 + T;
        c || (a && !counter)
    };
    for p in &cut {
        assert!(!in_stroke(*p), "{p:?} in a letter");
        assert!(
            p[0] > 5.0 && p[0] < 65.0 && p[1] > 15.0 && p[1] < 35.0,
            "{p:?}"
        );
    }
    // The island in the a's counter is carved: the a's pen at x 17, its
    // counter 0.25..0.45 em across (x 19.5..21.5), y 22..25.
    assert!(
        cut.iter()
            .any(|p| p[0] > 19.5 && p[0] < 21.5 && p[1] > 22.0 && p[1] < 25.0),
        "the counter's island is not carved: {} cuts below the top {cut:?}",
        cut.len()
    );
    // A rectangle drawn later is carved too, without picking again.
    assert!(!cut.iter().any(|p| p[0] > 70.0));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [70, 15],
               "width": 10, "height": 10}),
    );
    let cut = below(&cuts(&doc).unwrap());
    assert!(
        cut.iter().any(|p| p[0] > 70.0 && p[0] < 80.0),
        "the new area"
    );
}

#[test]
fn a_live_text_and_a_whole_sketch_regenerate_after_save_and_reopen() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Label", "expression": "'Mit'"}),
    );
    let (sketch, text) = text_sketch(&mut doc, "", Some("Label"));
    add(
        &mut doc,
        v_carve(
            2,
            json!([{"kind": "region", "sketch": sketch, "region": format!("r{{{text}}}")}]),
            json!({}),
        ),
    );
    let framed = framed_sketch(&mut doc);
    add(
        &mut doc,
        v_carve(2, json!([{"kind": "sketch", "sketch": framed}]), json!({})),
    );
    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.to_json(), saved);
    let ops =
        query(&reopened, json!({"query": "cam_operations", "setup": 1}))["operations"].clone();
    assert_eq!(ops[0]["inputs"][0]["region"], json!(format!("r{{{text}}}")));
    assert_eq!(
        ops[1]["inputs"][0],
        json!({"kind": "sketch", "sketch": framed})
    );
    // The text: three letters, then six.
    let first = |doc: &Document<MockKernel>| {
        let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
        paths["operations"][0]["toolpath"]["moves"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| m["kind"] != json!("rapid") && number(&m["to"][2]) < -1e-6)
            .map(|m| number(&m["to"][0]))
            .fold(f64::NEG_INFINITY, f64::max)
    };
    assert!(first(&reopened) < 31.0, "{}", first(&reopened));
    command(
        &mut reopened,
        json!({"cmd": "set_parameter", "name": "Label", "expression": "'MitCad'"}),
    );
    assert!(first(&reopened) > 45.0, "{}", first(&reopened));
    // The whole sketch: a rectangle drawn after the reopen is carved.
    command(
        &mut reopened,
        json!({"cmd": "sketch.add_rectangle", "sketch": framed, "corner": [70, 15],
               "width": 10, "height": 10}),
    );
    let cut = below(&cuts(&reopened).unwrap());
    assert!(
        cut.iter().any(|p| p[0] > 70.0 && p[0] < 80.0),
        "the new area"
    );
    let generated = command(&mut reopened, json!({"cmd": "cam_generate", "setup": 1}));
    for op in generated["setups"][0]["operations"].as_array().unwrap() {
        assert_eq!(op["state"], json!("up_to_date"), "{generated}");
    }
}

/// A typed "MitCad" 10 mm high at `at`.
fn typed(at: Value) -> Value {
    json!([{"kind": "text", "text": {"words": "MitCad", "height": 10}, "at": at}])
}

fn same_cuts(a: &[[f64; 3]], b: &[[f64; 3]]) {
    assert_eq!(a.len(), b.len());
    for (p, q) in a.iter().zip(b) {
        for i in 0..3 {
            assert!((p[i] - q[i]).abs() < 1e-6, "{p:?} {q:?}");
        }
    }
}

#[test]
fn a_typed_text_at_a_point_is_laid_out_as_the_sketch_text_and_edited_as_a_sketch() {
    let mut doc = design();
    let (sketch, text) = text_sketch(&mut doc, "MitCad", None);
    add(
        &mut doc,
        v_carve(
            2,
            json!([{"kind": "region", "sketch": sketch, "region": format!("r{{{text}}}")}]),
            json!({}),
        ),
    );
    let from_sketch = cuts(&doc).unwrap();
    let op = add(
        &mut doc,
        v_carve(2, typed(json!({"point": [10, 20, 0]})), json!({})),
    );
    let from_typed = cuts(&doc).unwrap();
    same_cuts(&from_typed, &from_sketch);
    // Saved with the operation as typed.
    let ops = query(&doc, json!({"query": "cam_operations", "setup": 1}))["operations"].clone();
    assert_eq!(ops[1]["inputs"][0]["text"]["words"], json!("MitCad"));
    // Edit as Sketch: a sketch of its own, carved whole, the same cuts.
    let made = command(
        &mut doc,
        json!({"cmd": "cam_operation_text_to_sketch", "operation": op}),
    );
    let new_sketch = made["sketch"].as_str().unwrap().to_owned();
    let new_text = made["text"].as_str().unwrap().to_owned();
    let ops = query(&doc, json!({"query": "cam_operations", "setup": 1}))["operations"].clone();
    assert_eq!(
        ops[1]["inputs"][0],
        json!({"kind": "region", "sketch": new_sketch, "region": format!("r{{{new_text}}}")})
    );
    same_cuts(&cuts(&doc).unwrap(), &from_sketch);
    // Its text is edited as any sketch text, and the V-Carve follows.
    command(
        &mut doc,
        json!({"cmd": "sketch.edit_text", "sketch": new_sketch, "id": new_text, "text": "Mi"}),
    );
    let fewer = below(&cuts(&doc).unwrap());
    assert!(fewer.iter().all(|p| p[0] < 25.0), "{fewer:?}");
    // One undo step each: the edit, then Edit as Sketch.
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    let ops = query(&doc, json!({"query": "cam_operations", "setup": 1}))["operations"].clone();
    assert_eq!(ops[1]["inputs"][0]["kind"], json!("text"));
    same_cuts(&cuts(&doc).unwrap(), &from_sketch);
}

#[test]
fn a_typed_text_along_a_line_drawn_right_to_left_reads_left_to_right_above_it() {
    let mut doc = design();
    let line_sketch = command(&mut doc, json!({"cmd": "sketch.create"}))["sketch"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| last_feature(&doc));
    let line = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": line_sketch, "start": [80, 40], "end": [20, 40]}),
    )["made"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let op = add(
        &mut doc,
        v_carve(
            2,
            typed(json!({"sketch": line_sketch, "curve": line})),
            json!({}),
        ),
    );
    let cut = below(&cuts(&doc).unwrap());
    assert!(!cut.is_empty());
    // From the line's left end, above it, letter by letter as at a point.
    for p in &cut {
        assert!(in_ink(*p, 20.0, 40.0), "{p:?}");
    }
    let before = cuts(&doc).unwrap();
    // Edit as Sketch keeps it along a copy of the line.
    let made = command(
        &mut doc,
        json!({"cmd": "cam_operation_text_to_sketch", "operation": op}),
    );
    assert_eq!(made["text"], json!("t4"), "{made}");
    same_cuts(&cuts(&doc).unwrap(), &before);
}

#[test]
fn a_typed_text_outside_a_v_carve_or_without_words_is_refused_in_words() {
    let mut doc = design();
    let pocket = json!({"kind": {"type": "pocket"}, "tool": 2,
                        "inputs": typed(json!({"point": [10, 20, 0]})),
                        "depths": {"top": 0, "bottom": -1}});
    let e = refusal(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": pocket}),
    );
    assert!(e.contains("Only a V-Carve carves a typed text"), "{e}");
    let empty = json!([{"kind": "text", "text": {"words": "  ", "height": 10},
                        "at": {"point": [10, 20, 0]}}]);
    let e = refusal(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": v_carve(2, empty, json!({}))}),
    );
    assert!(e.contains("The typed text has no words."), "{e}");
    let op = add(
        &mut doc,
        v_carve(2, typed(json!({"point": [10, 20, 0]})), json!({})),
    );
    let e = refusal(
        &mut doc,
        json!({"cmd": "cam_operation_text_to_sketch", "operation": op + 100}),
    );
    assert!(!e.is_empty());
}
