// SPDX-License-Identifier: MIT
//! A sketch's curves in an IGES file (mitcad#3540, GitHub
//! mitcad/Mitcad#1163), with the mock kernel:
//!
//! - `export_sketch` to an `.igs` or `.iges` file hands the curves the DXF
//!   export writes to the kernel as free curves (`free_curves`), in sketch
//!   coordinates (z = 0), and writes them as one body named after the
//!   sketch, without placements, in the unit named, else the design's (mm
//!   for a unit IGES has not); construction curves only when asked for, no
//!   points. Another file type is refused in words.
//! - A whole-body Intersect section (`sketch.project` with `section` and a
//!   body, no source) exports to DXF and IGES alike, the same curves where
//!   the sketch has them; the body is left as it was, and an edit before
//!   the export is in the file.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::{ExportFormat, LengthUnit};
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::test_support::{block, extrude, num};
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn rejected(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string()).unwrap_err().to_string()
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(p, q)| (p - q).abs() <= 1e-9)
}

/// The lines of the last `free_curves` call, each with its ends sorted.
fn lines(doc: &Document<MockKernel>) -> Vec<[[f64; 3]; 2]> {
    let inputs = doc.kernel().free_curve_inputs.borrow();
    let mut out: Vec<[[f64; 3]; 2]> = inputs
        .last()
        .expect("free curves made")
        .iter()
        .filter_map(|c| match c {
            Curve3::Line { start, end } => {
                let mut ends = [*start, *end];
                ends.sort_by(|a, b| a.partial_cmp(b).unwrap());
                Some(ends)
            }
            _ => None,
        })
        .collect();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out
}

/// The rectangle's four sides from `(x0, y0)` to `(x1, y1)` at z = 0, as
/// [`lines`] sorts them.
fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<[[f64; 3]; 2]> {
    let p = |x: f64, y: f64| [x, y, 0.0];
    let mut out = vec![
        [p(x0, y0), p(x1, y0)],
        [p(x1, y0), p(x1, y1)],
        [p(x0, y1), p(x1, y1)],
        [p(x0, y0), p(x0, y1)],
    ];
    for ends in &mut out {
        ends.sort_by(|a, b| a.partial_cmp(b).unwrap());
    }
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out
}

fn same_lines(a: &[[[f64; 3]; 2]], b: &[[[f64; 3]; 2]]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(p, q)| near(p[0], q[0]) && near(p[1], q[1]))
}

#[test]
fn a_sketch_s_curves_go_to_an_iges_file_as_free_curves() {
    let mut b = block();
    // The block's 60 x 40 rectangle, a hole's circle inside it and a
    // construction line across it.
    command(
        &mut b.doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [30, 20], "diameter": 10}),
    );
    command(
        &mut b.doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [60, 40],
               "construction": true}),
    );
    let body = b.history(b.body);
    let dir = unique_temp_dir("3540-sketch-iges");
    let path = dir.join("sketch.igs").to_str().unwrap().to_owned();

    let result = command(
        &mut b.doc,
        json!({"cmd": "export_sketch", "sketch": "Sketch1", "path": path}),
    );
    assert_eq!(result["format"], "iges", "{result}");
    assert_eq!(result["curves"], 5, "{result}");
    assert_eq!(result["units"], "mm", "{result}");
    assert_eq!(result["construction"], false, "{result}");
    assert_eq!(result["points"], false, "{result}");
    // The outline and the hole, in sketch coordinates at z = 0; not the
    // construction line.
    assert!(
        same_lines(&lines(&b.doc), &rectangle(0.0, 0.0, 60.0, 40.0)),
        "{:?}",
        lines(&b.doc)
    );
    let circles: Vec<Curve3> = b.doc.kernel().free_curve_inputs.borrow()[0]
        .iter()
        .filter(|c| matches!(c, Curve3::Conic { .. }))
        .cloned()
        .collect();
    match circles.as_slice() {
        [
            Curve3::Conic {
                center,
                normal,
                major,
                minor,
                closed,
                ..
            },
        ] => {
            assert!(near(*center, [30.0, 20.0, 0.0]), "{center:?}");
            assert!(near(*normal, [0.0, 0.0, 1.0]), "{normal:?}");
            assert!((major - 5.0).abs() < 1e-9 && (minor - 5.0).abs() < 1e-9);
            assert!(closed);
        }
        other => panic!("one circle expected: {other:?}"),
    }
    // One body named after the sketch, no colour, without placements (in
    // sketch coordinates), in millimetres.
    {
        let kernel = b.doc.kernel();
        let written = kernel.written.borrow();
        let (file, format, bodies) = written.last().unwrap();
        assert_eq!(file, &path);
        assert_eq!(*format, ExportFormat::Iges);
        assert_eq!(bodies, &vec![("Sketch1".to_owned(), None)]);
        assert_eq!(
            kernel.write_units.borrow().last(),
            Some(&LengthUnit::Millimeter)
        );
        assert_eq!(
            kernel.written_placements.borrow().last(),
            Some(&vec![Vec::new()])
        );
    }
    // The body the sketch belongs to is as it was.
    assert_eq!(b.history(b.body), body);

    // Construction geometry when asked for; an .iges file too.
    let iges = dir.join("sketch.iges").to_str().unwrap().to_owned();
    let result = command(
        &mut b.doc,
        json!({"cmd": "export_sketch", "sketch": "Sketch1", "path": iges, "construction": true}),
    );
    assert_eq!(result["curves"], 6, "{result}");
    assert_eq!(result["construction"], true, "{result}");

    // In inches when named, in the design's unit when not.
    let result = command(
        &mut b.doc,
        json!({"cmd": "export_sketch", "sketch": "Sketch1", "path": path, "units": "in"}),
    );
    assert_eq!(result["units"], "in", "{result}");
    assert_eq!(
        b.doc.kernel().write_units.borrow().last(),
        Some(&LengthUnit::Inch)
    );
    b.doc
        .set_units(mitcad_model::expr::LengthUnit::Inch)
        .unwrap();
    let result = command(
        &mut b.doc,
        json!({"cmd": "export_sketch", "sketch": "Sketch1", "path": path}),
    );
    assert_eq!(result["units"], "in", "{result}");
    // A design in micrometres: millimetres, unless the unit is named.
    b.doc
        .set_units(mitcad_model::expr::LengthUnit::Micrometre)
        .unwrap();
    let result = command(
        &mut b.doc,
        json!({"cmd": "export_sketch", "sketch": "Sketch1", "path": path}),
    );
    assert_eq!(result["units"], "mm", "{result}");
    let error = rejected(
        &mut b.doc,
        json!({"cmd": "export_sketch", "sketch": "Sketch1", "path": path, "units": "um"}),
    );
    assert!(
        error.contains("IGES files are written in mm, cm, m, in or ft"),
        "{error}"
    );

    // Another type of file is refused in words.
    let svg = dir.join("sketch.svg").to_str().unwrap().to_owned();
    let error = rejected(
        &mut b.doc,
        json!({"cmd": "export_sketch", "sketch": "Sketch1", "path": svg}),
    );
    assert!(
        error.contains("sketches are exported to .iges or .dxf files"),
        "{error}"
    );
    remove_temp(&dir);
}

