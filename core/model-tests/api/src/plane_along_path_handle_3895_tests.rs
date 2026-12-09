// SPDX-License-Identifier: MIT
//! Where Plane Along Path's plane stands on its path, for the Distance
//! handle that drags it along the path (mitcad#3895, GitHub
//! mitcad/Mitcad#1195): the preview's `path_limits` give `at`, how far
//! along the path the plane is in mm (the Distance times the length, or the
//! Length with Physical Distance), and `tangent`, the path's unit tangent
//! there, the way the Distance grows, whatever Reverse Normal does to the
//! plane's normal; in an edit's preview too.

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

fn plane(path: &Value, distance: f64, physical: bool, flip: bool) -> Value {
    let mut definition = json!({"type": "along_path", "path": path, "distance": distance});
    if physical {
        definition["physical"] = json!(true);
    }
    let mut def = json!({"type": "construction_plane", "definition": definition});
    if flip {
        def["flip"] = json!(true);
    }
    def
}

fn point(value: &Value) -> [f64; 3] {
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

/// The plane's origin and normal, and where the limits say it stands:
/// (origin, normal, at, tangent).
fn standing(report: &Value) -> ([f64; 3], [f64; 3], f64, [f64; 3]) {
    let datum = &report["datum"];
    assert_eq!(datum["type"], "plane", "{report}");
    let limits = &report["path_limits"];
    assert!(limits.is_object(), "no path_limits in {report}");
    (
        point(&datum["origin"]),
        point(&datum["normal"]),
        limits["at"]
            .as_f64()
            .unwrap_or_else(|| panic!("no at in {limits}")),
        point(&limits["tangent"]),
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

fn add_preview(
    doc: &mut Document<MockKernel>,
    path: &Value,
    distance: f64,
    physical: bool,
    flip: bool,
) -> Value {
    preview(
        doc,
        json!({"cmd": "add_feature", "def": plane(path, distance, physical, flip)}),
    )
}

#[test]
fn the_plane_is_reported_where_it_stands_along_the_path() {
    let mut doc = design();
    let chain = json!({"sketch": "F1", "curves": ["c1", "c4"]});

    // A quarter: 25 mm along c1, going along +X.
    let (origin, normal, at, tangent) =
        standing(&add_preview(&mut doc, &chain, 0.25, false, false));
    assert!((at - 25.0).abs() < 1e-9, "{at}");
    assert_near(origin, [25.0, 0.0, 0.0], "Distance 0.25");
    assert_near(tangent, [1.0, 0.0, 0.0], "along c1");
    assert_near(normal, tangent, "the normal before Reverse Normal");

    // Past the corner: 80 mm, 20 mm up c4.
    let (origin, _, at, tangent) = standing(&add_preview(&mut doc, &chain, 0.8, false, false));
    assert!((at - 80.0).abs() < 1e-9, "{at}");
    assert_near(origin, [60.0, 20.0, 0.0], "Distance 0.8");
    assert_near(tangent, [0.0, 1.0, 0.0], "up c4");

    // Physical Distance: the Length itself.
    let (origin, _, at, tangent) = standing(&add_preview(&mut doc, &chain, 70.0, true, false));
    assert!((at - 70.0).abs() < 1e-9, "{at}");
    assert_near(origin, [60.0, 10.0, 0.0], "Length 70");
    assert_near(tangent, [0.0, 1.0, 0.0], "up c4");
}

#[test]
fn reverse_normal_turns_the_normal_and_not_the_tangent() {
    let mut doc = design();
    let chain = json!({"sketch": "F1", "curves": ["c1", "c4"]});
    let (origin, normal, at, tangent) = standing(&add_preview(&mut doc, &chain, 0.25, false, true));
    assert!((at - 25.0).abs() < 1e-9, "{at}");
    assert_near(origin, [25.0, 0.0, 0.0], "Distance 0.25, Reverse Normal");
    assert_near(tangent, [1.0, 0.0, 0.0], "the way the Distance grows");
    assert_near(normal, [-1.0, 0.0, 0.0], "the normal reversed");
}

#[test]
fn a_reversed_path_grows_from_its_other_end() {
    let mut doc = design();
    let reversed = json!({"sketch": "F1", "curves": ["c1", "c4"], "reversed": true});
    let (origin, _, at, tangent) = standing(&add_preview(&mut doc, &reversed, 0.25, false, false));
    assert!((at - 25.0).abs() < 1e-9, "{at}");
    assert_near(origin, [60.0, 15.0, 0.0], "25 mm down c4");
    assert_near(tangent, [0.0, -1.0, 0.0], "down c4");
}

#[test]
fn an_edited_plane_is_reported_where_it_stands() {
    let mut doc = design();
    let chain = json!({"sketch": "F1", "curves": ["c1", "c4"]});
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": plane(&chain, 0.25, false, false)}),
    );
    let report = preview(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": plane(&chain, 0.9, false, false)}),
    );
    let (origin, _, at, tangent) = standing(&report);
    assert!((at - 90.0).abs() < 1e-9, "{at}");
    assert_near(origin, [60.0, 30.0, 0.0], "Distance 0.9");
    assert_near(tangent, [0.0, 1.0, 0.0], "up c4");
}
