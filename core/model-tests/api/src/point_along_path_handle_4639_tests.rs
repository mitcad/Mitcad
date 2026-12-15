// SPDX-License-Identifier: MIT
//! Where Point Along Path's point stands on its path, for the Distance
//! arrow that drags it along the path and the markers at the path's ends
//! (mitcad#4639, GitHub mitcad/Mitcad#1524): the preview of a construction
//! point along a path reports `path_limits` as Plane Along Path's does
//! (`start`, `end`, `length`, `closed`, and `at`, how far along the path the
//! point is in mm, `tangent`, the path's unit tangent there); in an edit's
//! preview too. Points made otherwise report none, and the point's saved
//! definition has no new keys.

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

fn along(path: &Value, distance: f64, physical: bool) -> Value {
    let mut definition = json!({"type": "along_path", "path": path, "distance": distance});
    if physical {
        definition["physical"] = json!(true);
    }
    json!({"type": "construction_point", "definition": definition})
}

fn xyz(value: &Value) -> [f64; 3] {
    let array = value
        .as_array()
        .unwrap_or_else(|| panic!("{value} is no point"));
    assert_eq!(array.len(), 3, "{value}");
    std::array::from_fn(|i| array[i].as_f64().unwrap())
}

fn assert_near(actual: [f64; 3], expected: [f64; 3], what: &str) {
    assert!(
        (0..3).all(|i| (actual[i] - expected[i]).abs() < 1e-9),
        "{what}: {actual:?} is not {expected:?}"
    );
}

/// The point, and where the limits say it stands: (point, at, tangent).
fn standing(report: &Value) -> ([f64; 3], f64, [f64; 3]) {
    let datum = &report["datum"];
    assert_eq!(datum["type"], "point", "{report}");
    let limits = &report["path_limits"];
    assert!(limits.is_object(), "no path_limits in {report}");
    (
        xyz(&datum["point"]),
        limits["at"]
            .as_f64()
            .unwrap_or_else(|| panic!("no at in {limits}")),
        xyz(&limits["tangent"]),
    )
}

/// Sketch1 (F1) on XY with two lines joined at a corner: c1 from (0, 0) to
/// (60, 0) and c4 up to (60, 40), 100 mm together.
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
    doc
}

#[test]
fn the_point_is_reported_where_it_stands_along_the_path() {
    let mut doc = design();
    let chain = json!({"sketch": "F1", "curves": ["c1", "c4"]});

    // A quarter: 25 mm along c1, going along +X; the chain's ends and
    // length as Plane Along Path reports them.
    let report = preview(
        &mut doc,
        json!({"cmd": "add_feature", "def": along(&chain, 0.25, false)}),
    );
    let (point, at, tangent) = standing(&report);
    assert!((at - 25.0).abs() < 1e-9, "{at}");
    assert_near(point, [25.0, 0.0, 0.0], "Distance 0.25");
    assert_near(tangent, [1.0, 0.0, 0.0], "along c1");
    let limits = &report["path_limits"];
    assert_near(xyz(&limits["start"]), [0.0, 0.0, 0.0], "the chain's start");
    assert_near(xyz(&limits["end"]), [60.0, 40.0, 0.0], "the chain's end");
    assert!(
        (limits["length"].as_f64().unwrap() - 100.0).abs() < 1e-9,
        "{limits}"
    );
    assert_eq!(limits["closed"], false, "{limits}");

    // Past the corner: 80 mm, 20 mm up c4.
    let (point, at, tangent) = standing(&preview(
        &mut doc,
        json!({"cmd": "add_feature", "def": along(&chain, 0.8, false)}),
    ));
    assert!((at - 80.0).abs() < 1e-9, "{at}");
    assert_near(point, [60.0, 20.0, 0.0], "Distance 0.8");
    assert_near(tangent, [0.0, 1.0, 0.0], "up c4");

    // Physical Distance: the Length itself.
    let (point, at, tangent) = standing(&preview(
        &mut doc,
        json!({"cmd": "add_feature", "def": along(&chain, 70.0, true)}),
    ));
    assert!((at - 70.0).abs() < 1e-9, "{at}");
    assert_near(point, [60.0, 10.0, 0.0], "Length 70");
    assert_near(tangent, [0.0, 1.0, 0.0], "up c4");
}

#[test]
fn a_reversed_path_grows_from_its_other_end() {
    let mut doc = design();
    let reversed = json!({"sketch": "F1", "curves": ["c1", "c4"], "reversed": true});
    let (point, at, tangent) = standing(&preview(
        &mut doc,
        json!({"cmd": "add_feature", "def": along(&reversed, 0.25, false)}),
    ));
    assert!((at - 25.0).abs() < 1e-9, "{at}");
    assert_near(point, [60.0, 15.0, 0.0], "25 mm down c4");
    assert_near(tangent, [0.0, -1.0, 0.0], "down c4");
}

#[test]
fn an_edited_point_is_reported_where_it_stands_and_keeps_its_definition() {
    let mut doc = design();
    let chain = json!({"sketch": "F1", "curves": ["c1", "c4"]});
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": along(&chain, 0.25, false)}),
    );
    let report = preview(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": along(&chain, 0.9, false)}),
    );
    let (point, at, tangent) = standing(&report);
    assert!((at - 90.0).abs() < 1e-9, "{at}");
    assert_near(point, [60.0, 30.0, 0.0], "Distance 0.9");
    assert_near(tangent, [0.0, 1.0, 0.0], "up c4");

    // The point's definition is as it was given: no keys of the limits.
    let feature: Value = serde_json::from_str(
        &doc.query(&json!({"query": "feature", "uid": "F2"}).to_string())
            .unwrap(),
    )
    .unwrap();
    let definition = feature["def"]["definition"]
        .as_object()
        .unwrap_or_else(|| panic!("no definition in {feature}"));
    let mut keys: Vec<&str> = definition.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["distance", "path", "type"], "{feature}");
}

#[test]
fn points_made_otherwise_report_no_path_limits() {
    let mut doc = design();
    let report = preview(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_point",
               "definition": {"type": "coordinates", "frame": "origin", "x": 1, "y": 2, "z": 3}}}),
    );
    assert!(report.get("path_limits").is_none(), "{report}");
    let report = preview(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "coordinate_system",
               "origin": {"point": [10, 20, 30]}, "offset": 4, "angle": "90 deg"}}),
    );
    assert!(report.get("path_limits").is_none(), "{report}");
}
