// SPDX-License-Identifier: MIT
//! Copies placed by their parameter steps alone (mitcad#5891, GitHub
//! mitcad/Mitcad#1837), with the mock kernel: a slot whose upper end lies
//! 12 mm below the plate's top, 8 mm wide, its distance from the left
//! stepped 10 mm per copy and its lower centre held on a wide arc that
//! rises and falls across the row. With Spacing 0 the stepped distance
//! places each copy once; the arc cuts the slot in two, both pieces picked,
//! and past the arc's crest every copy keeps its rounded lower end (the
//! pieces found again together, `SketchOutput::found_together`). With
//! Spacing 3 mm each copy moves a further 3k mm. A deliberately partial
//! profile stays partial. Circular Pattern takes a Total Angle of 0 the same
//! way; other zero values are refused as before. A Pipe along a sketch's
//! arch is built again along each copy's solved arch, so parallel arches
//! keep both feet on a base circle.
//!
//! The slots are made as new bodies so that each copy's extent shows in its
//! bodies' boxes (the mock kernel's prism of each picked region's box, each
//! region a solid of its own, so a slot cut in two by the arc is two
//! bodies); a cut is built from the same profiles.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::{BoundingBox, Curve3};
use mitcad_model::test_support::{def, extrude};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::RegionKey;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None)
        .unwrap_or_else(|e| panic!("{e}"))
        .uid
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn bounds(doc: &Document<MockKernel>, body: &str) -> BoundingBox {
    doc.body_shape(body.parse().unwrap())
        .unwrap_or_else(|| panic!("no body {body}"))
        .bounds
        .expect("bounds")
}

fn has_body(doc: &Document<MockKernel>, body: &str) -> bool {
    doc.bodies().iter().any(|b| b.uid.to_string() == body)
}

/// Within the mock kernel's sampling of a profile's arcs.
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.05
}

/// The wide arc's centre and radius: its crest at x = 47, y = 50, between
/// the fourth copy (x = 42) and the fifth (x = 52). The centre lies ArcDrop
/// (160 mm) below the plate's top corner p6 at y = 100.
const ARC_CENTRE: [f64; 2] = [47.0, -60.0];
const ARC_RADIUS: f64 = 110.0;

/// Where the arc is at `x` with its centre `drop` below p6: the slot's
/// lower centre there.
fn arc_at(x: f64, drop: f64) -> f64 {
    let dx = x - ARC_CENTRE[0];
    100.0 - drop + (ARC_RADIUS * ARC_RADIUS - dx * dx).sqrt()
}

/// Where the arc is at `x` as the design makes it.
fn on_arc(x: f64) -> f64 {
    arc_at(x, 160.0)
}

/// A point of the wide arc at `degrees` about its centre.
fn arc_point(degrees: f64) -> [f64; 2] {
    let t = degrees.to_radians();
    [
        ARC_CENTRE[0] + ARC_RADIUS * t.cos(),
        ARC_CENTRE[1] + ARC_RADIUS * t.sin(),
    ]
}

