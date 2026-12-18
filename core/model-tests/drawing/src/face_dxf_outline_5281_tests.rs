// SPDX-License-Identifier: MIT
//! Export Face as DXF's Outline (mitcad#5281, GitHub mitcad/Mitcad#1569)
//! on the mock kernel, whose projections are the bodies' boxes and whose
//! face boundaries the tests give: the same faces written as the body's
//! outline along them (the default, `outline` left out or `body`) and as
//! the face alone (`outline: "face"`), at 1:1 from the origin, read back
//! from the file: a top with a rounded corner and a hole (its lines on
//! `CUT_OUTER` with the arc, the hole's circle on `CUT_INNER`), a side
//! parallel to z, and the same top in a turned occurrence; the design
//! unchanged; a face that is gone or whose edges do not close refused in
//! words before anything is written. The tilted faces of the reported
//! designs are covered through OCCT by `cli.face_dxf_outline`.

use std::f64::consts::FRAC_PI_2;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn line(a: [f64; 3], b: [f64; 3]) -> Curve3 {
    Curve3::Line { start: a, end: b }
}

fn circle(center: [f64; 3], radius: f64, from: f64, to: f64, closed: bool) -> Curve3 {
    Curve3::Conic {
        center,
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: radius,
        minor: radius,
        start: from,
        end: to,
        closed,
    }
}

/// The face's boundary as the kernel gives it.
fn give_boundary(doc: &Document<MockKernel>, face: &str, curves: Vec<Curve3>) {
    let edge: mitcad_model::EdgeName = "E{F1:top|F1:side0}".parse().unwrap();
    doc.kernel().face_boundaries.borrow_mut().insert(
        face.to_owned(),
        curves.into_iter().map(|c| (edge.clone(), c)).collect(),
    );
}

/// A top face smaller than the body seen along it: 20..80 by 10..50 at
/// `z`, its corner at (80, 50) rounded by 5, a hole of radius 8 at
/// (50, 30); its edges in another order, some reversed.
fn rounded_top(z: f64) -> Vec<Curve3> {
    let p = |x: f64, y: f64| [x, y, z];
    vec![
        circle(p(50.0, 30.0), 8.0, 0.0, std::f64::consts::TAU, true),
        line(p(75.0, 50.0), p(20.0, 50.0)),
        line(p(80.0, 10.0), p(20.0, 10.0)),
        circle(p(75.0, 45.0), 5.0, 0.0, FRAC_PI_2, false),
        line(p(80.0, 10.0), p(80.0, 45.0)),
        line(p(20.0, 10.0), p(20.0, 50.0)),
    ]
}

/// A plate 100 x 60 x 3 (F1.b0) at (20, 10), a box whose faces the mock
/// kernel measures; its top's and its side's (x = 120) boundaries given.
fn plate() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [20, 10],
               "length": 100, "width": 60, "height": 3, "operation": "new_body"}}),
    );
    give_boundary(&doc, "F1:top", rounded_top(3.0));
    // The side at x = 120 with its upper corner at y = 70 cut off.
    let p = |y: f64, z: f64| [120.0, y, z];
    give_boundary(
        &doc,
        "F1:side1",
        vec![
            line(p(10.0, 0.0), p(70.0, 0.0)),
            line(p(70.0, 0.0), p(70.0, 1.5)),
            line(p(70.0, 1.5), p(68.5, 3.0)),
            line(p(68.5, 3.0), p(10.0, 3.0)),
            line(p(10.0, 3.0), p(10.0, 0.0)),
        ],
    );
    doc
}

/// What a file holds on a layer: its lines, arcs and circles, each as
/// (kind, centre or start, radius or end).
#[derive(Debug, Default)]
struct Layer {
    lines: Vec<([f64; 2], [f64; 2])>,
    arcs: Vec<([f64; 2], f64)>,
    circles: Vec<([f64; 2], f64)>,
    others: usize,
}

fn layer(path: &str, name: &str) -> Layer {
    let back = mitcad_dxf::read_file(path).unwrap();
    assert_eq!(back.units, mitcad_dxf::Units::Millimeters);
    let mut out = Layer::default();
    for entity in &back.on_layers(&[name.to_owned()]).entities {
        match &entity.geometry {
            mitcad_dxf::Geometry::Line { start, end } => {
                out.lines.push(([start.x, start.y], [end.x, end.y]));
            }
            mitcad_dxf::Geometry::Arc { center, radius, .. } => {
                out.arcs.push(([center.x, center.y], *radius));
            }
            mitcad_dxf::Geometry::Circle { center, radius } => {
                out.circles.push(([center.x, center.y], *radius));
            }
            _ => out.others += 1,
        }
    }
    out
}

