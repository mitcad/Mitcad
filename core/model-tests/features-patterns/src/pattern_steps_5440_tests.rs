// SPDX-License-Identifier: MIT
//! Pattern increments, a boundary and copies placed by hand (mitcad#5440)
//! with the mock kernel: Distance Step, Size per Step (%) and parameter
//! steps along each direction of Rectangular, Circular and Path Pattern,
//! Rectangular Pattern's Boundary, and overrides that keep a copy's own
//! offset and angle.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::{BoundingBox, Curve3};
use mitcad_model::test_support::{def, extrude};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, ValueInput};
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None)
        .unwrap_or_else(|e| panic!("{e}"))
        .uid
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn named(name: &str) -> ValueInput {
    ValueInput::Name(name.to_owned())
}

fn bounds(doc: &Document<MockKernel>, body: &str) -> BoundingBox {
    let uid: BodyUid = body.parse().unwrap();
    doc.body_shape(uid)
        .unwrap_or_else(|| panic!("no body {body}"))
        .bounds
        .expect("bounds")
}

fn has_body(doc: &Document<MockKernel>, body: &str) -> bool {
    doc.bodies().iter().any(|b| b.uid.to_string() == body)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// The width (along x) and the smallest x of a body.
fn x_of(doc: &Document<MockKernel>, body: &str) -> (f64, f64) {
    let b = bounds(doc, body);
    (b.min[0], b.max[0] - b.min[0])
}

/// A block: the parameters Block_W = 20 and Block_H = 10, Sketch1 (F1)
/// with a Block_W × Block_H rectangle from the origin, raised 5 mm into
/// Body1 (F2.b0) by Extrude1 (F2).
fn blocks() -> (Document<MockKernel>, FeatureUid) {
    let mut doc = Document::new(MockKernel::default());
    doc.add_parameter("Block_W", 20.0, "").unwrap();
    doc.add_parameter("Block_H", 10.0, "").unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &named("Block_W"), &named("Block_H"))
        .unwrap()
        .region;
    let block = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    (doc, block)
}

fn axis(name: &str) -> Value {
    json!({"type": "origin", "axis": name})
}

/// A rectangular pattern of the block's body along X, `extra` merged into
/// its first direction.
fn along_x(quantity: u32, spacing: Value, extra: Value) -> Value {
    let mut direction = json!({"axis": axis("x"), "quantity": quantity, "distance": spacing});
    for (key, value) in extra.as_object().unwrap() {
        direction[key] = value.clone();
    }
    json!({"type": "rectangular_pattern",
           "objects": {"type": "bodies", "bodies": ["F2.b0"]},
           "direction1": direction, "distance_type": "spacing"})
}

#[test]
fn a_distance_step_changes_each_gap_after_the_first() {
    // Quantity 4, Spacing 50 mm, Distance Step -2.5 mm: gaps 50, 47.5, 45.
    let (mut doc, _) = blocks();
    let pattern = add(
        &mut doc,
        along_x(4, json!(50.0), json!({"distance_step": -2.5})),
    );
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    let starts: Vec<f64> = ["F3.b0", "F3.b1", "F3.b2"]
        .iter()
        .map(|b| x_of(&doc, b).0)
        .collect();
    assert!(
        starts
            .iter()
            .zip([50.0, 97.5, 142.5])
            .all(|(a, b)| near(*a, b)),
        "{starts:?}"
    );

    // A positive, non-whole step: gaps spacing + k · step, 50, 51.25, 52.5.
    doc.edit_feature(
        pattern,
        &def(along_x(4, json!(50.0), json!({"distance_step": 1.25}))),
    )
    .unwrap();
    let starts: Vec<f64> = ["F3.b0", "F3.b1", "F3.b2"]
        .iter()
        .map(|b| x_of(&doc, b).0)
        .collect();
    assert!(
        starts
            .iter()
            .zip([50.0, 101.25, 153.75])
            .all(|(a, b)| near(*a, b)),
        "{starts:?}"
    );

    // A symmetric direction steps the same way back on both sides.
    let mut symmetric = along_x(5, json!(50.0), json!({"distance_step": 10.0}));
    symmetric["direction1"]["symmetric"] = json!(true);
    doc.edit_feature(pattern, &def(symmetric)).unwrap();
    // Elements 0, 1, 2, -1, -2: bodies b0 (1), b1 (2), b2 (-1), b3 (-2).
    let starts: Vec<f64> = ["F3.b0", "F3.b1", "F3.b2", "F3.b3"]
        .iter()
        .map(|b| x_of(&doc, b).0)
        .collect();
    assert!(
        starts
            .iter()
            .zip([50.0, 110.0, -50.0, -110.0])
            .all(|(a, b)| near(*a, b)),
        "{starts:?}"
    );

    // No step: the copies as before increments were.
    doc.edit_feature(pattern, &def(along_x(4, json!(50.0), json!({}))))
        .unwrap();
    assert!(near(x_of(&doc, "F3.b2").0, 150.0));
}

