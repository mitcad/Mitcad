// SPDX-License-Identifier: MIT
//! A drawing inserted into a new sketch keeps its curves after Finish
//! Sketch (mitcad#4682, GitHub mitcad/Mitcad#1611), with the mock kernel,
//! in a new Hybrid design and a new Component design.
//!
//! The reported steps as the application runs them: `sketch.create`,
//! `sketch.import_dxf` with the drawing's lower left corner at a point,
//! then Finish Sketch's `merge_undo` down to before the sketch and
//! `recompute`, and the sketch edited again. The drawing has a closed
//! polyline with bulges, an arc, a circle, a chain of Bézier pieces
//! written as one spline (each piece with its own end control points, so
//! that its inner knots are there `degree + 1` times), a spline whose
//! pieces do not meet, and a fit point spline with one fit point twice.
//!
//! After the finish the sketch evaluates, the `sketch` query solves it and
//! gives every curve's geometry (what the view draws), every spline with
//! knots the geometry kernel builds (its inner knots at most `degree`
//! times, its end knots at most `degree + 1` times: the view draws a
//! sketch's curves with the kernel), and the polyline bounds a profile;
//! the same after the sketch is edited again.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::expr::LengthUnit;
use mitcad_model::policy::DesignPreset;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn depth(doc: &Document<MockKernel>) -> u64 {
    query(doc, json!({"query": "document"}))["undo_depth"]
        .as_u64()
        .unwrap()
}

/// DXF text of one ENTITIES section with these group codes and values.
fn dxf(groups: &[(i32, String)]) -> String {
    let mut text = String::from("0\nSECTION\n2\nENTITIES\n");
    for (code, value) in groups {
        text.push_str(&format!("{code}\n{value}\n"));
    }
    text.push_str("0\nENDSEC\n0\nEOF\n");
    text
}

fn group(code: i32, value: impl ToString) -> (i32, String) {
    (code, value.to_string())
}

/// A spline by control points of degree 3.
fn spline(groups: &mut Vec<(i32, String)>, knots: &[f64], control: &[[f64; 2]]) {
    groups.extend([
        group(0, "SPLINE"),
        group(8, "0"),
        group(70, 8),
        group(71, 3),
        group(72, knots.len()),
        group(73, control.len()),
    ]);
    for k in knots {
        groups.push(group(40, k));
    }
    for [x, y] in control {
        groups.extend([group(10, x), group(20, y), group(30, 0)]);
    }
}

/// The reported kinds of curve, as an outline program writes them.
fn write_drawing(path: &Path) {
    let mut g: Vec<(i32, String)> = Vec::new();
    // A closed outline with two bulged segments.
    g.extend([
        group(0, "LWPOLYLINE"),
        group(8, "0"),
        group(90, 4),
        group(70, 1),
    ]);
    for (x, y, bulge) in [
        (0.0, 0.0, 0.0),
        (40.0, 0.0, 0.4),
        (40.0, 30.0, 0.0),
        (0.0, 30.0, -0.3),
    ] {
        g.extend([group(10, x), group(20, y), group(42, bulge)]);
    }
    g.extend([
        group(0, "ARC"),
        group(8, "0"),
        group(10, 60),
        group(20, 10),
        group(30, 0),
        group(40, 5),
        group(50, 0),
        group(51, 180),
    ]);
    g.extend([
        group(0, "CIRCLE"),
        group(8, "0"),
        group(10, 20),
        group(20, 15),
        group(30, 0),
        group(40, 4),
    ]);
    let chain = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0];
    // Two Bézier pieces that meet.
    spline(
        &mut g,
        &chain,
        &[
            [0.0, 40.0],
            [5.0, 50.0],
            [10.0, 50.0],
            [15.0, 40.0],
            [15.0, 40.0],
            [20.0, 30.0],
            [25.0, 30.0],
            [30.0, 40.0],
        ],
    );
    // Two that do not.
    spline(
        &mut g,
        &chain,
        &[
            [40.0, 40.0],
            [45.0, 50.0],
            [50.0, 50.0],
            [55.0, 40.0],
            [56.0, 41.0],
            [60.0, 30.0],
            [65.0, 30.0],
            [70.0, 40.0],
        ],
    );
    // Fit points, one twice.
    g.extend([
        group(0, "SPLINE"),
        group(8, "0"),
        group(70, 8),
        group(71, 3),
        group(74, 4),
    ]);
    for [x, y] in [[0.0, 60.0], [10.0, 70.0], [10.0, 70.0], [20.0, 60.0]] {
        g.extend([group(11, x), group(21, y), group(31, 0)]);
    }
    std::fs::write(path, dxf(&g)).unwrap();
}