fn bounds(path: &str) -> ([f64; 2], [f64; 2]) {
    let back = mitcad_dxf::read_file(path).unwrap();
    let cut = back.on_layers(&["CUT_OUTER".to_owned(), "CUT_INNER".to_owned()]);
    let (min, max) = cut.bounds().unwrap();
    ([min.x, min.y], [max.x, max.y])
}

fn size(written: &Value) -> (f64, f64) {
    (
        written["width"].as_f64().unwrap(),
        written["height"].as_f64().unwrap(),
    )
}

#[test]
fn a_flat_face_writes_the_body_along_it_by_default_and_its_own_outline_alone() {
    let mut doc = plate();
    let dir = mitcad_model::testing::unique_temp_dir("face-dxf-outline");
    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
    let bodies = query(&doc, json!({"query": "bodies"}));

    // The default and `body`: the whole plate, 100 x 60, as before.
    for (name, outline) in [("body.dxf", None), ("body-named.dxf", Some("body"))] {
        let mut sent = json!({"cmd": "export_face_dxf", "body": "F1.b0", "face": "F1:top",
                              "path": path(name)});
        if let Some(outline) = outline {
            sent["outline"] = json!(outline);
        }
        let written = command(&mut doc, sent);
        assert_eq!(written["outline"], "body", "{written}");
        assert_eq!(written["laid_flat"], false);
        let (w, h) = size(&written);
        assert!(near(w, 100.0) && near(h, 60.0), "{written}");
        let outer = layer(&path(name), "CUT_OUTER");
        assert_eq!((outer.lines.len(), outer.arcs.len()), (4, 0), "{outer:?}");
        assert!(layer(&path(name), "CUT_INNER").circles.is_empty());
    }

    // This face only: its own lines and arc on CUT_OUTER, its hole on
    // CUT_INNER, 60 x 40 from the origin.
    let written = command(
        &mut doc,
        json!({"cmd": "export_face_dxf", "body": "F1.b0", "face": "F1:top", "outline": "face",
               "path": path("face.dxf"), "units": "mm"}),
    );
    assert_eq!(written["outline"], "face", "{written}");
    assert_eq!(written["face"], "F1:top");
    assert_eq!(written["laid_flat"], false);
    assert_eq!(
        (written["outer"].as_u64(), written["inner"].as_u64()),
        (Some(1), Some(1))
    );
    let (w, h) = size(&written);
    assert!(near(w, 60.0) && near(h, 40.0), "{written}");
    let outer = layer(&path("face.dxf"), "CUT_OUTER");
    assert_eq!(
        (
            outer.lines.len(),
            outer.arcs.len(),
            outer.circles.len(),
            outer.others
        ),
        (4, 1, 0, 0),
        "{outer:?}"
    );
    let (center, radius) = outer.arcs[0];
    assert!(near(center[0], 55.0) && near(center[1], 35.0) && near(radius, 5.0));
    let inner = layer(&path("face.dxf"), "CUT_INNER");
    assert_eq!(
        (inner.lines.len(), inner.circles.len()),
        (0, 1),
        "{inner:?}"
    );
    let (center, radius) = inner.circles[0];
    assert!(near(center[0], 30.0) && near(center[1], 20.0) && near(radius, 8.0));
    let (lo, hi) = bounds(&path("face.dxf"));
    assert!(
        near(lo[0], 0.0) && near(lo[1], 0.0) && near(hi[0], 60.0) && near(hi[1], 40.0),
        "{lo:?} {hi:?}"
    );

    // A side, parallel to z: the body along it is the 60 x 3 rectangle,
    // the face alone its five edges.
    let written = command(
        &mut doc,
        json!({"cmd": "export_face_dxf", "body": "F1.b0", "face": "F1:side1",
               "path": path("side-body.dxf")}),
    );
    assert_eq!(layer(&path("side-body.dxf"), "CUT_OUTER").lines.len(), 4);
    let (w, h) = size(&written);
    assert!(near(w.min(h), 3.0) && near(w.max(h), 60.0), "{written}");
    let written = command(
        &mut doc,
        json!({"cmd": "export_face_dxf", "body": "F1.b0", "face": "F1:side1", "outline": "face",
               "path": path("side-face.dxf")}),
    );
    let (w, h) = size(&written);
    assert!(near(w, 60.0) && near(h, 3.0), "{written}");
    assert_eq!(layer(&path("side-face.dxf"), "CUT_OUTER").lines.len(), 5);

    // Nothing of the design changed: no drawing, the same bodies.
    assert_eq!(query(&doc, json!({"query": "drawings"})), json!([]));
    assert_eq!(query(&doc, json!({"query": "bodies"})), bodies);
}