#[test]
fn a_distance_step_in_an_inch_design_is_read_in_inches() {
    let (mut doc, _) = blocks();
    doc.command(&json!({"cmd": "set_units", "length": "in"}).to_string())
        .unwrap();
    // Spacing 2 in, step 0.1 in: the copies at 2 in and 4.1 in.
    let pattern = add(
        &mut doc,
        along_x(3, json!("2"), json!({"distance_step": "0.1"})),
    );
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert!(
        near(x_of(&doc, "F3.b0").0, 50.8),
        "{:?}",
        x_of(&doc, "F3.b0")
    );
    assert!(
        near(x_of(&doc, "F3.b1").0, 104.14),
        "{:?}",
        x_of(&doc, "F3.b1")
    );
}

#[test]
fn a_distance_step_needs_distance_type_spacing() {
    let (mut doc, _) = blocks();
    let mut extent = along_x(3, json!(100.0), json!({"distance_step": 5.0}));
    extent["distance_type"] = json!("extent");
    let error = doc.add_feature(&def(extent), None).unwrap_err().to_string();
    assert!(error.contains("Distance Type Spacing"), "{error}");
}

#[test]
fn each_copy_is_a_share_of_the_size_of_the_one_before() {
    let (mut doc, _) = blocks();
    doc.kernel().measures.set(true);
    // 90 %: 100, 90, 81, 72.9 % of the 20 mm wide block.
    let pattern = add(
        &mut doc,
        along_x(4, json!(100.0), json!({"size_step": 90.0})),
    );
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    let widths = |doc: &Document<MockKernel>| -> Vec<f64> {
        ["F2.b0", "F3.b0", "F3.b1", "F3.b2"]
            .iter()
            .map(|b| x_of(doc, b).1)
            .collect()
    };
    let got = widths(&doc);
    assert!(
        got.iter()
            .zip([20.0, 18.0, 16.2, 14.58])
            .all(|(a, b)| near(*a, b)),
        "{got:?}"
    );
    // Each copy scaled about its own centre: the third's centre at 210.
    let b = bounds(&doc, "F3.b1");
    assert!(near((b.min[0] + b.max[0]) / 2.0, 210.0), "{b:?}");

    // 120 %: 100, 120, 144, 172.8 %.
    doc.edit_feature(
        pattern,
        &def(along_x(4, json!(100.0), json!({"size_step": 120.0}))),
    )
    .unwrap();
    let got = widths(&doc);
    assert!(
        got.iter()
            .zip([20.0, 24.0, 28.8, 34.56])
            .all(|(a, b)| near(*a, b)),
        "{got:?}"
    );

    // 100 %: the copies as without it.
    doc.edit_feature(
        pattern,
        &def(along_x(4, json!(100.0), json!({"size_step": 100.0}))),
    )
    .unwrap();
    assert!(widths(&doc).iter().all(|w| near(*w, 20.0)));

    // 0 or less: the original only, with a warning.
    for bad in [0.0, -10.0] {
        doc.edit_feature(
            pattern,
            &def(along_x(4, json!(100.0), json!({"size_step": bad}))),
        )
        .unwrap();
        assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
        assert!(!has_body(&doc, "F3.b0"));
        let warnings = doc.warnings(pattern).join("; ");
        assert!(warnings.contains("more than 0 %"), "{warnings}");
    }
}

