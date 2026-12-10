// SPDX-License-Identifier: MIT
//! A Contour's outlines each on its own side (mitcad#3018, GitHub
//! mitcad/Mitcad#1030) on the mock kernel: a block's exterior cut outside
//! and a flipped opening inside in one operation, the arrows of
//! `cam_contour_outlines` saying the same as the toolpath, the flips kept
//! in the file and carried by outline when the picks change, wrong numbers
//! refused, and an operation without flips as before.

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

fn refusal(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .expect_err("refused")
        .to_string()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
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

fn point(value: &Value) -> [f64; 3] {
    [number(&value[0]), number(&value[1]), number(&value[2])]
}

/// A region input of a sketch's rectangle.
fn region(sketch: &str) -> Value {
    json!({"kind": "region", "sketch": sketch, "region": R})
}

/// A 40 x 30 block 10 high (its outline the region of F1), a 12 x 10
/// rectangle at (10, 10) on F3 (the opening), a 6 x 6 one at (30, 20) on
/// F4, a router with a 6 mm flat end mill (1) and a setup whose stock's
/// top is the block's (work X and Y the design's).
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [10, 10], "width": 12, "height": 10},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [30, 20], "width": 6, "height": 6},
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
                {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
                 "flute_length": 18, "length": 25,
                 "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}}
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 0}}}),
    );
    doc
}

/// A Contour of `side` round `inputs` with `flipped`, 2 mm deep.
fn contour(side: &str, inputs: Value, flipped: Value) -> Value {
    json!({"kind": {"type": "contour", "side": side}, "tool": 1, "inputs": inputs,
           "depths": {"bottom": -2}, "flipped_outlines": flipped})
}

/// The saved operations of setup 1.
fn operations(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"]
        .as_array()
        .unwrap()
        .clone()
}

