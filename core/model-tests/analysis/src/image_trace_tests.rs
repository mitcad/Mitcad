// SPDX-License-Identifier: MIT
//! Trace Image (mitcad#2674): an image reference on a sketch's plane
//! traced through the API into the sketch's own curves, in each mode: the
//! whole image into a closed profile that extrudes, a region, the magnetic
//! path and a brushed corridor (previews that change nothing), and the
//! refusals in words.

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

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A 24-bit BMP file of 120 × 80 pixels at 4000 pixels per metre (0.25 mm
/// each): white paper, dark where `ink(u, v)` holds for the pixel's
/// centre.
fn bmp(ink: &dyn Fn(f64, f64) -> bool) -> Vec<u8> {
    let (width, height) = (120u32, 80u32);
    let row = (width * 3).div_ceil(4) * 4;
    let pixels = row * height;
    let mut bytes = b"BM".to_vec();
    bytes.extend_from_slice(&(54 + pixels).to_le_bytes());
    bytes.extend_from_slice(&[0, 0, 0, 0]);
    bytes.extend_from_slice(&54u32.to_le_bytes());
    bytes.extend_from_slice(&40u32.to_le_bytes());
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(&[1, 0, 24, 0]);
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&pixels.to_le_bytes());
    bytes.extend_from_slice(&4000u32.to_le_bytes());
    bytes.extend_from_slice(&4000u32.to_le_bytes());
    bytes.extend_from_slice(&[0; 8]);
    // Bottom-up rows.
    for v in (0..height).rev() {
        let mut line = Vec::with_capacity(row as usize);
        for u in 0..width {
            let dark = ink(f64::from(u) + 0.5, f64::from(v) + 0.5);
            let value = if dark { 0x20 } else { 0xff };
            line.extend_from_slice(&[value, value, value]);
        }
        line.resize(row as usize, 0);
        bytes.extend_from_slice(&line);
    }
    bytes
}

/// A dark plate of 80 × 40 pixels in the middle of the image: in the
/// sketch (image centred on the origin of XY) from (-10, -5) to (10, 5).
fn plate(u: f64, v: f64) -> bool {
    (20.0..100.0).contains(&u) && (20.0..60.0).contains(&v)
}

/// A design with the image on XY, centred on the origin, and a sketch
/// (F1) on XY.
fn design(ink: &dyn Fn(f64, f64) -> bool) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let data = mitcad_model::internal::base64::encode(&bmp(ink));
    command(
        &mut doc,
        json!({"cmd": "insert_image_reference", "data": data, "file_name": "plate.bmp",
               "plane": "xy", "at": [0, 0, 0]}),
    );
    command(&mut doc, json!({"cmd": "sketch.create"}));
    doc
}

/// The distance of a sketch point from the plate's outline.
fn off_plate(p: &Value) -> f64 {
    let (x, y) = (p[0].as_f64().unwrap(), p[1].as_f64().unwrap());
    let dx = x.abs() - 10.0;
    let dy = y.abs() - 5.0;
    if dx > 0.0 || dy > 0.0 {
        dx.max(0.0).hypot(dy.max(0.0))
    } else {
        -dx.max(dy)
    }
}

/// Every end of every curve of a preview, with how far it lies from the
/// plate's outline at most.
fn preview_ends_off(preview: &Value) -> f64 {
    preview["curves"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|path| path["curves"].as_array().unwrap().iter())
        .flat_map(|curve| [curve["start"].clone(), curve["end"].clone()])
        .filter(|p| !p.is_null())
        .map(|p| off_plate(&p))
        .fold(0.0, f64::max)
}

#[test]
fn the_whole_image_traces_into_a_closed_profile_that_extrudes() {
    let mut doc = design(&plate);
    let traced = command(
        &mut doc,
        json!({"cmd": "trace_image_reference", "name": "Image1", "sketch": "F1"}),
    );
    assert_eq!(traced["lines"], 4, "{traced}");
    assert_eq!(traced["arcs"], 0);
    assert_eq!(traced["loops"], 1);
    assert_eq!(traced["detected"], "outline");
    assert_eq!(traced["relations"], 4, "two horizontal, two vertical");
    assert_eq!(traced["curves"].as_array().unwrap().len(), 4);
    let deviation = traced["deviation"].as_f64().unwrap();
    let tolerance = traced["tolerance"].as_f64().unwrap();
    assert!((tolerance - 0.375).abs() < 1e-9, "1.5 pixels of 0.25 mm");
    assert!(deviation <= tolerance, "{deviation}");
    let undo = query(&doc, json!({"query": "document"}))["undo"].clone();
    assert!(
        undo.as_str().unwrap().starts_with("Trace Image into"),
        "{undo}"
    );
    // The corners where the plate's are.
    let sketch = query(&doc, json!({"query": "sketch", "uid": "F1"}));
    let points: Vec<[f64; 2]> = sketch["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "point")
        .map(|e| {
            let at = &e["at"];
            [at[0].as_f64().unwrap(), at[1].as_f64().unwrap()]
        })
        .collect();
    for corner in [[-10.0, -5.0], [10.0, -5.0], [10.0, 5.0], [-10.0, 5.0]] {
        assert!(
            points
                .iter()
                .any(|p| (p[0] - corner[0]).hypot(p[1] - corner[1]) < 0.05),
            "{corner:?} in {points:?}"
        );
    }
    // One profile of the plate's area, which extrudes.
    let regions = sketch["regions"].as_array().unwrap();
    assert_eq!(regions.len(), 1, "{regions:?}");
    let area = regions[0]["area"].as_f64().unwrap();
    assert!((area - 200.0).abs() < 2.0, "{area}");
    let key = regions[0]["key"].clone();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": key}],
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}),
    );
    let bodies = query(&doc, json!({"query": "bodies"}));
    assert_eq!(bodies.as_array().unwrap().len(), 1, "{bodies}");
    // The image is as it was.
    let images = query(&doc, json!({"query": "image_references"}));
    assert_eq!(images[0]["pixels"], json!([120, 80]));
}