#[test]
fn any_value_is_taken_as_typed() {
    // A Size per Step and a Distance Step of any real number or
    // expression: nothing rounds them to a preset step.
    let (mut doc, _) = blocks();
    doc.kernel().measures.set(true);
    let pattern = add(
        &mut doc,
        along_x(
            3,
            json!(100.0),
            json!({"size_step": "87.3", "distance_step": "-1.7 mm * 2"}),
        ),
    );
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert!(near(x_of(&doc, "F3.b0").1, 20.0 * 0.873));
    assert!(near(x_of(&doc, "F3.b1").1, 20.0 * 0.873 * 0.873));
    // The third copy's centre: 200 - 3.4 plus the block's half width.
    let b = bounds(&doc, "F3.b1");
    assert!(near((b.min[0] + b.max[0]) / 2.0, 196.6 + 10.0), "{b:?}");
}

#[test]
fn size_steps_of_two_directions_multiply() {
    let (mut doc, _) = blocks();
    doc.kernel().measures.set(true);
    let mut grid = along_x(2, json!(100.0), json!({"size_step": 90.0}));
    grid["direction2"] =
        json!({"axis": axis("y"), "quantity": 2, "distance": 100.0, "size_step": 120.0});
    let pattern = add(&mut doc, grid);
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    // Elements 1 (1, 0), 2 (0, 1), 3 (1, 1).
    assert!(near(x_of(&doc, "F3.b0").1, 18.0));
    assert!(near(x_of(&doc, "F3.b1").1, 24.0));
    assert!(near(x_of(&doc, "F3.b2").1, 20.0 * 0.9 * 1.2));
}

/// A rectangular pattern of the block's feature along X, its copies built
/// with `steps` (parameter steps of direction 1).
fn stepped(block: FeatureUid, quantity: u32, steps: Value) -> Value {
    json!({"type": "rectangular_pattern",
           "objects": {"type": "features", "features": [block]},
           "direction1": {"axis": axis("x"), "quantity": quantity, "distance": 50.0,
                          "param_steps": steps},
           "distance_type": "spacing"})
}

#[test]
fn a_parameter_step_builds_each_copy_with_its_stepped_value() {
    let (mut doc, block) = blocks();
    let pattern = add(
        &mut doc,
        stepped(block, 4, json!([{"parameter": "Block_W", "step": 2.0}])),
    );
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert!(
        doc.warnings(pattern).is_empty(),
        "{:?}",
        doc.warnings(pattern)
    );
    for (body, start, width) in [
        ("F2.b0", 0.0, 20.0),
        ("F3.b0", 50.0, 22.0),
        ("F3.b1", 100.0, 24.0),
        ("F3.b2", 150.0, 26.0),
    ] {
        let (x, w) = x_of(&doc, body);
        assert!(near(x, start) && near(w, width), "{body}: {x} {w}");
    }
    // The design's parameter is as it was.
    let params = doc.parameters();
    assert_eq!(params.value(params.find("Block_W").unwrap()), Some(20.0));

    // A step that takes the width to 0 or less leaves that copy out and
    // says which; the others are built.
    doc.edit_feature(
        pattern,
        &def(stepped(
            block,
            4,
            json!([{"parameter": "Block_W", "step": -8.0}]),
        )),
    )
    .unwrap();
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert!(near(x_of(&doc, "F3.b0").1, 12.0));
    assert!(near(x_of(&doc, "F3.b1").1, 4.0));
    assert!(!has_body(&doc, "F3.b2"));
    let warnings = doc.warnings(pattern).join("; ");
    assert!(warnings.contains("copy 3 is left out"), "{warnings}");

    // Undo brings the growing copies back.
    doc.undo();
    assert!(near(x_of(&doc, "F3.b2").1, 26.0));
}

