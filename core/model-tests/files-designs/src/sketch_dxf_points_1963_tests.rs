// SPDX-License-Identifier: MIT

use serde_json::{Value, json};

use mitcad_dxf::{Geometry, Point2};
use mitcad_model::Document;
use mitcad_model::test_support::block;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() <= 1e-6 && (a[1] - b[1]).abs() <= 1e-6
}

/// The POINT entities of a DXF file: their layers and places.
fn points_of(path: &str) -> Vec<(String, [f64; 2])> {
    mitcad_dxf::read_file(path)
        .unwrap()
        .entities
        .iter()
        .filter_map(|e| match e.geometry {
            Geometry::Point(Point2 { x, y }) => Some((e.layer.clone(), [x, y])),
            _ => None,
        })
        .collect()
}

/// Whether `found` holds the places of `expected`, each once, on `layer`.
fn same_points(found: &[(String, [f64; 2])], layer: &str, expected: &[[f64; 2]]) -> bool {
    found.len() == expected.len()
        && found.iter().all(|(l, _)| l == layer)
        && expected
            .iter()
            .all(|at| found.iter().filter(|(_, p)| near(*p, *at)).count() == 1)
}

#[test]
fn a_sketch_s_free_points_are_written_as_points_unless_left_out() {
    let mut b = block();
    // Two free points (hole marks), and the sketch's x axis, which makes
    // its origin point and the axis's far end: neither is written.
    for at in [[15.0, 10.0], [45.0, 30.0]] {
        command(
            &mut b.doc,
            json!({"cmd": "sketch.add_point", "sketch": "F1", "at": at}),
        );
    }
    command(
        &mut b.doc,
        json!({"cmd": "sketch.axis", "sketch": "F1", "axis": "x"}),
    );
    let dir = unique_temp_dir("1963-sketch-points");
    let path = dir.join("sketch.dxf").to_str().unwrap().to_owned();

    // By default: the rectangle's four lines and the two points.
    let result = command(
        &mut b.doc,
        json!({"cmd": "export_sketch", "sketch": "Sketch1", "path": path}),
    );
    assert_eq!(result["entities"], 6, "{result}");
    assert_eq!(result["points"], true, "{result}");
    let found = points_of(&path);
    assert!(
        same_points(&found, "POINTS", &[[15.0, 10.0], [45.0, 30.0]]),
        "{found:?}"
    );
    // The lines stay on the layer 0, the points do not join them.
    let drawing = mitcad_dxf::read_file(&path).unwrap();
    assert_eq!(
        drawing
            .entities
            .iter()
            .filter(|e| e.layer == "0" && matches!(e.geometry, Geometry::Line { .. }))
            .count(),
        4
    );

    // Construction geometry does not change the points written (the axis's
    // line is never written).
    let result = command(
        &mut b.doc,
        json!({"cmd": "export_sketch", "sketch": "Sketch1", "path": path,
               "construction": true}),
    );
    assert_eq!(result["entities"], 6, "{result}");
    assert_eq!(points_of(&path).len(), 2);

    // In inches, each point where the sketch has it in that unit.
    let result = command(
        &mut b.doc,
        json!({"cmd": "export_sketch", "sketch": "Sketch1", "path": path, "units": "in"}),
    );
    assert_eq!(result["units"], "in", "{result}");
    let found = points_of(&path);
    assert!(
        same_points(
            &found,
            "POINTS",
            &[[15.0 / 25.4, 10.0 / 25.4], [45.0 / 25.4, 30.0 / 25.4]]
        ),
        "{found:?}"
    );

    // Left out.
    let result = command(
        &mut b.doc,
        json!({"cmd": "export_sketch", "sketch": "Sketch1", "path": path, "points": false}),
    );
    assert_eq!(result["entities"], 4, "{result}");
    assert_eq!(result["points"], false, "{result}");
    assert!(points_of(&path).is_empty());

    // Only true or false.
    assert!(
        b.doc
            .command(
                &json!({"cmd": "export_sketch", "sketch": "Sketch1", "path": path, "points": "no"})
                    .to_string(),
            )
            .is_err()
    );
    remove_temp(&dir);
}