/// The design: SlotX = 12, SlotTop = 12, SlotW = 8 and ArcDrop = 160 (mm);
/// Sketch1 (F1) on XY with the plate's top left corner p6 at (0, 100), the
/// slot (left side c1 upwards, upper end c2 about p7, right side c3
/// downwards, lower end c4 about p8), its upper centre SlotTop below p6 and
/// SlotX right of it, its sides SlotW apart and tangent to both ends, and
/// its lower centre p8 on the wide arc c5 (a construction curve where
/// `construction`), 110 mm in radius about p13, 47 mm right of p6 and
/// ArcDrop below it.
fn slot_design(construction: bool) -> (Document<MockKernel>, FeatureUid) {
    let mut doc = Document::new(MockKernel::default());
    doc.add_parameter("SlotX", 12.0, "").unwrap();
    doc.add_parameter("SlotTop", 12.0, "").unwrap();
    doc.add_parameter("SlotW", 8.0, "").unwrap();
    doc.add_parameter("ArcDrop", 160.0, "").unwrap();
    let low = on_arc(12.0);
    let (start, end) = (arc_point(50.0), arc_point(130.0));
    let sketch = add(
        &mut doc,
        json!({"type": "sketch", "plane": "xy",
               "entities": [
                   {"id": "p6", "type": "point", "at": [0.0, 100.0], "fixed": true},
                   {"id": "p7", "type": "point", "at": [12.0, 88.0]},
                   {"id": "p8", "type": "point", "at": [12.0, low]},
                   {"id": "p9", "type": "point", "at": [8.0, low]},
                   {"id": "p10", "type": "point", "at": [8.0, 88.0]},
                   {"id": "p11", "type": "point", "at": [16.0, 88.0]},
                   {"id": "p12", "type": "point", "at": [16.0, low]},
                   {"id": "p13", "type": "point", "at": ARC_CENTRE},
                   {"id": "p14", "type": "point", "at": start},
                   {"id": "p15", "type": "point", "at": end},
                   {"id": "c1", "type": "line", "start": "p9", "end": "p10"},
                   {"id": "c2", "type": "arc", "center": "p7", "start": "p11", "end": "p10"},
                   {"id": "c3", "type": "line", "start": "p11", "end": "p12"},
                   {"id": "c4", "type": "arc", "center": "p8", "start": "p9", "end": "p12"},
                   {"id": "c5", "type": "arc", "center": "p13", "start": "p14", "end": "p15",
                    "construction": construction}],
               "constraints": [
                   {"id": "k16", "type": "vertical", "line": "c1"},
                   {"id": "k17", "type": "vertical", "line": "c3"},
                   {"id": "k18", "type": "tangent", "a": "c1", "b": "c2"},
                   {"id": "k19", "type": "tangent", "a": "c3", "b": "c2"},
                   {"id": "k20", "type": "tangent", "a": "c1", "b": "c4"},
                   {"id": "k21", "type": "tangent", "a": "c3", "b": "c4"},
                   {"id": "k22", "type": "coincident", "point": "p8", "entity": "c5"}],
               "dimensions": [
                   {"id": "k23", "type": "vertical_distance", "a": "p6", "b": "p7",
                    "value": "SlotTop"},
                   {"id": "k24", "type": "horizontal_distance", "a": "p6", "b": "p7",
                    "value": "SlotX"},
                   {"id": "k25", "type": "line_distance", "a": "c1", "b": "c3",
                    "value": "SlotW"},
                   {"id": "k26", "type": "horizontal_distance", "a": "p6", "b": "p13",
                    "value": "47 mm"},
                   {"id": "k27", "type": "vertical_distance", "a": "p6", "b": "p13",
                    "value": "ArcDrop"},
                   {"id": "k28", "type": "radius", "curve": "c5", "value": "110 mm"}]}),
    );
    (doc, sketch)
}

/// The sketch's regions, the one reaching lowest (the slot's lower end
/// below the arc) last.
fn regions(doc: &Document<MockKernel>, sketch: FeatureUid) -> Vec<RegionKey> {
    let mut found: Vec<(f64, RegionKey)> = doc
        .sketch_output(sketch)
        .expect("the sketch")
        .regions
        .iter()
        .map(|r| (r.bounds().0[1], r.key.clone()))
        .collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.into_iter().map(|(_, key)| key).collect()
}

/// The slot's extrusion (F2), a new body, of `picked` of the sketch's
/// regions.
fn slot_extrusion(
    doc: &mut Document<MockKernel>,
    sketch: FeatureUid,
    picked: &[RegionKey],
) -> FeatureUid {
    let picked: Vec<&RegionKey> = picked.iter().collect();
    doc.add_feature(&extrude(sketch, &picked, 5.0, "new_body", &[]), None)
        .unwrap_or_else(|e| panic!("{e}"))
        .uid
}

/// Rectangular Pattern of the slot along X: Quantity 7, `spacing`, SlotX
/// stepped +10 mm; `extra` merged into the definition.
fn slot_row(extrusion: FeatureUid, spacing: f64, extra: Value) -> Value {
    let mut value = json!({"type": "rectangular_pattern",
           "objects": {"type": "features", "features": [extrusion]},
           "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": 7,
                          "distance": spacing,
                          "param_steps": [{"parameter": "SlotX", "step": 10.0}]},
           "distance_type": "spacing"});
    for (key, v) in extra.as_object().unwrap() {
        value[key] = v.clone();
    }
    value
}

