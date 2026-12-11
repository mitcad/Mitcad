// SPDX-License-Identifier: MIT
//! Export Face as DXF of a cylindrical or conical face (mitcad#4131) on
//! the mock kernel, whose developments the tests give it: the face laid
//! flat at its own size with its holes, at 1:1 from the origin on
//! `CUT_OUTER` and `CUT_INNER`, the same file each time; a face curved two
//! ways or one the kernel cannot lay flat refused in words before anything
//! is written, the design unchanged.

use std::f64::consts::{PI, TAU};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::profile::SegmentGeometry;
use mitcad_model::sheet::{BoundedCurve2, ParamSpan, SheetFaceDevelopment};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: f64 = 20.0;
const H: f64 = 50.0;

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

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn edge(geometry: SegmentGeometry) -> BoundedCurve2 {
    BoundedCurve2 {
        geometry,
        range: ParamSpan {
            first: 0.0,
            last: 1.0,
        },
    }
}

fn line(a: [f64; 2], b: [f64; 2]) -> BoundedCurve2 {
    edge(SegmentGeometry::Line { start: a, end: b })
}

fn arc(center: [f64; 2], radius: f64, from: f64, to: f64) -> BoundedCurve2 {
    edge(SegmentGeometry::Arc {
        center,
        radius,
        start_angle: from,
        end_angle: to,
    })
}

fn developed(edges: Vec<BoundedCurve2>, cone: bool) -> SheetFaceDevelopment {
    SheetFaceDevelopment {
        oblique: None,
        origin: [0.0; 3],
        axis: [0.0, 0.0, 1.0],
        radial_start: [1.0, 0.0, 0.0],
        angular_direction: [0.0, 1.0, 0.0],
        neutral_radius: if cone { 0.0 } else { R },
        half_angle: if cone { 0.6f64.asin() } else { 0.0 },
        turn: TAU,
        closed: true,
        inner_is_front: false,
        faces: vec![edges],
    }
}

/// A cylinder of radius 20 and 50 high (F1.b0, its round face F1:side0)
/// and a ball (F2.b0, F2:side0), on the mock kernel.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "cylinder",
               "plane": {"type": "origin", "plane": "xy"}, "center": [0, 0],
               "diameter": 2.0 * R, "height": H, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sphere",
               "plane": {"type": "origin", "plane": "xy"}, "center": [100, 0],
               "diameter": 20, "operation": "new_body"}}),
    );
    doc
}

fn path(dir: &std::path::Path, name: &str) -> String {
    dir.join(name).to_string_lossy().into_owned()
}

