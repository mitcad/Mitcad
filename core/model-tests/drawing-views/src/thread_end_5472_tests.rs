// SPDX-License-Identifier: MIT
//! The line across a thread's end as a dimension's pick (mitcad#5472) on
//! the mock kernel. Seen from the side, a view draws a line across a
//! thread's major diameter where the thread ends and no face ends it. A
//! click on that line picks it ([`Drawn::ThreadEnd`] on the threaded
//! face): a Linear dimension from an edge to it reads the thread's length
//! and follows it; Auto on it alone makes the thread's dimension, as a
//! click on its roots does (mitcad#4573); the thread removed leaves the
//! dimension broken, saying so. Where a face ends the thread (no line
//! drawn across its end) the face's edge is picked as before; a thread a
//! wall hides is picked where the view draws it dashed, not where it
//! draws no hidden lines.
//!
//! [`Drawn::ThreadEnd`]: mitcad_model_drawing::annotate::Drawn::ThreadEnd

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

use crate::thread_dimension_tests::{
    BORE, SHAFT, added, annotation, assert_thread, command, near, query, turned_with,
};

/// Where a model point (x, z) of the block lies on the sheet: the base
/// view at 1:1 draws the block's middle (x 50, z 30) at [200, 150].
fn on_sheet(x: f64, z: f64) -> [f64; 2] {
    [150.0 + x, 120.0 + z]
}

/// A point on the block's left edge (x 0), clear of the threads: what a
/// linear dimension measures the thread's length from.
fn left_edge() -> [f64; 2] {
    on_sheet(0.0, 10.0)
}

/// The shaft's M10x1.5 (along x about z 52), `length` long from the
/// shaft's low end (x 0, where the block's side ends it): it ends at x
/// `length`, short of the shaft's end at x 40, where the view draws a line
/// across it from z 47 to 57.
fn shaft_thread(length: f64) -> Value {
    json!({"type": "thread", "faces": [{"body": "F2.b0", "face": SHAFT}],
           "thread": {"designation": "M10x1.5", "class": "6g"},
           "length": length, "location": "low_end"})
}

/// A custom 40 x 3.7 in the bore of 36 (along x about z 24; it fits the
/// bore), `length` long from its low end (x 0): its end line runs across
/// its major diameter from z 4 to 44 at x `length`.
fn bore_thread(length: f64) -> Value {
    json!({"type": "thread", "faces": [{"body": "F2.b0", "face": BORE}],
           "thread": {"standard": "custom"}, "custom": {"major": 40.0, "pitch": 3.7},
           "length": length, "location": "low_end"})
}

/// Which end of the thread's axis (the `threads` query's `start` or `end`)
/// lies at x.
fn axis_end_at(doc: &Document<MockKernel>, x: f64) -> &'static str {
    let threads = query(doc, json!({"query": "threads"}));
    let listed = threads
        .as_array()
        .or_else(|| threads["threads"].as_array())
        .and_then(|list| list.first())
        .cloned()
        .unwrap_or_else(|| panic!("no thread listed: {threads}"));
    let at = |key: &str| listed[key][0].as_f64().unwrap();
    if near(at("start"), x) {
        "start"
    } else {
        assert!(near(at("end"), x), "the thread ends at neither: {listed}");
        "end"
    }
}

/// A `drawing_pick` of the view at a sheet point, with `extra` fields.
fn pick_at(doc: &Document<MockKernel>, at: [f64; 2], extra: Value) -> Value {
    let mut asked = json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "at": at});
    if let (Some(asked), Some(extra)) = (asked.as_object_mut(), extra.as_object()) {
        for (key, value) in extra {
            asked.insert(key.clone(), value.clone());
        }
    }
    query(doc, asked)
}

/// A linear dimension of `value` whose second pick is the line across the
/// thread's `end` on `face`.
fn assert_to_end_line(entry: &Value, value: f64, face: &str, end: &str) {
    assert_eq!(entry["type"], "linear", "{entry}");
    assert_eq!(entry["broken"], false, "{entry}");
    assert!(near(entry["value"].as_f64().unwrap(), value), "{entry}");
    let picks = entry["picks"].as_array().unwrap();
    assert_eq!(picks.len(), 2, "{entry}");
    assert_eq!(picks[1]["face"], face, "{entry}");
    assert_eq!(
        picks[1]["drawn"],
        json!({"kind": "thread_end", "end": end}),
        "{entry}"
    );
}

