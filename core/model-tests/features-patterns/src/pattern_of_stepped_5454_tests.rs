// SPDX-License-Identifier: MIT
//! Patterns and mirrors of a pattern with a Boundary or increments
//! (mitcad#5454) with the mock kernel: a Mirror and a Circular Pattern of a
//! Rectangular Pattern whose copies step a parameter, a Distance Step or a
//! Size per Step, and of one whose Boundary leaves copies out, repeat the
//! copies that pattern made, each with its own values; a copy it left out
//! stays out, and its preview gives no dot for it.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::FeatureUid;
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

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// The boxes of the bodies a feature made (`F4.` for F4), by their
/// smallest x, then their smallest y.
fn boxes_of(doc: &Document<MockKernel>, feature: FeatureUid) -> Vec<BoundingBox> {
    let prefix = format!("{feature}.");
    let mut boxes: Vec<BoundingBox> = doc
        .bodies()
        .iter()
        .filter(|b| b.uid.to_string().starts_with(&prefix))
        .map(|b| {
            doc.body_shape(b.uid)
                .expect("a body")
                .bounds
                .expect("bounds")
        })
        .collect();
    boxes.sort_by(|a, b| {
        a.min[0]
            .total_cmp(&b.min[0])
            .then(a.min[1].total_cmp(&b.min[1]))
    });
    boxes
}

/// Each box's smallest x, its width (x) and its depth (y).
fn spans(boxes: &[BoundingBox]) -> Vec<(f64, f64, f64)> {
    boxes
        .iter()
        .map(|b| (b.min[0], b.max[0] - b.min[0], b.max[1] - b.min[1]))
        .collect()
}

