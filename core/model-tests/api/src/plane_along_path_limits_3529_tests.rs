// SPDX-License-Identifier: MIT
//! Plane Along Path's path limits in its preview (mitcad#3529, GitHub
//! mitcad/Mitcad#1194): `path_limits` gives the path's points at Distance 0
//! and 1, resolved as the plane resolves the path (a chain's order, its
//! stored direction), its length and whether it closes; the plane previewed
//! at Distance 0 and 1 (or with Physical Distance at 0 and the length)
//! stands exactly there, also in the preview of an edit, and on a sketch
//! whose plane is not the design's XY plane. Another construction plane's
//! preview has none.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn preview(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let report: Value = serde_json::from_str(
        &doc.preview(&command.to_string())
            .unwrap_or_else(|e| panic!("{command}: {e}")),
    )
    .unwrap();
    assert_eq!(report["status"], "ok", "{command}: {report}");
    report
}

fn plane(path: &Value, distance: f64, physical: bool) -> Value {
    let mut definition = json!({"type": "along_path", "path": path, "distance": distance});
    if physical {
        definition["physical"] = json!(true);
    }
    json!({"type": "construction_plane", "definition": definition})
}

fn add_preview(
    doc: &mut Document<MockKernel>,
    path: &Value,
    distance: f64,
    physical: bool,
) -> Value {
    preview(
        doc,
        json!({"cmd": "add_feature", "def": plane(path, distance, physical)}),
    )
}

fn point(value: &Value) -> [f64; 3] {
    let array = value
        .as_array()
        .unwrap_or_else(|| panic!("{value} is no point"));
    assert_eq!(array.len(), 3, "{value}");
    std::array::from_fn(|i| array[i].as_f64().unwrap())
}

fn near(actual: [f64; 3], expected: [f64; 3]) -> bool {
    (0..3).all(|i| (actual[i] - expected[i]).abs() < 1e-9)
}

fn assert_near(actual: [f64; 3], expected: [f64; 3], what: &str) {
    assert!(
        near(actual, expected),
        "{what}: {actual:?} is not {expected:?}"
    );
}

/// The limits a preview reports: start, end, length, closed.
fn limits(report: &Value) -> ([f64; 3], [f64; 3], f64, bool) {
    let limits = &report["path_limits"];
    assert!(limits.is_object(), "no path_limits in {report}");
    (
        point(&limits["start"]),
        point(&limits["end"]),
        limits["length"].as_f64().unwrap(),
        limits["closed"].as_bool().unwrap(),
    )
}

/// The previewed plane's origin.
fn origin(report: &Value) -> [f64; 3] {
    assert_eq!(report["datum"]["type"], "plane", "{report}");
    point(&report["datum"]["origin"])
}

/// Sketch1 (F1) on XY with two lines joined at a corner, c1 from (0, 0) to
/// (60, 0) and c4 up to (60, 40) (a sketch numbers its curves and points
/// with one counter: a line its curve first, then its two points);
/// Sketch2 (F2) on XY with a circle c1 of
/// diameter 20 about (0, 100); Sketch3 (F3) on XZ with one line c1 from
/// (0, 0) to (30, 40) of the sketch.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [60, 0]}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [60, 0], "end": [60, 40]}),
    );
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F2", "center": [0, 100], "diameter": 20}),
    );
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xz"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F3", "start": [0, 0], "end": [30, 40]}),
    );
    doc
}

/// The limits match the plane at Distance 0 and 1, and with Physical
/// Distance at 0 and the reported length; the plane between them is
/// unchanged by the limits (Distance 0.5 halfway along).
fn assert_limits_match_the_plane(
    doc: &mut Document<MockKernel>,
    path: &Value,
) -> ([f64; 3], [f64; 3], f64, bool) {
    let report = add_preview(doc, path, 0.5, false);
    let found = limits(&report);
    let (start, end, length, _) = found;
    assert_near(
        origin(&add_preview(doc, path, 0.0, false)),
        start,
        "Distance 0",
    );
    assert_near(
        origin(&add_preview(doc, path, 1.0, false)),
        end,
        "Distance 1",
    );
    // Physical Distance: the same limits, at the lengths 0 and the whole.
    let physical = add_preview(doc, path, 0.0, true);
    assert_eq!(limits(&physical), found, "{physical}");
    assert_near(origin(&physical), start, "Length 0");
    assert_near(
        origin(&add_preview(doc, path, length, true)),
        end,
        "the whole length",
    );
    found
}