/// A 60 x 40 x 20 block round the Z axis (x and y from -30 and -20): its
/// body.
fn centred_block(doc: &mut Document<MockKernel>) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [-30.0, -20.0], &num(60.0), &num(40.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 20.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

/// The DXF file's lines at z = 0, each with its ends sorted.
fn dxf_lines(path: &str) -> Vec<[[f64; 3]; 2]> {
    let drawing = mitcad_dxf::read_file(path).unwrap();
    let mut out: Vec<[[f64; 3]; 2]> = drawing
        .entities
        .iter()
        .filter_map(|e| match e.geometry {
            mitcad_dxf::Geometry::Line { start, end } => {
                let mut ends = [[start.x, start.y, 0.0], [end.x, end.y, 0.0]];
                ends.sort_by(|a, b| a.partial_cmp(b).unwrap());
                Some(ends)
            }
            _ => None,
        })
        .collect();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out
}

#[test]
fn a_whole_body_section_exports_to_dxf_and_iges_alike() {
    let mut doc = Document::new(MockKernel::default());
    let body = centred_block(&mut doc);
    // On XZ (x = +X, y = -Z), the whole body cut: the mock's section is
    // the rectangle from (-30, -20) to (30, 0).
    let sketch = command(&mut doc, json!({"cmd": "sketch.create", "plane": "xz"}))["uid"].clone();
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": sketch, "body": body, "linked": true,
               "section": true}),
    );
    let shape = doc.body_shape(body).unwrap().history.clone();
    let dir = unique_temp_dir("3540-section");
    let dxf = dir.join("section.dxf").to_str().unwrap().to_owned();
    let igs = dir.join("section.igs").to_str().unwrap().to_owned();

    // The same section to both files, without picking curve by curve.
    let result = command(
        &mut doc,
        json!({"cmd": "export_sketch", "sketch": sketch, "path": dxf}),
    );
    assert_eq!(result["entities"], 4, "{result}");
    let result = command(
        &mut doc,
        json!({"cmd": "export_sketch", "sketch": sketch, "path": igs}),
    );
    assert_eq!(result["curves"], 4, "{result}");
    let expected = rectangle(-30.0, -20.0, 30.0, 0.0);
    assert!(
        same_lines(&dxf_lines(&dxf), &expected),
        "{:?}",
        dxf_lines(&dxf)
    );
    assert!(same_lines(&lines(&doc), &expected), "{:?}", lines(&doc));
    // The body is as it was.
    assert_eq!(doc.body_shape(body).unwrap().history, shape);

    // The block grows to 30: the linked section, and so the file, follow.
    let distance = doc
        .parameters()
        .iter()
        .find(|p| p.comment().ends_with("distance"))
        .unwrap()
        .name()
        .to_owned();
    doc.set_parameter(&distance, 30.0).unwrap();
    command(
        &mut doc,
        json!({"cmd": "export_sketch", "sketch": sketch, "path": igs}),
    );
    assert!(
        same_lines(&lines(&doc), &rectangle(-30.0, -30.0, 30.0, 0.0)),
        "{:?}",
        lines(&doc)
    );
    remove_temp(&dir);
}