/// The ends of the cutting moves below the top of operation `index`'s
/// toolpath, in work X and Y.
fn cut_ends(doc: &Document<MockKernel>, index: usize) -> Vec<[f64; 3]> {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let op = &paths["operations"][index];
    assert!(op.get("error").is_none(), "{op}");
    op["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["kind"] != json!("rapid"))
        .map(|m| point(&m["to"]))
        .filter(|q| q[2] < -1e-9)
        .collect()
}

/// Whether `q` lies in the box from `lo` to `hi` (1e-6 mm allowed).
fn within(q: [f64; 3], lo: [f64; 2], hi: [f64; 2]) -> bool {
    (0..2).all(|i| q[i] >= lo[i] - 1e-6 && q[i] <= hi[i] + 1e-6)
}

#[test]
fn a_flipped_outline_is_cut_on_its_other_side_and_its_arrow_says_so() {
    let mut doc = block();
    let inputs = json!([region("F1"), region("F3")]);
    let arrows = |doc: &Document<MockKernel>, changes: Value| {
        query(
            doc,
            json!({"query": "cam_contour_outlines", "setup": 1, "changes": changes}),
        )
    };

    // Unflipped: both outlines outside, the arrows pointing away from them.
    let shown = arrows(&doc, contour("outside", inputs.clone(), json!([])));
    let outlines = shown["outlines"].as_array().unwrap();
    assert_eq!(outlines.len(), 2, "{shown}");
    for (k, o) in outlines.iter().enumerate() {
        assert_eq!(o["number"], json!(k + 1), "{shown}");
        assert_eq!(o["closed"], json!(true), "{shown}");
        assert_eq!(o["flipped"], json!(false), "{shown}");
        assert_eq!(o["side"], json!("outside"), "{shown}");
    }

    // The opening flipped: cut inside, its arrow into it.
    let flipped = contour("outside", inputs.clone(), json!([2]));
    let shown = arrows(&doc, flipped.clone());
    assert!(shown.get("error").is_none(), "{shown}");
    assert_eq!(shown["flipped_outlines"], json!([2]), "{shown}");
    let (block_arrow, opening_arrow) = (&shown["outlines"][0], &shown["outlines"][1]);
    assert_eq!(block_arrow["side"], json!("outside"), "{shown}");
    assert_eq!(opening_arrow["flipped"], json!(true), "{shown}");
    assert_eq!(opening_arrow["side"], json!("inside"), "{shown}");
    let tip = |o: &Value| {
        let (at, toward) = (point(&o["at"]), point(&o["toward"]));
        assert!(
            (toward[0].hypot(toward[1]) - 1.0).abs() < 1e-9 && toward[2].abs() < 1e-9,
            "{o}"
        );
        [at[0] + toward[0], at[1] + toward[1], at[2]]
    };
    // Each arrow starts on its outline, at the outlines' height.
    let at = point(&opening_arrow["at"]);
    assert!(within(at, [10.0, 10.0], [22.0, 20.0]), "{shown}");
    assert!(
        (at[0] - 10.0).abs() < 1e-6
            || (at[0] - 22.0).abs() < 1e-6
            || (at[1] - 10.0).abs() < 1e-6
            || (at[1] - 20.0).abs() < 1e-6,
        "{shown}"
    );
    assert!(at[2].abs() < 1e-6, "{shown}");
    assert!(
        within(tip(opening_arrow), [10.0, 10.0], [22.0, 20.0]),
        "{shown}"
    );
    assert!(
        !within(tip(block_arrow), [0.0, 0.0], [40.0, 30.0]),
        "{shown}"
    );

    // One operation, one Generate: the block cut outside, the opening
    // inside, as the arrows say.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": flipped}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert_eq!(
        generated["setups"][0]["operations"][0]["state"],
        json!("up_to_date"),
        "{generated}"
    );
    let ends = cut_ends(&doc, 0);
    let in_opening = |q: &[f64; 3]| within(*q, [13.0, 13.0], [19.0, 17.0]);
    let round_block = |q: &[f64; 3]| {
        q[0] <= -3.0 + 1e-6 || q[0] >= 43.0 - 1e-6 || q[1] <= -3.0 + 1e-6 || q[1] >= 33.0 - 1e-6
    };
    for q in &ends {
        assert!(in_opening(q) || round_block(q), "cut at {q:?}");
    }
    assert!(ends.iter().any(in_opening), "{ends:?}");
    assert!(ends.iter().any(round_block), "{ends:?}");
    // The opening's loop is its outline shrunk by the radius.
    assert!(
        ends.iter()
            .any(|q| (q[0] - 13.0).abs() < 1e-6 && in_opening(q))
            && ends
                .iter()
                .any(|q| (q[0] - 19.0).abs() < 1e-6 && in_opening(q)),
        "{ends:?}"
    );

    // Kept in the file and read back.
    assert_eq!(operations(&doc)[0]["flipped_outlines"], json!([2]));
    let saved = doc.to_json();
    let reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(operations(&reopened)[0]["flipped_outlines"], json!([2]));
    assert_eq!(reopened.to_json(), saved);

    // On the line nothing is flipped and there are no arrows.
    let on = arrows(&doc, contour("on", inputs, json!([2])));
    assert_eq!(on["outlines"], json!([]), "{on}");
}