#[test]
fn a_chain_of_sketch_curves_is_marked_where_the_plane_reaches_its_ends() {
    let mut doc = design();
    let chain = json!({"sketch": "F1", "curves": ["c1", "c4"]});
    let (start, end, length, closed) = assert_limits_match_the_plane(&mut doc, &chain);
    // From the free end of the first listed curve, round the corner.
    assert_near(start, [0.0, 0.0, 0.0], "the chain's start");
    assert_near(end, [60.0, 40.0, 0.0], "the chain's end");
    assert!((length - 100.0).abs() < 1e-9, "{length}");
    assert!(!closed);
    // Halfway: 50 mm along c1.
    assert_near(
        origin(&add_preview(&mut doc, &chain, 0.5, false)),
        [50.0, 0.0, 0.0],
        "Distance 0.5",
    );

    // The chain listed the other way runs from c4's free end.
    let listed_back = json!({"sketch": "F1", "curves": ["c4", "c1"]});
    let (start, end, _, _) = assert_limits_match_the_plane(&mut doc, &listed_back);
    assert_near(start, [60.0, 40.0, 0.0], "listed back: start");
    assert_near(end, [0.0, 0.0, 0.0], "listed back: end");

    // The stored direction reversed: the ends swap.
    let reversed = json!({"sketch": "F1", "curves": ["c1", "c4"], "reversed": true});
    let (start, end, length, _) = assert_limits_match_the_plane(&mut doc, &reversed);
    assert_near(start, [60.0, 40.0, 0.0], "reversed: start");
    assert_near(end, [0.0, 0.0, 0.0], "reversed: end");
    assert!((length - 100.0).abs() < 1e-9, "{length}");

    // One sketch curve, and a fixed line.
    let one = json!({"sketch": "F1", "curve": "c4"});
    let (start, end, length, closed) = assert_limits_match_the_plane(&mut doc, &one);
    assert_near(start, [60.0, 0.0, 0.0], "c4's start");
    assert_near(end, [60.0, 40.0, 0.0], "c4's end");
    assert!((length - 40.0).abs() < 1e-9 && !closed, "{length} {closed}");
    let fixed = json!({"start": [0, 0, 5], "end": [0, 0, 25]});
    let (start, end, length, closed) = assert_limits_match_the_plane(&mut doc, &fixed);
    assert_near(start, [0.0, 0.0, 5.0], "the fixed line's start");
    assert_near(end, [0.0, 0.0, 25.0], "the fixed line's end");
    assert!((length - 20.0).abs() < 1e-9 && !closed, "{length} {closed}");
}

#[test]
fn a_closed_path_has_one_seam_and_its_whole_length() {
    let mut doc = design();
    let circle = json!({"sketch": "F2", "curve": "c1"});
    let (start, end, length, closed) = assert_limits_match_the_plane(&mut doc, &circle);
    assert!(closed, "the circle closes");
    assert_near(start, end, "the seam");
    assert!(
        (start[0].hypot(start[1] - 100.0) - 10.0).abs() < 1e-9,
        "{start:?}"
    );
    assert!(
        (length - 20.0 * std::f64::consts::PI).abs() < 1e-9,
        "{length}"
    );
}

#[test]
fn a_sketch_on_another_plane_is_marked_in_the_planes_coordinates() {
    let mut doc = design();
    let line = json!({"sketch": "F3", "curve": "c1"});
    let (start, end, length, closed) = assert_limits_match_the_plane(&mut doc, &line);
    assert!((length - 50.0).abs() < 1e-9 && !closed, "{length} {closed}");
    // Off the XY plane: the sketch's 30 x 40 line stands in the XZ plane.
    assert!(
        start[1].abs() < 1e-9 && end[1].abs() < 1e-9,
        "{start:?} {end:?}"
    );
    assert!((end[2].abs() - 40.0).abs() < 1e-9, "{end:?}");
}

#[test]
fn an_edited_plane_is_marked_as_its_new_path_runs() {
    let mut doc = design();
    let chain = json!({"sketch": "F1", "curves": ["c1", "c4"]});
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": plane(&chain, 0.25, false)}),
    );
    let uid = "F4";
    // Opened for edit as saved.
    let report = preview(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": uid, "def": plane(&chain, 0.25, false)}),
    );
    let (start, end, _, _) = limits(&report);
    assert_near(start, [0.0, 0.0, 0.0], "as saved: start");
    assert_near(end, [60.0, 40.0, 0.0], "as saved: end");
    // The path picked again the other way: the marks follow at once.
    let reversed = json!({"sketch": "F1", "curves": ["c1", "c4"], "reversed": true});
    let report = preview(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": uid, "def": plane(&reversed, 0.0, false)}),
    );
    let (start, end, _, _) = limits(&report);
    assert_near(start, [60.0, 40.0, 0.0], "repicked: start");
    assert_near(end, [0.0, 0.0, 0.0], "repicked: end");
    assert_near(origin(&report), start, "repicked: Distance 0");
}

#[test]
fn other_construction_planes_report_no_path_limits() {
    let mut doc = design();
    let report = preview(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 10}}}),
    );
    assert!(report.get("path_limits").is_none(), "{report}");
    let report = preview(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "normal_at_point",
                              "path": {"sketch": "F1", "curves": ["c1", "c4"]},
                              "point": {"point": [30, 5, 0]}}}}),
    );
    assert!(report.get("path_limits").is_none(), "{report}");
}