#[test]
fn steps_of_two_directions_add_up_in_a_grid() {
    // The width grows 2 mm along Direction 1, the height 5 mm along
    // Direction 2: copy (i, j) has both.
    let (mut doc, block) = blocks();
    let mut grid = stepped(block, 2, json!([{"parameter": "Block_W", "step": 2.0}]));
    grid["direction2"] = json!({"axis": axis("y"), "quantity": 2, "distance": 50.0,
                                "param_steps": [{"parameter": "Block_H", "step": 5.0}]});
    let pattern = add(&mut doc, grid);
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    let size = |body: &str| {
        let b = bounds(&doc, body);
        (b.max[0] - b.min[0], b.max[1] - b.min[1])
    };
    let (w, h) = size("F3.b0");
    assert!(near(w, 22.0) && near(h, 10.0), "{w} {h}");
    let (w, h) = size("F3.b1");
    assert!(near(w, 20.0) && near(h, 15.0), "{w} {h}");
    let (w, h) = size("F3.b2");
    assert!(near(w, 22.0) && near(h, 15.0), "{w} {h}");
}

#[test]
fn parameter_steps_need_copies_of_features() {
    let (mut doc, _) = blocks();
    let error = doc
        .add_feature(
            &def(along_x(
                3,
                json!(50.0),
                json!({"param_steps": [{"parameter": "Block_W", "step": 1.0}]}),
            )),
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("copies of features"), "{error}");
}

#[test]
fn a_circular_pattern_steps_a_size_down_and_leaves_out_what_reaches_zero() {
    // Four copies about Z, the width 3 mm less each: 8, 5, 2, and the
    // fourth would be -1 mm.
    let (mut doc, block) = blocks();
    doc.set_parameter_expression("Block_W", "8 mm", None)
        .unwrap();
    let pattern = add(
        &mut doc,
        json!({"type": "circular_pattern",
               "objects": {"type": "features", "features": [block]},
               "axis": axis("z"), "quantity": 4, "angle": std::f64::consts::TAU,
               "param_steps": [{"parameter": "Block_W", "step": -3.0}]}),
    );
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    // A quarter turn: the width lies along Y; half a turn: along -X.
    let b = bounds(&doc, "F3.b0");
    assert!(near(b.max[1] - b.min[1], 5.0), "{b:?}");
    let b = bounds(&doc, "F3.b1");
    assert!(near(b.max[0] - b.min[0], 2.0), "{b:?}");
    assert!(!has_body(&doc, "F3.b2"));
    let warnings = doc.warnings(pattern).join("; ");
    assert!(warnings.contains("copy 3 is left out"), "{warnings}");
}

#[test]
fn an_angle_step_widens_each_turn_after_the_first() {
    // 30° apart, 15° more each: the copies at 30° and 75°.
    let (mut doc, _) = blocks();
    let pattern = add(
        &mut doc,
        json!({"type": "circular_pattern",
               "objects": {"type": "bodies", "bodies": ["F2.b0"]},
               "axis": axis("z"), "quantity": 3, "angle": 60f64.to_radians(),
               "angle_step": 15f64.to_radians()}),
    );
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    // At 75° (30 + 30 + 15) the block's far corner (20, 0) lies at
    // (20 cos 75°, 20 sin 75°).
    let b = bounds(&doc, "F3.b1");
    let turn = 75f64.to_radians();
    assert!(near(b.max[0], 20.0 * turn.cos()), "{b:?}");
}