/// The box of the bodies of `feature` ("F2", "F3") lying about `x` (their
/// middles within 5 mm of it; the slots lie 10 mm or more apart): the
/// slot's pieces there together. None where no body lies there.
fn slot_near(doc: &Document<MockKernel>, feature: &str, x: f64) -> Option<BoundingBox> {
    let prefix = format!("{feature}.");
    let mut found: Option<BoundingBox> = None;
    for body in doc.bodies() {
        let name = body.uid.to_string();
        if !name.starts_with(&prefix) {
            continue;
        }
        let b = bounds(doc, &name);
        if ((b.min[0] + b.max[0]) / 2.0 - x).abs() > 5.0 {
            continue;
        }
        found = Some(match found {
            Some(a) => a.union(&b),
            None => b,
        });
    }
    found
}

/// The box of copy `k` (from 1) of the pattern F3, moved `shift` along X;
/// the original's (F2) for 0.
fn copy_at(doc: &Document<MockKernel>, k: usize, shift: f64) -> BoundingBox {
    let x = 12.0 + 10.0 * k as f64 + shift;
    let feature = if k == 0 { "F2" } else { "F3" };
    slot_near(doc, feature, x).unwrap_or_else(|| panic!("no copy {k} at x = {x}"))
}

/// [`copy_at`] without a further move.
fn copy(doc: &Document<MockKernel>, k: usize) -> BoundingBox {
    copy_at(doc, k, 0.0)
}

/// Checks that `found` is the whole slot with its upper centre at `x` and
/// its lower centre on the arc below it, moved `shift` along X: 8 mm wide,
/// its top 4 mm above the upper centre, its lower end 4 mm below the arc.
fn assert_whole_slot(found: &BoundingBox, x: f64, shift: f64, what: &str) {
    assert_slot_over(found, x, shift, on_arc(x), what);
}

/// [`assert_whole_slot`] with the lower centre at `centre` (y).
fn assert_slot_over(found: &BoundingBox, x: f64, shift: f64, centre: f64, what: &str) {
    let low = centre - 4.0;
    assert!(
        close(found.min[0], x - 4.0 + shift)
            && close(found.max[0], x + 4.0 + shift)
            && close(found.max[1], 92.0)
            && close(found.min[1], low),
        "{what}: {found:?}, expected x {}..{}, y {low}..92",
        x - 4.0 + shift,
        x + 4.0 + shift
    );
}

#[test]
fn a_spacing_of_zero_places_each_slot_by_its_stepped_distance_with_its_ends_whole() {
    let (mut doc, sketch) = slot_design(false);
    let picked = regions(&doc, sketch);
    assert_eq!(picked.len(), 2, "{picked:?}");
    let slot = slot_extrusion(&mut doc, sketch, &picked);
    assert_eq!(status(&doc, slot), FeatureStatus::Ok);
    let pattern = add(&mut doc, slot_row(slot, 0.0, json!({})));
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    // The centrelines 12, 22, … 72 mm from the left, the tops level, the
    // widths 8 mm and each lower end whole on the arc: those past the
    // crest (x = 52, 62, 72) too.
    for k in 0..7 {
        let x = 12.0 + 10.0 * k as f64;
        assert_whole_slot(&copy(&doc, k), x, 0.0, &format!("copy {k}"));
    }
    assert!(slot_near(&doc, "F3", 82.0).is_none());
    // The design's parameter is as it was.
    let params = doc.parameters();
    assert_eq!(params.value(params.find("SlotX").unwrap()), Some(12.0));

    // Each copy as the slot itself is with SlotX set to its stepped value
    // (an independent solve; past the crest the extrusion finds its two
    // pieces again together too).
    for k in 1..7 {
        let x = 12.0 + 10.0 * k as f64;
        let (mut alone, sketch) = slot_design(false);
        let picked = regions(&alone, sketch);
        let slot = slot_extrusion(&mut alone, sketch, &picked);
        alone
            .set_parameter_expression("SlotX", &format!("{x} mm"), None)
            .unwrap();
        assert_eq!(status(&alone, slot), FeatureStatus::Ok);
        let own = slot_near(&alone, "F2", x).unwrap_or_else(|| panic!("no slot at {x} mm"));
        let copied = copy(&doc, k);
        assert!(
            (0..3).all(|i| (own.min[i] - copied.min[i]).abs() < 1e-6
                && (own.max[i] - copied.max[i]).abs() < 1e-6),
            "copy {k}: {copied:?}, the slot at {x} mm: {own:?}"
        );
        assert_whole_slot(&own, x, 0.0, &format!("the slot at {x} mm"));
    }

    // The arc moved down 5 mm: every lower end follows it, each whole;
    // moved back, as before.
    doc.set_parameter_expression("ArcDrop", "165 mm", None)
        .unwrap();
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    for k in 0..7 {
        let x = 12.0 + 10.0 * k as f64;
        let what = format!("copy {k} over the lower arc");
        assert_slot_over(&copy(&doc, k), x, 0.0, arc_at(x, 165.0), &what);
    }
    doc.undo();
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert_whole_slot(&copy(&doc, 6), 72.0, 0.0, "copy 6 back");

    // Saved and opened again, undone and redone: the same copies.
    let saved = doc.to_json();
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(status(&opened, pattern), FeatureStatus::Ok);
    assert_whole_slot(&copy(&opened, 6), 72.0, 0.0, "copy 6 opened");
    doc.undo();
    assert!(!has_body(&doc, "F3.b0"));
    doc.redo();
    assert_whole_slot(&copy(&doc, 5), 62.0, 0.0, "copy 5 redone");
}