/// Whether the geometry kernel builds a spline with these knots (as OCCT's
/// `BSplCLib::NbPoles` counts them).
fn kernel_takes(degree: usize, knots: &[f64]) -> bool {
    let mut runs: Vec<usize> = Vec::new();
    let mut i = 0;
    while i < knots.len() {
        let run = knots[i..].iter().take_while(|k| **k == knots[i]).count();
        runs.push(run);
        i += run;
    }
    let last = runs.len() - 1;
    knots.windows(2).all(|w| w[0] <= w[1])
        && runs.iter().enumerate().all(|(j, m)| {
            *m <= if j == 0 || j == last {
                degree + 1
            } else {
                degree
            }
        })
}

/// The sketch as the view and sketch mode read it: solved, every curve
/// with its geometry, every spline one the kernel builds, at least one
/// profile. Returns how many curves it has.
fn shown_curves(doc: &Document<MockKernel>, sketch: &str) -> usize {
    let answer = query(doc, json!({"query": "sketch", "uid": sketch}));
    assert_eq!(answer["solved"], true, "{}", answer["error"]);
    assert!(answer["error"].is_null(), "{}", answer["error"]);
    let curves: Vec<&Value> = answer["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] != "point")
        .collect();
    for curve in &curves {
        let geometry = &curve["geometry"];
        assert!(
            geometry.as_object().is_some_and(|g| !g.is_empty()),
            "{curve} has no geometry to draw"
        );
        if let Some(knots) = geometry["knots"].as_array() {
            let knots: Vec<f64> = knots.iter().map(|k| k.as_f64().unwrap()).collect();
            let degree = geometry["degree"].as_u64().unwrap() as usize;
            assert!(kernel_takes(degree, &knots), "{curve}");
        }
    }
    assert!(
        !answer["regions"].as_array().unwrap().is_empty(),
        "the outline bounds a profile"
    );
    curves.len()
}

/// Whether the timeline has the feature evaluated (with or without
/// warnings).
fn evaluated(doc: &Document<MockKernel>, uid: &str) -> bool {
    let timeline = query(doc, json!({"query": "timeline"}));
    let status = timeline["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid)
        .map(|f| f["status"].clone())
        .unwrap_or_else(|| panic!("no {uid} in the timeline: {timeline}"));
    status == "ok" || status == "warning"
}

/// The reported steps in a new design of `preset`.
fn insert_and_finish(preset: DesignPreset, path: &str) {
    let mut doc =
        Document::new_design_from_preset(MockKernel::default(), LengthUnit::Millimetre, preset);
    let before = depth(&doc);
    let created = command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let sketch = created["uid"].as_str().unwrap().to_owned();
    // Lower left corner: the drawing's lower left corner (0, 0) at a point.
    let inserted = command(
        &mut doc,
        json!({"cmd": "sketch.import_dxf", "sketch": sketch, "path": path, "unit": "mm",
               "at": [12.5, 7.5]}),
    );
    // Nothing left out.
    assert!(
        !inserted["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w.as_str().is_some_and(|w| w.starts_with("entity "))),
        "{inserted}"
    );
    // The outline's 2 lines and 2 arcs, the arc, the circle, the chain as
    // one spline, the other as two, the fit point spline.
    assert_eq!(inserted["curves"], 10, "{inserted}");
    let while_edited = shown_curves(&doc, &sketch);
    assert_eq!(while_edited, 10);
    // Finish Sketch: one undo step with the creation, then a recompute.
    command(
        &mut doc,
        json!({"cmd": "merge_undo", "depth": before, "label": "Add Sketch1"}),
    );
    command(&mut doc, json!({"cmd": "recompute"}));
    assert_eq!(depth(&doc), before + 1);
    assert!(evaluated(&doc, &sketch));
    assert_eq!(shown_curves(&doc, &sketch), 10, "after Finish Sketch");
    // Edited again, and finished again.
    command(
        &mut doc,
        json!({"cmd": "sketch.add_point", "sketch": sketch, "at": [100.0, 100.0]}),
    );
    command(&mut doc, json!({"cmd": "recompute"}));
    assert!(evaluated(&doc, &sketch));
    assert_eq!(
        shown_curves(&doc, &sketch),
        10,
        "after the sketch was edited again"
    );
}

#[test]
fn an_inserted_drawing_keeps_its_curves_after_finish_sketch() {
    let dir = unique_temp_dir("4682-dxf-finish");
    let path = dir.join("outline.dxf");
    write_drawing(&path);
    let path = path.to_str().unwrap().to_owned();
    insert_and_finish(DesignPreset::Hybrid, &path);
    insert_and_finish(DesignPreset::Component, &path);
    remove_temp(&dir);
}