#[test]
fn a_region_traces_only_what_lies_inside_it() {
    let mut doc = design(&plate);
    let traced = command(
        &mut doc,
        json!({"cmd": "trace_image_reference", "name": "Image1", "sketch": "F1",
               "mode": "region", "box": [[-12, -7], [0, 7]]}),
    );
    assert_eq!(traced["loops"], 0);
    assert_eq!(traced["lines"], 3, "{traced}");
    let sketch = query(&doc, json!({"query": "sketch", "uid": "F1"}));
    for e in sketch["entities"].as_array().unwrap() {
        if e["type"] == "point" {
            assert!(e["at"][0].as_f64().unwrap() <= 0.01, "{e}");
        }
    }
}

#[test]
fn the_magnetic_path_and_the_corridor_follow_the_plate_s_edges() {
    let mut doc = design(&plate);
    // Clicks a little off the corners.
    let magnetic = json!({"query": "image_reference_trace", "name": "Image1", "sketch": "F1",
                          "mode": "magnetic", "points": [[-9.6, 5.3], [10.3, 4.8], [9.8, -5.2]]});
    let preview = query(&doc, magnetic);
    assert_eq!(preview["lines"], 2, "{preview}");
    assert!(preview_ends_off(&preview) < 0.3, "{preview}");
    assert!(!preview["paths"].as_array().unwrap().is_empty());
    // Closed round all four corners: the plate's outline.
    let closed = json!({"query": "image_reference_trace", "name": "Image1", "sketch": "F1",
                        "mode": "magnetic", "closed": true,
                        "points": [[-10, 5], [10, 5], [10, -5], [-10, -5]]});
    let preview = query(&doc, closed);
    assert_eq!(preview["loops"], 1, "{preview}");
    assert_eq!(preview["lines"], 4);
    // Along the top edge.
    let corridor = json!({"query": "image_reference_trace", "name": "Image1", "sketch": "F1",
                          "mode": "corridor", "corridor": [[-8, 5.2], [0, 4.9], [8, 5.1]],
                          "brush_width": 2});
    let preview = query(&doc, corridor);
    assert_eq!(preview["lines"], 1, "{preview}");
    let line = &preview["curves"][0]["curves"][0];
    for end in [&line["start"], &line["end"]] {
        assert!((end[1].as_f64().unwrap() - 5.0).abs() < 0.15, "{line}");
    }
    // Previews change nothing.
    let sketch = query(&doc, json!({"query": "sketch", "uid": "F1"}));
    assert!(sketch["entities"].as_array().unwrap().is_empty());
    // The magnetic trace into the sketch.
    let traced = command(
        &mut doc,
        json!({"cmd": "trace_image_reference", "name": "Image1", "sketch": "F1",
               "mode": "magnetic", "closed": true,
               "points": [[-10, 5], [10, 5], [10, -5], [-10, -5]]}),
    );
    assert_eq!(traced["loops"], 1);
    let sketch = query(&doc, json!({"query": "sketch", "uid": "F1"}));
    assert_eq!(sketch["regions"].as_array().unwrap().len(), 1);
}

#[test]
fn a_trace_that_finds_nothing_or_cannot_reach_the_sketch_says_so() {
    let mut doc = design(&|_, _| false);
    let error = refused(
        &mut doc,
        json!({"cmd": "trace_image_reference", "name": "Image1", "sketch": "F1"}),
    );
    assert!(error.contains("no outlines or lines to trace"), "{error}");
    // Specks smaller than the least size.
    let mut doc = design(&|u, v| (u - 10.0).hypot(v - 10.0) < 2.0);
    let error = refused(
        &mut doc,
        json!({"cmd": "trace_image_reference", "name": "Image1", "sketch": "F1"}),
    );
    assert!(error.contains("smaller than the least size"), "{error}");
    // A sketch square to the image.
    let mut doc = design(&plate);
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xz"}));
    let error = refused(
        &mut doc,
        json!({"cmd": "trace_image_reference", "name": "Image1", "sketch": "F2"}),
    );
    assert!(
        error.contains("does not lie on the sketch's plane"),
        "{error}"
    );
    // A mode without its inputs, settings out of range.
    let error = refused(
        &mut doc,
        json!({"cmd": "trace_image_reference", "name": "Image1", "sketch": "F1",
               "mode": "corridor", "corridor": [[0, 0], [5, 0]]}),
    );
    assert!(error.contains("brush_width"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "trace_image_reference", "name": "Image1", "sketch": "F1",
               "sensitivity": 2}),
    );
    assert!(error.contains("sensitivity"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "trace_image_reference", "name": "Image9", "sketch": "F1"}),
    );
    assert!(error.contains("no image reference"), "{error}");
}