fn assert_spans(got: &[(f64, f64, f64)], expected: &[(f64, f64, f64)]) {
    assert_eq!(got.len(), expected.len(), "{got:?}, expected {expected:?}");
    for (a, b) in got.iter().zip(expected) {
        assert!(
            near(a.0, b.0) && near(a.1, b.1) && near(a.2, b.2),
            "{got:?}, expected {expected:?}"
        );
    }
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

/// A rectangular pattern of the block's feature along X, 50 mm apart, its
/// copies built with `steps` (parameter steps of direction 1).
fn stepped(block: FeatureUid, quantity: u32, steps: Value) -> Value {
    json!({"type": "rectangular_pattern",
           "objects": {"type": "features", "features": [block]},
           "direction1": {"axis": axis("x"), "quantity": quantity, "distance": 50.0,
                          "param_steps": steps},
           "distance_type": "spacing"})
}

/// A mirror of `feature` across the plane x = -10: x goes to -20 - x.
fn mirror_at_minus_10(feature: FeatureUid) -> Value {
    json!({"type": "mirror", "objects": {"type": "features", "features": [feature]},
           "plane": {"type": "fixed", "origin": [-10, 0, 0], "normal": [1, 0, 0]}})
}

#[test]
fn a_mirror_of_a_stepped_pattern_reflects_each_copy_with_its_values() {
    // Copies 22, 24 and 26 mm wide at x = 50, 100 and 150.
    let (mut doc, block) = blocks();
    let pattern = add(
        &mut doc,
        stepped(block, 4, json!([{"parameter": "Block_W", "step": 2.0}])),
    );
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    let mirror = add(&mut doc, mirror_at_minus_10(pattern));
    assert_eq!(status(&doc, mirror), FeatureStatus::Ok);
    // The original's image and each copy's, as wide as that copy: [a, b]
    // goes to [-20 - b, -20 - a].
    assert_spans(
        &spans(&boxes_of(&doc, mirror)),
        &[
            (-196.0, 26.0, 10.0),
            (-144.0, 24.0, 10.0),
            (-92.0, 22.0, 10.0),
            (-40.0, 20.0, 10.0),
        ],
    );
    assert!(
        doc.warnings(mirror).is_empty(),
        "{:?}",
        doc.warnings(mirror)
    );
    // The design's parameter is as it was.
    let params = doc.parameters();
    assert_eq!(params.value(params.find("Block_W").unwrap()), Some(20.0));

    // A step that takes the width to 0 or less: the pattern leaves its
    // fourth copy out, and so does the mirror.
    doc.edit_feature(
        pattern,
        &def(stepped(
            block,
            4,
            json!([{"parameter": "Block_W", "step": -8.0}]),
        )),
    )
    .unwrap();
    assert_eq!(status(&doc, mirror), FeatureStatus::Ok);
    assert_spans(
        &spans(&boxes_of(&doc, mirror)),
        &[
            (-124.0, 4.0, 10.0),
            (-82.0, 12.0, 10.0),
            (-40.0, 20.0, 10.0),
        ],
    );

    // Saved and opened, the mirror repeats the same copies.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(status(&opened, mirror), FeatureStatus::Ok);
    assert_spans(
        &spans(&boxes_of(&opened, mirror)),
        &spans(&boxes_of(&doc, mirror)),
    );
}

#[test]
fn a_circular_pattern_of_a_stepped_pattern_turns_each_copy_with_its_values() {
    let (mut doc, block) = blocks();
    let pattern = add(
        &mut doc,
        stepped(block, 3, json!([{"parameter": "Block_W", "step": 2.0}])),
    );
    // Two about Z, half a turn apart: x and y go to -x and -y.
    let circular = add(
        &mut doc,
        json!({"type": "circular_pattern",
               "objects": {"type": "features", "features": [pattern]},
               "axis": axis("z"), "quantity": 2, "angle": std::f64::consts::TAU}),
    );
    assert_eq!(status(&doc, circular), FeatureStatus::Ok);
    // Half a turn of the original (0..20) and of the copies 22 and 24 mm
    // wide at x = 50 and 100.
    assert_spans(
        &spans(&boxes_of(&doc, circular)),
        &[
            (-124.0, 24.0, 10.0),
            (-72.0, 22.0, 10.0),
            (-20.0, 20.0, 10.0),
        ],
    );
    for b in boxes_of(&doc, circular) {
        assert!(near(b.min[1], -10.0), "{b:?}");
    }
}

#[test]
fn a_pattern_of_a_stepped_pattern_adds_its_own_steps() {
    // The width grows 2 mm along X; a pattern of that pattern along Y
    // grows the height 5 mm: its copy of the inner pattern's copy has both.
    let (mut doc, block) = blocks();
    let inner = add(
        &mut doc,
        stepped(block, 2, json!([{"parameter": "Block_W", "step": 2.0}])),
    );
    let outer = add(
        &mut doc,
        json!({"type": "rectangular_pattern",
               "objects": {"type": "features", "features": [inner]},
               "direction1": {"axis": axis("y"), "quantity": 2, "distance": 50.0,
                              "param_steps": [{"parameter": "Block_H", "step": 5.0}]},
               "distance_type": "spacing"}),
    );
    assert_eq!(status(&doc, outer), FeatureStatus::Ok);
    let boxes = boxes_of(&doc, outer);
    assert_spans(&spans(&boxes), &[(0.0, 20.0, 15.0), (50.0, 22.0, 15.0)]);
    assert!(boxes.iter().all(|b| near(b.min[1], 50.0)), "{boxes:?}");
}

#[test]
fn a_mirror_of_a_pattern_with_distance_and_size_steps_keeps_each_copy_size() {
    let (mut doc, _) = blocks();
    doc.kernel().measures.set(true);
    // Copies 100 mm on, 10 mm more each gap, 90 % of the one before: the
    // second copy's middle at 10 + 210, 18 and 16.2 mm wide.
    let pattern = add(
        &mut doc,
        json!({"type": "rectangular_pattern",
               "objects": {"type": "bodies", "bodies": ["F2.b0"]},
               "direction1": {"axis": axis("x"), "quantity": 3, "distance": 100.0,
                              "distance_step": 10.0, "size_step": 90.0},
               "distance_type": "spacing"}),
    );
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    let mirror = add(&mut doc, mirror_at_minus_10(pattern));
    assert_eq!(status(&doc, mirror), FeatureStatus::Ok);
    let got = spans(&boxes_of(&doc, mirror));
    let expected = [
        (-20.0 - 228.1, 16.2, 9.0 * 0.9),
        (-20.0 - 119.0, 18.0, 9.0),
        (-40.0, 20.0, 10.0),
    ];
    assert_spans(&got, &expected);
}

/// A 200 × 150 tray floor with corners rounded by 40, as the kernel gives
/// its top face's edges (z the face's height).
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

/// The tray (F2.b0, 200 × 150, its top face's edges the rounded floor's)
/// and a 6 × 6 peg at (12, 12) raised 10 mm by F4; the pattern of the peg's
/// feature (`boundary_pattern`) is an 8 × 5 grid 24 and 33 mm apart kept
/// inside the floor: two of its places lie within the floor's box but
/// outside its rounded corners.
fn tray_and_peg() -> (Document<MockKernel>, String) {
    let mut doc = Document::new(MockKernel::default());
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
    (doc, floor)
}

fn boundary_pattern(floor: &str, suppressed: &[u32]) -> Value {
    json!({"type": "rectangular_pattern",
           "objects": {"type": "features", "features": ["F4"]},
           "direction1": {"axis": axis("x"), "quantity": 8, "distance": 24},
           "direction2": {"axis": axis("y"), "quantity": 5, "distance": 33},
           "distance_type": "spacing",
           "suppressed_elements": suppressed,
           "boundary": {"type": "face", "face": {"body": "F2.b0", "face": floor}}})
}

/// The copies inside the floor: element e = i + 8 j at (15 + 24 i, 15 +
/// 33 j), the original's place (the middle of the peg's box) carried
/// there.
fn inside() -> Vec<u32> {
    let mut out = Vec::new();
    for j in 0..5u32 {
        for i in 0..8u32 {
            let e = i + 8 * j;
            let (x, y) = (15.0 + 24.0 * f64::from(i), 15.0 + 33.0 * f64::from(j));
            if e > 0 && in_floor(x, y) {
                out.push(e);
            }
        }
    }
    out
}

#[test]
fn a_mirror_and_a_circular_pattern_of_a_bounded_pattern_repeat_only_the_copies_inside() {
    let (mut doc, floor) = tray_and_peg();
    let pattern = add(&mut doc, boundary_pattern(&floor, &[]));
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    let made = inside();
    // All of the grid but the original and the two places in the floor's
    // rounded corners at the far side.
    assert_eq!(made.len(), 8 * 5 - 1 - 2);
    assert_eq!(boxes_of(&doc, pattern).len(), made.len());

    // Mirrored across y = -20: y goes to -40 - y. One image of the peg and
    // of each copy inside the floor, none of a place outside it.
    let mirror = add(
        &mut doc,
        json!({"type": "mirror", "objects": {"type": "features", "features": [pattern]},
               "plane": {"type": "fixed", "origin": [0, -20, 0], "normal": [0, 1, 0]}}),
    );
    assert_eq!(status(&doc, mirror), FeatureStatus::Ok);
    let images = boxes_of(&doc, mirror);
    assert_eq!(images.len(), made.len() + 1);
    for b in &images {
        let (x, y) = (
            (b.min[0] + b.max[0]) / 2.0,
            -40.0 - (b.min[1] + b.max[1]) / 2.0,
        );
        assert!(
            in_floor(x, y),
            "an image of a place outside the floor: ({x}, {y})"
        );
    }

    // Half a turn about Z: the same count, each turned place inside.
    let circular = add(
        &mut doc,
        json!({"type": "circular_pattern",
               "objects": {"type": "features", "features": [pattern]},
               "axis": axis("z"), "quantity": 2, "angle": std::f64::consts::TAU}),
    );
    assert_eq!(status(&doc, circular), FeatureStatus::Ok);
    let turned = boxes_of(&doc, circular);
    assert_eq!(turned.len(), made.len() + 1);
    for b in &turned {
        let (x, y) = (-(b.min[0] + b.max[0]) / 2.0, -(b.min[1] + b.max[1]) / 2.0);
        assert!(
            in_floor(x, y),
            "a turned place outside the floor: ({x}, {y})"
        );
    }
}

#[test]
fn a_bounded_pattern_shows_no_dot_where_it_makes_no_copy() {
    let (mut doc, floor) = tray_and_peg();
    // Copy 1 (inside the floor) suppressed: its dot stays, to restore it.
    let shown: Value = serde_json::from_str(
        &doc.preview(
            &json!({"cmd": "add_feature", "def": boundary_pattern(&floor, &[1])}).to_string(),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(shown["status"], "ok", "{shown}");
    let points = shown["element_points"]
        .as_array()
        .unwrap_or_else(|| panic!("no element points: {shown}"));
    assert_eq!(points.len(), 8 * 5);
    assert!(points[0].is_array(), "the original's: {shown}");
    let made = inside();
    assert!(made.contains(&1));
    for (e, point) in points.iter().enumerate().skip(1) {
        let e = e as u32;
        assert_eq!(point.is_array(), made.contains(&e), "element {e}: {point}");
    }
}
