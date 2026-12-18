// SPDX-License-Identifier: MIT
//! A Flat Pattern view's Flip (mitcad#4696) on the mock kernel: two views
//! of the same sheet Face, one of them flipped, each seen from its own side
//! at the same time (the body's Seen From and its other side), from both
//! starting sides; Flip set when the view is placed and with
//! `edit_drawing_view`, undone and redone, kept in the design file and
//! reopened; a view written before it follows the body's Seen From; the
//! body's own Flat Pattern settings never change; only a Flat Pattern view
//! is flipped. Up and down bends, their notes, a bend table and picks
//! through OCCT are the CLI script `drawing_flat_pattern_flip.json`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap_or(Value::Null)
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn near(a: &Value, b: f64) -> bool {
    a.as_f64().is_some_and(|a| (a - b).abs() < 1e-6)
}

/// The view of this id as the `drawing` query gives it.
fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
}

// The Face's material lies along +Z from its front (mitcad#4967): its
// front is seen from below, its back from above.
const FRONT: ([f64; 3], [f64; 3]) = ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0]);
const BACK: ([f64; 3], [f64; 3]) = ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);

/// The view is seen from `side` (`"front"` or `"back"`) along that side's
/// frame, its blank 40 x 20 either way.
fn assert_seen(view: &Value, side: &str) {
    let (eye, x) = if side == "front" { FRONT } else { BACK };
    let direction = &view["direction"];
    for k in 0..3 {
        assert!(near(&direction["toward_eye"][k], eye[k]), "{side}: {view}");
        assert!(near(&direction["x_axis"][k], x[k]), "{side}: {view}");
    }
    assert_eq!(view["flat_pattern"]["seen_from"], side, "{view}");
    let size = &view["flat_pattern"]["size"];
    assert!(
        near(&size[0], 40.0) && near(&size[1], 20.0),
        "{side}: {view}"
    );
    assert!(view.get("error").is_none(), "{view}");
}

fn other(side: &str) -> &'static str {
    if side == "front" { "back" } else { "front" }
}

/// Sheet rules F1, Sketch F2 with a 40 x 20 rectangle at the origin, the
/// sheet Face F3 (F3.b0) on it, its Flat Pattern seen from `side`, and an
/// A3 drawing D1.
fn plate(side: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "sheet_rules", "thickness": 1, "bend_radius": 2,
              "allowance": {"type": "k_factor", "k": 0.4}, "reference_side": "front",
              "bend_relief": {"type": "round", "width": 1, "depth": 3},
              "corner_relief": {"type": "rectangular", "width": 1, "depth": 3}}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 40, "height": 20},
            {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1",
              "profiles": [{"sketch": "F2", "region": R}]}},
            {"cmd": "set_flat_pattern", "body": "F3.b0", "reference_side": side},
            {"cmd": "add_drawing", "size": "A3"},
        ]),
    );
    doc
}

/// The body's Flat Pattern settings as the design file keeps them.
fn settings(doc: &Document<MockKernel>) -> Value {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let settings = file["flat_patterns"].clone();
    assert!(!settings.is_null(), "the design keeps a Flat Pattern item");
    settings
}