#[test]
fn a_linear_dimension_to_a_shafts_thread_end_line_reads_and_follows_its_length() {
    let mut doc = turned_with(Some(shaft_thread(30.0)), false, "front", false);
    let end = axis_end_at(&doc, 30.0);
    // On the line across the thread's end, between its root and its axis.
    let on_end = on_sheet(30.0, 49.5);
    for extra in [json!({}), json!({"type": "linear"})] {
        let picked = pick_at(&doc, on_end, extra.clone());
        assert_eq!(picked["thread"], "M10x1.5", "{extra}: {picked}");
        assert_eq!(picked["thread_end"], true, "{extra}: {picked}");
        assert_eq!(picked["pick"]["face"], SHAFT, "{extra}: {picked}");
        assert_eq!(
            picked["pick"]["drawn"],
            json!({"kind": "thread_end", "end": end}),
            "{extra}: {picked}"
        );
    }
    // Auto alone there makes the thread's dimension.
    assert_eq!(pick_at(&doc, on_end, json!({}))["alone"], true);

    // Type Linear from the block's left edge to it: the thread's length.
    let entry = added(
        &mut doc,
        "linear",
        json!([left_edge(), on_end]),
        on_sheet(15.0, 70.0),
    );
    assert_to_end_line(&entry, 30.0, SHAFT, end);
    let id = entry["id"].clone();

    // A new length moves the line and the value with it.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F3", "def": shaft_thread(20.0)}),
    );
    assert_to_end_line(&annotation(&doc, &id), 20.0, SHAFT, end);

    // The thread removed: the dimension is broken, saying so in words.
    command(&mut doc, json!({"cmd": "delete_feature", "uid": "F3"}));
    let entry = annotation(&doc, &id);
    assert_eq!(entry["broken"], true, "{entry}");
    let error = entry["error"].as_str().unwrap_or_default();
    assert!(error.contains("thread"), "{entry}");
    assert!(!error.contains("F2"), "no names in the words: {entry}");
}

#[test]
fn auto_on_a_thread_end_line_alone_is_the_threads_dimension_and_with_an_edge_its_length() {
    let mut doc = turned_with(Some(shaft_thread(30.0)), false, "front", false);
    let end = axis_end_at(&doc, 30.0);
    let on_end = on_sheet(30.0, 49.5);
    // Alone: the thread's diameter, written as its designation.
    let entry = added(&mut doc, "dimension", json!([on_end]), on_sheet(60.0, 70.0));
    assert_thread(&entry, "M10x1.5", 10.0, SHAFT);
    // With a straight edge parallel to it: the distance between them.
    let entry = added(
        &mut doc,
        "dimension",
        json!([left_edge(), on_end]),
        on_sheet(15.0, 70.0),
    );
    assert_to_end_line(&entry, 30.0, SHAFT, end);
}

#[test]
fn a_thread_ended_by_a_face_has_no_end_line_and_the_faces_edge_is_picked() {
    // The thread starts at the block's side (x 0), which ends it there: no
    // line across that end, and a click there picks the side's edge.
    let mut doc = turned_with(Some(shaft_thread(30.0)), false, "front", false);
    for extra in [json!({}), json!({"type": "linear"})] {
        let picked = pick_at(&doc, on_sheet(0.0, 49.5), extra.clone());
        assert!(picked["pick"].is_object(), "{extra}: {picked}");
        assert!(picked["pick"].get("drawn").is_none(), "{extra}: {picked}");
        assert!(picked.get("thread_end").is_none(), "{extra}: {picked}");
    }
    // A pick of the line across that end, given by hand, is refused in
    // words: the view draws none there.
    let ended = axis_end_at(&doc, 0.0);
    let drawn = axis_end_at(&doc, 30.0);
    let end_pick = |end: &str| json!({"body": "F2.b0", "face": SHAFT, "drawn": {"kind": "thread_end", "end": end}});
    let refused = doc
        .command(
            &json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                    "type": "linear", "at": on_sheet(15.0, 70.0),
                    "picks": [left_edge(), end_pick(ended)]})
            .to_string(),
        )
        .expect_err("a linear dimension to an end line the view does not draw");
    assert!(
        refused.to_string().contains("face ends the thread"),
        "{refused}"
    );
    // A diameter does not measure the line across a thread's end.
    let refused = doc
        .command(
            &json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                    "type": "diameter", "at": on_sheet(60.0, 70.0),
                    "picks": [end_pick(drawn)]})
            .to_string(),
        )
        .expect_err("a diameter of a thread's end line");
    assert!(refused.to_string().contains("thread's end"), "{refused}");
}

#[test]
fn a_hidden_bore_threads_end_line_is_picked_where_the_view_draws_it_dashed() {
    // The bore's lines hidden by the block: a view without hidden lines
    // draws none of the thread, and a click where its end line would lie
    // finds no thread.
    let mut doc = turned_with(Some(bore_thread(30.0)), false, "front", true);
    let end = axis_end_at(&doc, 30.0);
    let on_end = on_sheet(30.0, 14.0);
    let picked = pick_at(&doc, on_end, json!({"type": "linear"}));
    assert!(picked.get("thread_end").is_none(), "{picked}");
    // With hidden lines the view draws the thread dashed, its end line
    // too: picked, and a Linear from the block's side reads its length.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "style": {"hidden_lines": true}}),
    );
    let picked = pick_at(&doc, on_end, json!({"type": "linear"}));
    assert_eq!(picked["thread"], "40x3.7", "{picked}");
    assert_eq!(picked["thread_end"], true, "{picked}");
    let entry = added(
        &mut doc,
        "linear",
        json!([left_edge(), on_end]),
        on_sheet(15.0, -10.0),
    );
    assert_to_end_line(&entry, 30.0, BORE, end);
}