#[test]
fn a_path_pattern_takes_a_distance_step() {
    let (mut doc, _) = blocks();
    let pattern = add(
        &mut doc,
        json!({"type": "path_pattern",
               "objects": {"type": "bodies", "bodies": ["F2.b0"]},
               "path": {"start": [0.0, 0.0, 0.0], "end": [1000.0, 0.0, 0.0]},
               "quantity": 3, "distance": 40.0, "distance_type": "spacing",
               "distance_step": 5.0}),
    );
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert!(near(x_of(&doc, "F3.b0").0, 40.0));
    assert!(near(x_of(&doc, "F3.b1").0, 85.0));
}

/// The block of Body1 as a 200 × 150 tray floor with corners rounded by 40,
/// as the kernel gives its top face's edges.
fn rounded_floor(z: f64) -> Vec<Curve3> {
    let p = |x: f64, y: f64| [x, y, z];
    let arc = |cx: f64, cy: f64, from: f64| Curve3::Conic {
        center: p(cx, cy),
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: 40.0,
        minor: 40.0,
        start: from,
        end: from + std::f64::consts::FRAC_PI_2,
        closed: false,
    };
    let line = |a: [f64; 3], b: [f64; 3]| Curve3::Line { start: a, end: b };
    use std::f64::consts::{FRAC_PI_2, PI};
    vec![
        line(p(40.0, 0.0), p(160.0, 0.0)),
        arc(160.0, 40.0, -FRAC_PI_2),
        line(p(200.0, 40.0), p(200.0, 110.0)),
        arc(160.0, 110.0, 0.0),
        line(p(160.0, 150.0), p(40.0, 150.0)),
        arc(40.0, 110.0, FRAC_PI_2),
        line(p(0.0, 110.0), p(0.0, 40.0)),
        arc(40.0, 40.0, PI),
    ]
}

/// Whether a point lies inside the rounded floor.
fn in_floor(x: f64, y: f64) -> bool {
    if !(0.0..=200.0).contains(&x) || !(0.0..=150.0).contains(&y) {
        return false;
    }
    let cx = x.clamp(40.0, 160.0);
    let cy = y.clamp(40.0, 110.0);
    (x - cx).hypot(y - cy) <= 40.0
}

#[test]
fn a_boundary_keeps_the_copies_inside_a_floor_with_rounded_corners() {
    let mut doc = Document::new(MockKernel::default());
    // The tray (F2.b0, 200 × 150) and a peg (F4.b0, 6 × 6 at (12, 12)).
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let tray = doc
        .add_rectangle(
            sketch,
            [0.0, 0.0],
            &ValueInput::Number(200.0),
            &ValueInput::Number(150.0),
        )
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&tray], 5.0, "new_body", &[]), None)
        .unwrap();
    let pegs = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let peg = doc
        .add_rectangle(
            pegs,
            [12.0, 12.0],
            &ValueInput::Number(6.0),
            &ValueInput::Number(6.0),
        )
        .unwrap()
        .region;
    doc.add_feature(&extrude(pegs, &[&peg], 10.0, "new_body", &[]), None)
        .unwrap();
    let floor = doc
        .body_shape("F2.b0".parse().unwrap())
        .unwrap()
        .faces
        .iter()
        .map(ToString::to_string)
        .find(|f| f.starts_with("F2:end"))
        .expect("the tray's top face");
    let edge: mitcad_model::EdgeName = "E{F2:end|F2:side0}".parse().unwrap();
    doc.kernel().face_boundaries.borrow_mut().insert(
        floor.clone(),
        rounded_floor(5.0)
            .into_iter()
            .map(|c| (edge.clone(), c))
            .collect(),
    );
    // A 22 × 15 grid of the peg 8.5 and 9.5 mm apart (its place, the
    // middle of its box, from (15, 15, 5)).
    let pattern = add(
        &mut doc,
        json!({"type": "rectangular_pattern",
               "objects": {"type": "bodies", "bodies": ["F4.b0"]},
               "direction1": {"axis": axis("x"), "quantity": 22, "distance": 8.5},
               "direction2": {"axis": axis("y"), "quantity": 15, "distance": 9.5},
               "distance_type": "spacing",
               "boundary": {"type": "face", "face": {"body": "F2.b0", "face": floor}}}),
    );
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    // Each copy (element e = i + 22 j, body F5.b(e - 1)) is there exactly
    // when its place is inside the floor.
    let mut made = 0;
    for j in 0..15 {
        for i in 0..22 {
            let e = i + 22 * j;
            if e == 0 {
                continue;
            }
            let (x, y) = (15.0 + 8.5 * f64::from(i), 15.0 + 9.5 * f64::from(j));
            let body = format!("F5.b{}", e - 1);
            assert_eq!(
                has_body(&doc, &body),
                in_floor(x, y),
                "copy ({i}, {j}) at ({x}, {y})"
            );
            made += usize::from(in_floor(x, y));
        }
    }
    // Some copies near the corners are left out, most are made.
    assert!(made > 200 && made < 22 * 15 - 1, "{made}");
    // The boundary saves as it was given.
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let file = saved["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == "rectangular_pattern")
        .expect("the pattern")
        .clone();
    assert_eq!(file["boundary"]["type"], json!("face"));
    let opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), doc.to_json());
}