#[test]
fn a_spacing_other_than_zero_still_adds_to_the_stepped_place() {
    let (mut doc, sketch) = slot_design(false);
    let picked = regions(&doc, sketch);
    let slot = slot_extrusion(&mut doc, sketch, &picked);
    let pattern = add(&mut doc, slot_row(slot, 3.0, json!({})));
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    // Each copy as solved at 12 + 10k mm, moved a further 3k mm: a pitch
    // of 13 mm, its lower end where the arc was at 12 + 10k.
    for k in 1..7 {
        let x = 12.0 + 10.0 * k as f64;
        assert_whole_slot(
            &copy_at(&doc, k, 3.0 * k as f64),
            x,
            3.0 * k as f64,
            &format!("copy {k}"),
        );
    }
}

#[test]
fn a_construction_arc_leaves_one_region_and_a_partial_profile_stays_partial() {
    // The arc as a construction curve: the slot is one region.
    let (mut doc, sketch) = slot_design(true);
    let picked = regions(&doc, sketch);
    assert_eq!(picked.len(), 1, "{picked:?}");
    let slot = slot_extrusion(&mut doc, sketch, &picked);
    let pattern = add(&mut doc, slot_row(slot, 0.0, json!({})));
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    for k in 0..7 {
        let x = 12.0 + 10.0 * k as f64;
        assert_whole_slot(&copy(&doc, k), x, 0.0, &format!("copy {k}"));
    }

    // The arc cutting the slot, only the piece above it picked on purpose:
    // no copy takes the lower end, past the crest neither.
    let (mut doc, sketch) = slot_design(false);
    let picked = regions(&doc, sketch);
    let slot = slot_extrusion(&mut doc, sketch, &picked[..1]);
    let pattern = add(&mut doc, slot_row(slot, 0.0, json!({})));
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    for k in 0..7 {
        let x = 12.0 + 10.0 * k as f64;
        let found = copy(&doc, k);
        assert!(
            found.min[1] > on_arc(x) - 3.0,
            "copy {k} took the lower end: {found:?}"
        );
    }
}

#[test]
fn a_suppressed_copy_has_its_dot_where_its_stepped_values_put_it() {
    let (mut doc, sketch) = slot_design(false);
    let picked = regions(&doc, sketch);
    let slot = slot_extrusion(&mut doc, sketch, &picked);
    let value = slot_row(slot, 0.0, json!({"suppressed_elements": [5]}));
    let shown: Value = serde_json::from_str(
        &doc.preview(&json!({"cmd": "add_feature", "def": value.clone()}).to_string())
            .unwrap(),
    )
    .unwrap();
    let points = shown["element_points"]
        .as_array()
        .unwrap_or_else(|| panic!("no element points: {shown}"));
    assert_eq!(points.len(), 7, "{shown}");
    // Each dot in the middle of its copy's box: x = 12 + 10k, the
    // suppressed fifth copy's at 62 too, not on the original's at 12.
    for (k, point) in points.iter().enumerate() {
        let x = point[0]
            .as_f64()
            .unwrap_or_else(|| panic!("dot {k}: {point}"));
        let expected = 12.0 + 10.0 * k as f64;
        assert!(
            (x - expected).abs() < 0.05,
            "dot {k}: {x}, expected {expected}"
        );
    }
    // Made: the copy is left out, the others are built (each copy two
    // bodies, the slot's pieces above and below the arc).
    let pattern = add(&mut doc, value);
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert!(slot_near(&doc, "F3", 62.0).is_none(), "copy 5 was built");
    assert_whole_slot(&copy(&doc, 4), 52.0, 0.0, "copy 4");
    assert_whole_slot(&copy(&doc, 6), 72.0, 0.0, "the last copy");
}