#[test]
fn a_full_wrap_lies_flat_at_its_size_opened_at_its_seam() {
    let mut doc = design();
    // 2 pi R wide, a hole of radius 5 across the seam: half of it at each
    // side of the outline.
    let w = TAU * R;
    doc.kernel().face_developments.borrow_mut().insert(
        "F1:side0".into(),
        developed(
            vec![
                line([0.0, 0.0], [w, 0.0]),
                line([w, 0.0], [w, 20.0]),
                arc([w, 25.0], 5.0, PI / 2.0, 1.5 * PI),
                line([w, 30.0], [w, H]),
                line([w, H], [0.0, H]),
                line([0.0, H], [0.0, 30.0]),
                arc([0.0, 25.0], 5.0, -PI / 2.0, PI / 2.0),
                line([0.0, 20.0], [0.0, 0.0]),
            ],
            false,
        ),
    );
    let dir = mitcad_model::testing::unique_temp_dir("face-dxf-curved");
    let first = path(&dir, "wrap.dxf");
    let written = command(
        &mut doc,
        json!({"cmd": "export_face_dxf", "body": "F1.b0", "face": "F1:side0", "path": first}),
    );
    assert_eq!(written["laid_flat"], true, "{written}");
    assert_eq!(written["face"], "F1:side0");
    assert_eq!(
        (written["outer"].as_u64(), written["inner"].as_u64()),
        (Some(1), Some(0))
    );
    assert!(
        near(written["width"].as_f64().unwrap(), w) && near(written["height"].as_f64().unwrap(), H),
        "{written}"
    );
    let back = mitcad_dxf::read_file(&first).unwrap();
    assert_eq!(back.units, mitcad_dxf::Units::Millimeters);
    let outer = back.on_layers(&["CUT_OUTER".to_owned()]);
    // Its six lines and the two halves of the hole, as arcs.
    assert_eq!(outer.entities.len(), 8);
    let arcs = outer
        .entities
        .iter()
        .filter(|e| matches!(e.geometry, mitcad_dxf::Geometry::Arc { .. }))
        .count();
    assert_eq!(arcs, 2);
    let (min, max) = outer.bounds().unwrap();
    assert!(
        near(min.x, 0.0) && near(min.y, 0.0) && near(max.x, w) && near(max.y, H),
        "{min:?} {max:?}"
    );
    // The same file again.
    let again = path(&dir, "again.dxf");
    command(
        &mut doc,
        json!({"cmd": "export_face_dxf", "body": "F1.b0", "face": "F1:side0", "path": again}),
    );
    assert_eq!(
        std::fs::read(&first).unwrap(),
        std::fs::read(&again).unwrap()
    );
    // Nothing is added to the design.
    let drawings: Value =
        serde_json::from_str(&doc.query(r#"{"query": "drawings"}"#).unwrap()).unwrap();
    assert_eq!(drawings, json!([]));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_cone_frustum_lies_flat_as_its_sector_with_its_hole() {
    let mut doc = design();
    // Radii 30 and 60, half angle asin 0.6: the arcs 50 and 100 about the
    // apex over 1.2 pi; a round hole of radius 4 inside.
    let phi = 1.2 * PI;
    let (c, s) = (phi.cos(), phi.sin());
    let at = [75.0 * (phi / 2.0).cos(), 75.0 * (phi / 2.0).sin()];
    doc.kernel().face_developments.borrow_mut().insert(
        "F1:side0".into(),
        developed(
            vec![
                line([50.0, 0.0], [100.0, 0.0]),
                arc([0.0, 0.0], 100.0, 0.0, phi),
                line([100.0 * c, 100.0 * s], [50.0 * c, 50.0 * s]),
                arc([0.0, 0.0], 50.0, 0.0, phi),
                edge(SegmentGeometry::Circle {
                    center: at,
                    radius: 4.0,
                    start: 0.0,
                }),
            ],
            true,
        ),
    );
    let dir = mitcad_model::testing::unique_temp_dir("face-dxf-cone");
    let file = path(&dir, "cone.dxf");
    let written = command(
        &mut doc,
        json!({"cmd": "export_face_dxf", "body": "F1.b0", "face": "F1:side0", "path": file}),
    );
    assert_eq!(
        (written["outer"].as_u64(), written["inner"].as_u64()),
        (Some(1), Some(1)),
        "{written}"
    );
    let back = mitcad_dxf::read_file(&file).unwrap();
    let mut lengths: Vec<f64> = back
        .on_layers(&["CUT_OUTER".to_owned()])
        .entities
        .iter()
        .filter_map(|e| match &e.geometry {
            mitcad_dxf::Geometry::Arc {
                radius,
                start_angle,
                end_angle,
                ..
            } => Some(radius * (end_angle - start_angle)),
            _ => None,
        })
        .collect();
    lengths.sort_by(f64::total_cmp);
    // As long as the cone's circles: 2 pi 30 and 2 pi 60.
    assert_eq!(lengths.len(), 2, "{lengths:?}");
    assert!(
        (lengths[0] - 60.0 * PI).abs() < 1e-6 && (lengths[1] - 120.0 * PI).abs() < 1e-6,
        "{lengths:?}"
    );
    let inner = back.on_layers(&["CUT_INNER".to_owned()]);
    assert_eq!(inner.entities.len(), 1);
    assert!(matches!(
        inner.entities[0].geometry,
        mitcad_dxf::Geometry::Circle { radius, .. } if near(radius, 4.0)
    ));
    let (min, _) = back.bounds().unwrap();
    assert!(near(min.x, 0.0) && near(min.y, 0.0), "{min:?}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_face_that_does_not_lie_flat_is_refused_in_words_and_nothing_written() {
    let mut doc = design();
    // The ball's face bends two ways.
    doc.kernel()
        .face_bendings
        .borrow_mut()
        .insert("F2:side0".into(), 0.01);
    let dir = mitcad_model::testing::unique_temp_dir("face-dxf-refused");
    let ball = path(&dir, "ball.dxf");
    let error = refused(
        &mut doc,
        json!({"cmd": "export_face_dxf", "body": "F2.b0", "face": "F2:side0", "path": ball}),
    );
    // In words for the person; the face its place, painted on hover.
    let words = mitcad_model::notice::user_message(&error);
    assert!(words.contains("curved two ways"), "{words}");
    assert!(!words.contains("F2"), "no names: {words}");
    let places = mitcad_model::notice::FeatureError::from_text(&error).places;
    assert_eq!(
        places,
        vec![mitcad_model::notice::NoticePlace::Face {
            body: Some("F2.b0".into()),
            name: "F2:side0".into(),
        }],
        "{error}"
    );
    assert!(!std::path::Path::new(&ball).exists());
    // A face the kernel cannot lay flat says why.
    let side = path(&dir, "side.dxf");
    let error = refused(
        &mut doc,
        json!({"cmd": "export_face_dxf", "body": "F1.b0", "face": "F1:side0", "path": side}),
    );
    assert!(error.contains("cannot be laid flat"), "{error}");
    assert!(error.contains("not a cylinder or a cone"), "{error}");
    assert!(!std::path::Path::new(&side).exists());
    let drawings: Value =
        serde_json::from_str(&doc.query(r#"{"query": "drawings"}"#).unwrap()).unwrap();
    assert_eq!(drawings, json!([]));
    std::fs::remove_dir_all(&dir).ok();
}