#[test]
fn a_flip_follows_its_outline_when_the_picks_change() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1,
               "operation": contour("outside", json!([region("F1"), region("F3")]), json!([2]))}),
    );
    let id = operations(&doc)[0]["id"].clone();
    let edit = |doc: &mut Document<MockKernel>, changes: Value| {
        command(
            doc,
            json!({"cmd": "cam_operation_edit", "operation": id, "changes": changes}),
        );
        operations(doc)[0]["flipped_outlines"].clone()
    };
    let flips = |value: Value| if value.is_null() { json!([]) } else { value };

    // Reordered: the opening is now the first outline, still flipped.
    let now = edit(&mut doc, json!({"inputs": [region("F3"), region("F1")]}));
    assert_eq!(now, json!([1]));
    // Another outline added before it: its number moves on with it.
    let now = edit(
        &mut doc,
        json!({"inputs": [region("F4"), region("F1"), region("F3")]}),
    );
    assert_eq!(now, json!([3]));
    // Replaced: the opening's flip goes with it, the outline now in its
    // place is not flipped.
    let now = edit(&mut doc, json!({"inputs": [region("F1"), region("F4")]}));
    assert_eq!(flips(now), json!([]));
    // Given with the picks: taken as numbered for them.
    let now = edit(
        &mut doc,
        json!({"inputs": [region("F4"), region("F3")], "flipped_outlines": [2, 2]}),
    );
    assert_eq!(now, json!([2]));

    // The panel's typed flips carried from its earlier picks.
    let answer = query(
        &doc,
        json!({"query": "cam_contour_outlines", "setup": 1, "operation": id,
               "changes": {"inputs": [region("F1"), region("F3")], "flipped_outlines": [2]},
               "flipped_for": [region("F4"), region("F3")]}),
    );
    assert!(answer.get("error").is_none(), "{answer}");
    assert_eq!(answer["flipped_outlines"], json!([2]), "{answer}");
    assert_eq!(answer["outlines"][1]["flipped"], json!(true), "{answer}");
    assert_eq!(answer["outlines"][0]["flipped"], json!(false), "{answer}");
    let answer = query(
        &doc,
        json!({"query": "cam_contour_outlines", "setup": 1, "operation": id,
               "changes": {"inputs": [region("F3")], "flipped_outlines": [2]},
               "flipped_for": [region("F4"), region("F3")]}),
    );
    assert_eq!(answer["flipped_outlines"], json!([1]), "{answer}");
    // Without `flipped_for` an edit's new picks carry the saved flips.
    let answer = query(
        &doc,
        json!({"query": "cam_contour_outlines", "setup": 1, "operation": id,
               "changes": {"inputs": [region("F3"), region("F1"), region("F4")]}}),
    );
    assert_eq!(answer["flipped_outlines"], json!([1]), "{answer}");
}

#[test]
fn wrong_flipped_outlines_are_refused() {
    let mut doc = block();
    let inputs = json!([region("F1"), region("F3")]);
    let add = |op: Value| json!({"cmd": "cam_operation_add", "setup": 1, "operation": op});
    let e = refusal(
        &mut doc,
        add(contour("outside", inputs.clone(), json!([3]))),
    );
    assert!(e.contains("not one of the contour's outlines"), "{e}");
    let e = refusal(
        &mut doc,
        add(contour("outside", inputs.clone(), json!([0]))),
    );
    assert!(e.contains("numbered from 1"), "{e}");
    let e = refusal(
        &mut doc,
        add(
            json!({"kind": {"type": "pocket"}, "tool": 1, "inputs": [region("F3")],
                   "flipped_outlines": [1]}),
        ),
    );
    assert!(
        e.contains("Only a Contour's or a 2D Chamfer's outlines are flipped"),
        "{e}"
    );
    // The query says it in words beside the arrows.
    let answer = query(
        &doc,
        json!({"query": "cam_contour_outlines", "setup": 1,
               "changes": contour("outside", inputs.clone(), json!([5]))}),
    );
    assert!(
        answer["error"]
            .as_str()
            .is_some_and(|e| e.contains("not one of the contour's outlines")),
        "{answer}"
    );
    assert_eq!(answer["outlines"].as_array().map(Vec::len), Some(2));
    // An edit to fewer outlines that names a flip past them.
    command(&mut doc, add(contour("outside", inputs, json!([2]))));
    let id = operations(&doc)[0]["id"].clone();
    let e = refusal(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id,
               "changes": {"inputs": [region("F1")], "flipped_outlines": [2]}}),
    );
    assert!(e.contains("not one of the contour's outlines"), "{e}");
    assert_eq!(operations(&doc)[0]["flipped_outlines"], json!([2]));
}

#[test]
fn a_contour_without_flips_cuts_and_saves_as_before() {
    let mut doc = block();
    let mut plain = contour("outside", json!([region("F1")]), json!([]));
    plain.as_object_mut().unwrap().remove("flipped_outlines");
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": plain}),
    );
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert!(!doc.to_json().contains("flipped_outlines"));
    // Round the block, nothing cut inside it.
    for q in cut_ends(&doc, 0) {
        assert!(!within(q, [0.0, 0.0], [40.0, 30.0]), "cut at {q:?}");
    }
    // No flips given in an edit leave the toolpath up to date.
    let id = operations(&doc)[0]["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": {"flipped_outlines": []}}),
    );
    assert_eq!(operations(&doc)[0]["state"], json!("up_to_date"));
}
