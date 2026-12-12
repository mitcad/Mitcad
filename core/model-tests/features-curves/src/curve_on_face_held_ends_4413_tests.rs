// SPDX-License-Identifier: MIT
//! Curve on Face's held ends in the preview's report (mitcad#4413, GitHub
//! mitcad/Mitcad#1515) with the mock kernel: a preview of a curve whose
//! start or end is held reports, as `curve_on_face`, where its curve starts
//! or ends there, at what holds it (a line's nearer end, a 3D sketch's
//! point), not at the fit point clicked for it; a free end is left out, and
//! a curve with both ends free reports none. The panel marks the held ends
//! there (`app/commands/SweepCommands.cpp`, `curveOnFaceCommand`), new and
//! in an edit from the timeline.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::TopoName;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn preview(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .preview(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The block's top face.
fn on_top() -> Value {
    let top = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})"
        .parse::<TopoName>()
        .unwrap()
        .to_string();
    json!({"body": "F2.b0", "face": top})
}

/// Sketch1 (F1), a 60 x 40 block 20 high (Extrude1, F2, body F2.b0) and
/// 3DSketch1 (F3) with a line c3 on the top from (5, 5, 20) (p1) to
/// (15, 5, 20) (p2).
fn block_and_line() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60,
               "height": 40}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "spatial_sketch", "support": "xy",
               "points": [{"id": "p1", "at": [5, 5, 20]}, {"id": "p2", "at": [15, 5, 20]}],
               "curves": [{"id": "c3", "type": "line", "start": "p1", "end": "p2"}]}}),
    );
    doc
}

fn the_line() -> Value {
    json!({"spatial_sketch": "F3", "curves": ["c3"]})
}

fn curve_on_top(start: Option<Value>, end: Option<Value>) -> Value {
    let mut def = json!({"type": "curve_on_face", "face": on_top(),
                         "points": [[20, 10, 20], [30, 20, 20], [40, 30, 20]]});
    if let Some(start) = start {
        def["start"] = start;
    }
    if let Some(end) = end {
        def["end"] = end;
    }
    def
}

fn near(value: &Value, want: [f64; 3]) -> bool {
    value.as_array().is_some_and(|xyz| {
        xyz.len() == 3
            && xyz
                .iter()
                .zip(want)
                .all(|(v, w)| v.as_f64().is_some_and(|v| (v - w).abs() < 1e-9))
    })
}

#[test]
fn a_held_start_is_reported_at_the_line_end_it_meets() {
    let mut doc = block_and_line();
    let report = preview(
        &mut doc,
        json!({"cmd": "add_feature", "def": curve_on_top(
            Some(json!({"condition": "tangent", "curve": the_line()})), None)}),
    );
    let held = &report["curve_on_face"];
    // The line's end nearer the first point, not the point clicked at
    // (20, 10, 20); the free end left out.
    assert!(near(&held["start"], [15.0, 5.0, 20.0]), "{report}");
    assert!(held.get("end").is_none(), "{report}");
}

#[test]
fn a_held_end_is_reported_at_the_point_it_meets_also_in_an_edit() {
    let mut doc = block_and_line();
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": curve_on_top(None, None)}),
    );
    let uid = added["uid"].as_str().expect("a uid").to_owned();
    // Both ends free: nothing to report.
    let free = preview(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": uid, "def": curve_on_top(None, None)}),
    );
    assert!(free.get("curve_on_face").is_none(), "{free}");
    // The end held Coincident at the 3D sketch's point p1, edited as the
    // timeline's edit previews it: reported there, the start left out.
    let report = preview(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": uid, "def": curve_on_top(None,
            Some(json!({"condition": "coincident", "point": {"sketch": "F3", "point": "p1"}})))}),
    );
    let held = &report["curve_on_face"];
    assert!(near(&held["end"], [5.0, 5.0, 20.0]), "{report}");
    assert!(held.get("start").is_none(), "{report}");
}