#[test]
fn zero_is_refused_where_the_steps_do_not_place_the_copies() {
    let (mut doc, sketch) = slot_design(false);
    let picked = regions(&doc, sketch);
    let slot = slot_extrusion(&mut doc, sketch, &picked);
    let refused = |doc: &mut Document<MockKernel>, value: Value| -> String {
        doc.add_feature(&def(value), None)
            .err()
            .unwrap_or_else(|| panic!("taken"))
            .to_string()
    };
    // No parameter step, a step of 0, a Distance Step, Distance Type Extent.
    let mut none = slot_row(slot, 0.0, json!({}));
    none["direction1"]["param_steps"] = json!([]);
    assert!(refused(&mut doc, none).contains("must not be zero"));
    let mut still = slot_row(slot, 0.0, json!({}));
    still["direction1"]["param_steps"][0]["step"] = json!(0.0);
    assert!(refused(&mut doc, still).contains("must not be zero"));
    let mut stepped = slot_row(slot, 0.0, json!({}));
    stepped["direction1"]["distance_step"] = json!(2.0);
    assert!(refused(&mut doc, stepped).contains("must not be zero"));
    let extent = slot_row(slot, 0.0, json!({"distance_type": "extent"}));
    assert!(refused(&mut doc, extent).contains("must not be zero"));
}

#[test]
fn a_circular_pattern_takes_a_total_angle_of_zero_with_a_parameter_step() {
    // A 20 × 10 block whose width a parameter steps: three copies about Z
    // with Total Angle 0 lie on the original, 22 and 24 mm wide.
    let mut doc = Document::new(MockKernel::default());
    doc.add_parameter("Block_W", 20.0, "").unwrap();
    let sketch = doc
        .add_sketch(mitcad_model::features::SketchPlane::Xy)
        .unwrap()
        .uid;
    let region = doc
        .add_rectangle(
            sketch,
            [0.0, 0.0],
            &mitcad_model::ValueInput::Name("Block_W".to_owned()),
            &mitcad_model::ValueInput::Number(10.0),
        )
        .unwrap()
        .region;
    let block = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    let turned = |angle: f64, extra: Value| {
        let mut value = json!({"type": "circular_pattern",
               "objects": {"type": "features", "features": [block]},
               "axis": {"type": "origin", "axis": "z"}, "quantity": 3, "angle": angle,
               "param_steps": [{"parameter": "Block_W", "step": 2.0}]});
        for (key, v) in extra.as_object().unwrap() {
            value[key] = v.clone();
        }
        value
    };
    let pattern = add(&mut doc, turned(0.0, json!({})));
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    for (body, width) in [("F3.b0", 22.0), ("F3.b1", 24.0)] {
        let b = bounds(&doc, body);
        assert!(
            (b.min[0]).abs() < 1e-9 && (b.max[0] - width).abs() < 1e-9,
            "{body}: {b:?}"
        );
    }
    // Not without a parameter step, nor with an Angle Step.
    let refused = |doc: &mut Document<MockKernel>, value: Value| -> String {
        doc.add_feature(&def(value), None)
            .err()
            .unwrap_or_else(|| panic!("taken"))
            .to_string()
    };
    assert!(
        refused(&mut doc, turned(0.0, json!({"param_steps": []}))).contains("must not be zero")
    );
    assert!(
        refused(&mut doc, turned(0.0, json!({"angle_step": 0.1}))).contains("must not be zero")
    );
}