#[test]
fn two_views_show_each_side_of_the_same_blank_from_either_seen_from() {
    for side in ["front", "back"] {
        let mut doc = plate(side);
        let kept = settings(&doc);
        // One view follows the body's Seen From; the other, flipped when it
        // is placed, shows the other side at the same time.
        let plain = command(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
                   "subject": {"type": "flat_pattern", "body": "F3.b0"}, "at": [120, 150],
                   "scale": "1:1"}),
        )["view"]
            .as_u64()
            .unwrap();
        let flipped = command(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
                   "subject": {"type": "flat_pattern", "body": "F3.b0", "flipped": true},
                   "at": [280, 150], "scale": "1:1"}),
        )["view"]
            .as_u64()
            .unwrap();
        let a = view(&doc, plain);
        let b = view(&doc, flipped);
        assert_seen(&a, side);
        assert_seen(&b, other(side));
        assert_eq!(
            a["subject"],
            json!({"type": "flat_pattern", "body": "F3.b0"}),
            "{a}"
        );
        assert_eq!(a["flat_pattern"]["flipped"], false, "{a}");
        assert_eq!(
            b["subject"],
            json!({"type": "flat_pattern", "body": "F3.b0", "flipped": true}),
            "{b}"
        );
        assert_eq!(b["flat_pattern"]["flipped"], true, "{b}");
        assert_eq!(settings(&doc), kept, "{side}: the body's settings stay");

        // The plain view flipped too, then back; each one undo step.
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": plain, "flipped": true}),
        );
        assert_seen(&view(&doc, plain), other(side));
        assert_seen(&view(&doc, flipped), other(side));
        command(&mut doc, json!({"cmd": "undo"}));
        assert_seen(&view(&doc, plain), side);
        command(&mut doc, json!({"cmd": "redo"}));
        assert_seen(&view(&doc, plain), other(side));
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": plain, "flipped": false}),
        );
        let back = view(&doc, plain);
        assert_seen(&back, side);
        assert!(back["subject"].get("flipped").is_none(), "{back}");
        assert_eq!(settings(&doc), kept, "{side}: the body's settings stay");

        // The body's Seen From changed: the plain view follows it, the
        // flipped one keeps showing its other side.
        command(
            &mut doc,
            json!({"cmd": "set_flat_pattern", "body": "F3.b0", "reference_side": other(side)}),
        );
        assert_seen(&view(&doc, plain), other(side));
        assert_seen(&view(&doc, flipped), side);
        command(&mut doc, json!({"cmd": "undo"}));
        assert_seen(&view(&doc, plain), side);
        assert_seen(&view(&doc, flipped), other(side));

        // The design file keeps Flip on its view alone; reopened, both
        // views are as they were.
        let text = doc.to_json();
        let file: Value = serde_json::from_str(&text).unwrap();
        let views = &file["drawings"][0]["sheets"][0]["views"];
        assert_eq!(
            views[0]["subject"],
            json!({"type": "flat_pattern", "body": "F3.b0"})
        );
        assert_eq!(
            views[1]["subject"],
            json!({"type": "flat_pattern", "body": "F3.b0", "flipped": true})
        );
        let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
        opened.recompute();
        assert_seen(&view(&opened, plain), side);
        assert_seen(&view(&opened, flipped), other(side));
    }
}

#[test]
fn a_view_written_before_flip_follows_the_seen_from_and_only_flat_views_flip() {
    let mut doc = plate("back");
    let id = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "subject": {"type": "flat_pattern", "body": "F3.b0", "bend_notes": false},
               "at": [150, 150], "scale": "1:1"}),
    )["view"]
        .as_u64()
        .unwrap();
    // A design file of before mitcad#4696 has no `flipped`: opened, its
    // view follows the body's Seen From as it did.
    let text = doc.to_json();
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        file["drawings"][0]["sheets"][0]["views"][0]["subject"],
        json!({"type": "flat_pattern", "body": "F3.b0", "bend_notes": false})
    );
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    assert_seen(&view(&opened, id), "back");

    // Flip keeps the view's other settings.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "flipped": true}),
    );
    let shown = view(&doc, id);
    assert_seen(&shown, "front");
    assert_eq!(shown["subject"]["bend_notes"], false, "{shown}");
    assert_eq!(shown["flat_pattern"]["bend_notes"], false, "{shown}");

    // A view of the folded body has no Flip; its orientation is untouched.
    let folded = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "subject": {"type": "bodies", "bodies": [{"body": "F3.b0"}]}, "at": [300, 150],
               "scale": "1:1"}),
    )["view"]
        .as_u64()
        .unwrap();
    let before = view(&doc, folded)["direction"].clone();
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": folded, "flipped": true}),
    );
    assert!(error.contains("only a Flat Pattern view"), "{error}");
    assert_eq!(view(&doc, folded)["direction"], before);
    assert!(view(&doc, folded).get("flat_pattern").is_none());
}
