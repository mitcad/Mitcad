// SPDX-License-Identifier: MIT
//! A Flat Pattern's frame seen from the side its Seen From names
//! (mitcad#4967), and what its drawings' views keep when an edit gives a
//! Flat Pattern saved before it that frame: the views' contents carried
//! with the blank laid mirrored, in the same undo step. A Flat Pattern view
//! has no views projected, seen square to an edge or cut from it
//! (mitcad#2280, mitcad#5184), so its details are all that share its
//! coordinates.
//!
//! The Face of these tests lies on the XY plane with its material along
//! +Z (front at z = 0, back at z = 1): seen from the front is seen from
//! below.

use serde_json::{Value, json};

use crate::DocumentApi;
use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::annotate::SketchItem;
use mitcad_model_drawing::def::{DrawingSheet, ViewDirection, ViewKind};

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
const NEAR: f64 = 1e-9;

fn near(a: P2, b: P2) -> bool {
    (a[0] - b[0]).abs() < NEAR && (a[1] - b[1]).abs() < NEAR
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap_or(Value::Null)
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was taken: {result}"),
        Err(e) => e.to_string(),
    }
}

/// The 40 x 20 sheet Face of `flat_flip_move_4827_tests.rs` (F3.b0) with
/// its Flat Pattern.
fn face() -> Document<MockKernel> {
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
            {"cmd": "set_flat_pattern", "body": "F3.b0", "reference_side": "front"},
        ]),
    );
    doc
}

/// An A3 drawing: the Flat Pattern view (1), its origin at (150, 150) at
/// 1:1, a line drawn on it from view (5, 5) to (15, 5), a detail (2) about
/// view (10, 5).
fn drawn(doc: &mut Document<MockKernel>) {
    command(
        doc,
        json!([
            {"cmd": "add_drawing", "size": "A3"},
            {"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
             "subject": {"type": "flat_pattern", "body": "F3.b0"}, "at": [150, 150], "scale": "1:1"},
            {"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "place": [150, 150]},
            {"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
             "points": [[155, 155], [165, 155]]},
            {"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 1,
             "center": [160, 155], "radius": 3, "at": [150, 60]},
        ]),
    );
}

fn first_sheet(doc: &Document<MockKernel>) -> DrawingSheet {
    DrawingSheet::clone(&doc.drawings()[0].sheets[0])
}

/// The ends of the one line drawn in view `id`.
fn line_in(sheet: &DrawingSheet, id: u32) -> [P2; 2] {
    let view = sheet.view(id).expect("the view");
    let lines: Vec<[P2; 2]> = view
        .sketch
        .iter()
        .filter_map(|d| match d {
            SketchItem::Line { from, to, .. } => Some([*from, *to]),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 1, "{view:?}");
    lines[0]
}

/// Whether two lines have the same ends, in either order.
fn same_line(a: [P2; 2], b: [P2; 2]) -> bool {
    (near(a[0], b[0]) && near(a[1], b[1])) || (near(a[0], b[1]) && near(a[1], b[0]))
}

/// The centre of detail `id` in its parent's coordinates.
fn detail_centre(sheet: &DrawingSheet, id: u32) -> P2 {
    match &sheet.view(id).expect("the detail").kind {
        ViewKind::Detail { center, .. } => *center,
        other => panic!("not a detail: {other:?}"),
    }
}

/// The direction to the eye view `id` keeps.
fn stored_eye(sheet: &DrawingSheet, id: u32) -> [f64; 3] {
    match &sheet.view(id).expect("the view").kind {
        ViewKind::Base {
            direction: ViewDirection::Given { toward_eye, .. },
        } => *toward_eye,
        other => panic!("not a Flat Pattern view: {other:?}"),
    }
}

fn flat(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "flat_pattern", "body": "F3.b0"}).to_string())
            .expect("the query"),
    )
    .expect("json")
}