/// The start and end of a path curve: a line's ends or an arc's.
fn ends(curve: &Curve3) -> [[f64; 3]; 2] {
    match curve {
        Curve3::Line { start, end } => [*start, *end],
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            ..
        } => {
            let y = [
                normal[1] * x_axis[2] - normal[2] * x_axis[1],
                normal[2] * x_axis[0] - normal[0] * x_axis[2],
                normal[0] * x_axis[1] - normal[1] * x_axis[0],
            ];
            let at = |t: f64| -> [f64; 3] {
                std::array::from_fn(|i| {
                    center[i] + major * t.cos() * x_axis[i] + minor * t.sin() * y[i]
                })
            };
            [at(*start), at(*end)]
        }
        other => panic!("not a line or an arc: {other:?}"),
    }
}

#[test]
fn parallel_arches_keep_both_feet_on_the_base_circle() {
    // An arch over the base circle of radius Base_R on the XZ plane, its
    // span the circle's chord at ArchY: Pipe (F2) along it. A pattern along
    // Y, 10 mm apart, steps ArchY by 10 mm: each copy's arch is solved
    // again, its feet on the circle.
    let mut doc = Document::new(MockKernel::default());
    doc.add_parameter("Base_R", 50.0, "").unwrap();
    doc.add_parameter("ArchY", 0.0, "").unwrap();
    let sketch = add(
        &mut doc,
        json!({"type": "sketch", "plane": "xz",
               "entities": [
                   {"id": "p2", "type": "point", "at": [0.0, 0.0], "fixed": true},
                   {"id": "p3", "type": "point", "at": [50.0, 0.0]},
                   {"id": "p4", "type": "point", "at": [-50.0, 0.0]},
                   {"id": "c1", "type": "arc", "center": "p2", "start": "p3", "end": "p4"}],
               "constraints": [
                   {"id": "k5", "type": "horizontal_points", "a": "p2", "b": "p3"},
                   {"id": "k6", "type": "horizontal_points", "a": "p2", "b": "p4"}],
               "dimensions": [
                   {"id": "k7", "type": "radius", "curve": "c1",
                    "value": "sqrt(Base_R * Base_R - ArchY * ArchY)"}]}),
    );
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"sketch": sketch, "curves": ["c1"]},
               "size": 4.0, "operation": "new_body"}),
    );
    assert_eq!(status(&doc, pipe), FeatureStatus::Ok);
    let row = json!({"type": "rectangular_pattern",
           "objects": {"type": "features", "features": [pipe]},
           "direction1": {"axis": {"type": "origin", "axis": "y"}, "quantity": 5,
                          "distance": 10.0,
                          "param_steps": [{"parameter": "ArchY", "step": 10.0}]},
           "distance_type": "spacing"});
    // The paths the pipes were made along since `clear`, each foot on the
    // circle of `radius`, a copy's arch at each row.
    let clear = |doc: &Document<MockKernel>| doc.kernel().pipe_paths.borrow_mut().clear();
    let check = |doc: &Document<MockKernel>, radius: f64, what: &str| {
        let paths: Vec<Vec<Curve3>> = doc
            .kernel()
            .pipe_paths
            .borrow()
            .iter()
            .filter(|(feature, _)| *feature == pipe)
            .map(|(_, path)| path.iter().map(|p| p.curve.clone()).collect())
            .collect();
        let mut rows: Vec<f64> = Vec::new();
        for path in &paths {
            for foot in path.iter().flat_map(ends) {
                let from_axis = (foot[0] * foot[0] + foot[1] * foot[1]).sqrt();
                assert!(
                    (from_axis - radius).abs() < 1e-6 && foot[2].abs() < 1e-6,
                    "{what}: a foot at {foot:?} is off the circle of {radius} mm"
                );
                rows.push(foot[1]);
            }
        }
        // Every copy's arch was built again, at its own place.
        for k in 1..5 {
            let y = 10.0 * k as f64;
            assert!(
                rows.iter().any(|r| (r - y).abs() < 1e-6),
                "{what}: no arch at y = {y}: {rows:?}"
            );
        }
    };
    clear(&doc);
    let pattern = add(&mut doc, row);
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert!(
        !doc.warnings(pattern)
            .iter()
            .any(|w| w.contains("cannot be built again")),
        "{:?}",
        doc.warnings(pattern)
    );
    check(&doc, 50.0, "base radius 50 mm");
    // The base circle's radius changed: the feet follow it.
    clear(&doc);
    doc.set_parameter_expression("Base_R", "60 mm", None)
        .unwrap();
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    check(&doc, 60.0, "base radius 60 mm");
}