#[test]
fn a_copy_placed_by_hand_keeps_its_offset_and_angle() {
    let (mut doc, _) = blocks();
    // Copy 2 placed 5 mm further than its even place and turned 90°
    // about its middle; the others take the 10 mm Distance Step.
    let with = |quantity: u32, step: f64| {
        let mut value = along_x(quantity, json!(50.0), json!({"distance_step": step}));
        value["overrides"] = json!([{"cell": [2], "offsets": [5.0],
                                     "angle": std::f64::consts::FRAC_PI_2}]);
        value
    };
    let pattern = add(&mut doc, with(4, 10.0));
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    let check = |doc: &Document<MockKernel>| {
        // Its middle at 100 + 5 + 10, the 20 × 10 block turned to 10 × 20.
        let b = bounds(doc, "F3.b1");
        assert!(near((b.min[0] + b.max[0]) / 2.0, 115.0), "{b:?}");
        assert!(
            near(b.max[0] - b.min[0], 10.0) && near(b.max[1] - b.min[1], 20.0),
            "{b:?}"
        );
    };
    check(&doc);
    // Copy 3 takes the step: 150 + 30.
    assert!(near(x_of(&doc, "F3.b2").0, 180.0));
    // Another quantity and step: copy 2 stays where it was put.
    doc.edit_feature(pattern, &def(with(6, -4.0))).unwrap();
    check(&doc);
    assert!(near(x_of(&doc, "F3.b2").0, 150.0 - 12.0));
    // Saved and opened, the override is kept; undo goes back.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(status(&opened, pattern), FeatureStatus::Ok);
    check(&opened);
    doc.undo();
    check(&doc);
    assert!(near(x_of(&doc, "F3.b2").0, 180.0));
}

#[test]
fn the_new_keys_save_open_and_undo() {
    let (mut doc, block) = blocks();
    let mut value = stepped(block, 3, json!([{"parameter": "Block_W", "step": 2.0}]));
    value["direction1"]["distance_step"] = json!(1.5);
    let pattern = add(&mut doc, value);
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let pattern_file = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == "rectangular_pattern")
        .expect("the pattern")
        .clone();
    let direction = &pattern_file["direction1"];
    assert!(direction.get("distance_step").is_some(), "{direction}");
    assert_eq!(direction["param_steps"][0]["parameter"], json!("Block_W"));
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    opened.recompute();
    assert_eq!(status(&opened, pattern), FeatureStatus::Ok);
    assert!(near(x_of(&opened, "F3.b1").0, 101.5));
    assert!(near(x_of(&opened, "F3.b1").1, 24.0));
    // Undo removes the pattern with its keys; redo brings it back.
    doc.undo();
    assert!(!has_body(&doc, "F3.b0"));
    doc.redo();
    assert_eq!(doc.to_json(), saved);
}