/// The design saved by a build before mitcad#4967: its Flat Pattern item
/// without `seen_side`, opened again.
fn saved_before(doc: &Document<MockKernel>) -> Document<MockKernel> {
    fn strip(value: &mut Value) {
        match value {
            Value::Object(map) => {
                map.remove("seen_side");
                map.values_mut().for_each(strip);
            }
            Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let saved = doc.to_json();
    assert!(saved.contains("seen_side"), "a new item keeps the setting");
    let mut value: Value = serde_json::from_str(&saved).expect("the design's json");
    strip(&mut value);
    let mut opened = Document::from_json(&value.to_string(), MockKernel::default()).expect("opens");
    opened.recompute();
    opened
}

#[test]
fn a_face_is_seen_from_the_side_its_seen_from_names() {
    // From the front: below the Face, its frame's normal down and its x
    // axis reversed, on the front surface; the blank mirrored in its chart.
    let mut doc = face();
    let front = flat(&doc);
    assert_eq!(front["settings"]["seen_side"], true, "{front}");
    assert_eq!(front["frame"]["normal"], json!([0.0, 0.0, -1.0]), "{front}");
    assert_eq!(front["frame"]["x_axis"], json!([-1.0, 0.0, 0.0]), "{front}");
    assert_eq!(front["frame"]["origin"], json!([0.0, 0.0, 0.0]), "{front}");
    assert_eq!(
        front["bounds"],
        json!({"min": [-40.0, 0.0], "max": [0.0, 20.0]})
    );
    // From the back: above it, on the back surface, the sketch as drawn.
    command(
        &mut doc,
        json!({"cmd": "set_flat_pattern", "body": "F3.b0", "reference_side": "back"}),
    );
    let back = flat(&doc);
    assert_eq!(back["frame"]["normal"], json!([0.0, 0.0, 1.0]), "{back}");
    assert_eq!(back["frame"]["x_axis"], json!([1.0, 0.0, 0.0]), "{back}");
    assert_eq!(back["frame"]["origin"], json!([0.0, 0.0, 1.0]), "{back}");
    assert_eq!(
        back["bounds"],
        json!({"min": [0.0, 0.0], "max": [40.0, 20.0]})
    );
}

/// The refusal of a view projected, seen square to an edge or cut from a
/// Flat Pattern's view: the drawing's own, for the view that would have
/// been added (view 3, after the Flat Pattern's view and its detail).
const NO_VIEWS_FROM_FLAT: &str =
    "Drawing1 sheet 1: view 3: a Flat Pattern view has no projected, auxiliary or section views";

#[test]
fn a_flat_pattern_view_has_no_views_projected_or_cut_from_it() {
    let mut doc = face();
    drawn(&mut doc);
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "right", "at": [250, 150]}),
    );
    assert!(error.contains(NO_VIEWS_FROM_FLAT), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[140, 140], [140, 180]], "at": [250, 60]}),
    );
    assert!(error.contains(NO_VIEWS_FROM_FLAT), "{error}");
    // Nor an auxiliary view (mitcad#5184): refused as a Flat Pattern view's,
    // not for the edge picked on it.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "auxiliary", "parent": 1,
               "edge": [140, 150], "at": [250, 150]}),
    );
    assert!(error.contains(NO_VIEWS_FROM_FLAT), "{error}");
    // Nor from its detail: the same refusal, not another error.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 2,
               "side": "right", "at": [250, 60]}),
    );
    assert!(error.contains(NO_VIEWS_FROM_FLAT), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "auxiliary", "parent": 2,
               "edge": [150, 60], "at": [250, 60]}),
    );
    assert!(error.contains(NO_VIEWS_FROM_FLAT), "{error}");
    // Nothing was added: the Flat Pattern's view and its detail alone.
    let ids: Vec<u32> = first_sheet(&doc).views.iter().map(|v| v.id).collect();
    assert_eq!(ids, [1, 2]);
}

#[test]
fn an_old_flat_pattern_keeps_its_frame_until_an_edit_carries_its_drawings() {
    let doc = face();
    // Saved before: it keeps the frame it had, seen from +Z.
    let mut old = saved_before(&doc);
    let kept = flat(&old);
    assert!(kept["settings"].get("seen_side").is_none(), "{kept}");
    assert_eq!(kept["frame"]["normal"], json!([0.0, 0.0, 1.0]), "{kept}");
    assert_eq!(
        kept["bounds"],
        json!({"min": [0.0, 0.0], "max": [40.0, 20.0]})
    );
    // Show Flat Pattern changes no frame.
    command(
        &mut old,
        json!({"cmd": "set_flat_pattern", "body": "F3.b0", "shown": true}),
    );
    assert_eq!(flat(&old)["frame"]["normal"], json!([0.0, 0.0, 1.0]));
    assert!(flat(&old)["settings"].get("seen_side").is_none());

    // Its drawing, then Edit Flat Pattern with the same Fixed Face: the
    // blank is laid mirrored in the view, the line and the detail follow
    // it, in one undo step.
    drawn(&mut old);
    let before = first_sheet(&old);
    assert!(near(detail_centre(&before, 2), [10.0, 5.0]));
    command(
        &mut old,
        json!({"cmd": "set_flat_pattern", "body": "F3.b0",
               "stationary": {"feature": "F3", "slot": 0}, "reference_side": "front"}),
    );
    let edited = flat(&old);
    assert_eq!(edited["settings"]["seen_side"], true, "{edited}");
    assert_eq!(
        edited["frame"]["normal"],
        json!([0.0, 0.0, -1.0]),
        "{edited}"
    );
    let after = first_sheet(&old);
    let mirrored = line_in(&before, 1).map(|p| [-p[0], p[1]]);
    assert!(same_line(line_in(&after, 1), mirrored), "{after:?}");
    assert!(near(detail_centre(&after, 2), [-10.0, 5.0]), "{after:?}");
    let eye = stored_eye(&after, 1);
    assert!((eye[2] + 1.0).abs() < NEAR, "{eye:?}");

    old.undo();
    assert_eq!(flat(&old)["frame"]["normal"], json!([0.0, 0.0, 1.0]));
    assert_eq!(first_sheet(&old), before);
    old.redo();
    assert_eq!(flat(&old)["frame"]["normal"], json!([0.0, 0.0, -1.0]));
    assert_eq!(first_sheet(&old), after);
}

#[test]
fn an_old_flat_pattern_turned_to_its_back_keeps_its_picture() {
    // Saved before, seen from +Z as its front; turned to its back, now seen
    // from the side named, it is seen from +Z again: the picture and what
    // the view keeps stay as they were (the Seen From's turn and the
    // frame's mirror undo each other).
    let mut old = saved_before(&face());
    drawn(&mut old);
    let before = first_sheet(&old);
    command(
        &mut old,
        json!({"cmd": "set_flat_pattern", "body": "F3.b0", "reference_side": "back"}),
    );
    let back = flat(&old);
    assert_eq!(back["settings"]["seen_side"], true, "{back}");
    assert_eq!(back["frame"]["normal"], json!([0.0, 0.0, 1.0]), "{back}");
    assert_eq!(
        back["bounds"],
        json!({"min": [0.0, 0.0], "max": [40.0, 20.0]})
    );
    let after = first_sheet(&old);
    assert!(
        same_line(line_in(&after, 1), line_in(&before, 1)),
        "{after:?}"
    );
    assert!(near(detail_centre(&after, 2), detail_centre(&before, 2)));
    let eye = stored_eye(&after, 1);
    assert!((eye[2] - 1.0).abs() < NEAR, "{eye:?}");
}