#[test]
fn the_face_alone_is_written_as_its_occurrence_places_it() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    // A quarter turn about z, then 200 along x: (x, y) to (200 - y, x).
    let occurrence = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Plate",
               "transform": {"translation": [200, 0, 0],
                             "rotation": {"axis": [0, 0, 1], "angle": "90 deg"}}}),
    )["occurrence"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [20, 10],
              "length": 100, "width": 60, "height": 3, "operation": "new_body"}},
            {"cmd": "activate_component", "component": "C0"},
        ]),
    );
    give_boundary(&doc, "F1:top", rounded_top(3.0));
    let dir = mitcad_model::testing::unique_temp_dir("face-dxf-outline-turned");
    let path = dir.join("turned.dxf").to_string_lossy().into_owned();
    let written = command(
        &mut doc,
        json!({"cmd": "export_face_dxf", "body": "F1.b0", "face": "F1:top", "outline": "face",
               "occurrence": occurrence, "path": path}),
    );
    // 40 wide and 60 high, the hole at (20, 30) and the corner's arc
    // about (5, 55).
    let (w, h) = size(&written);
    assert!(near(w, 40.0) && near(h, 60.0), "{written}");
    let inner = layer(&path, "CUT_INNER");
    assert_eq!(inner.circles.len(), 1, "{inner:?}");
    let (center, radius) = inner.circles[0];
    assert!(
        near(center[0], 20.0) && near(center[1], 30.0) && near(radius, 8.0),
        "{center:?}"
    );
    let outer = layer(&path, "CUT_OUTER");
    assert_eq!((outer.lines.len(), outer.arcs.len()), (4, 1), "{outer:?}");
    let (center, radius) = outer.arcs[0];
    assert!(
        near(center[0], 5.0) && near(center[1], 55.0) && near(radius, 5.0),
        "{center:?}"
    );
}

#[test]
fn a_face_that_is_gone_or_does_not_close_is_refused_before_anything_is_written() {
    let mut doc = plate();
    let dir = mitcad_model::testing::unique_temp_dir("face-dxf-outline-refused");
    let path = dir.join("none.dxf");
    let file = path.to_string_lossy().into_owned();
    // A face the body does not have.
    let error = refused(
        &mut doc,
        json!({"cmd": "export_face_dxf", "body": "F1.b0", "face": "F7:top", "outline": "face",
               "path": file}),
    );
    assert!(error.contains("F7:top"), "{error}");
    assert_eq!(
        mitcad_model::notice::user_message(&error),
        "The face is no longer on its body."
    );
    // Its edges do not close: one of the top's lines missing.
    let mut open = rounded_top(3.0);
    open.remove(1);
    give_boundary(&doc, "F1:top", open);
    let error = refused(
        &mut doc,
        json!({"cmd": "export_face_dxf", "body": "F1.b0", "face": "F1:top", "outline": "face",
               "path": file}),
    );
    assert_eq!(
        mitcad_model::notice::user_message(&error),
        "This face cannot be written alone: its edges do not close into loops."
    );
    // No edges at all.
    give_boundary(&doc, "F1:top", Vec::new());
    let error = refused(
        &mut doc,
        json!({"cmd": "export_face_dxf", "body": "F1.b0", "face": "F1:top", "outline": "face",
               "path": file}),
    );
    assert_eq!(
        mitcad_model::notice::user_message(&error),
        "This face cannot be written alone: it has no edges."
    );
    assert!(!path.exists(), "a file was written");
    // An outline the command does not know.
    let error = refused(
        &mut doc,
        json!({"cmd": "export_face_dxf", "body": "F1.b0", "face": "F1:top", "outline": "edges",
               "path": file}),
    );
    assert!(error.contains("edges"), "{error}");
}
