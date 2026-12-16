// SPDX-License-Identifier: MIT
//! Envelope's Box shape (mitcad#5019) on the mock kernel: an L of two
//! bodies (a 60 × 40 × 20 base and a 10 × 40 × 50 upright at its end)
//! boxed square to the component's axes and to a picked frame, with a
//! uniform offset, per-side offsets and rounding; the box follows an edit
//! of the source and comes back the same from the saved design; its faces
//! are named by side; the definition's refusals in words. The mock's boxes
//! are the bodies' boxes, so a frame turned by a quarter turn about an
//! axis keeps them exact. The OCCT kernel's tight box of a turned L
//! bracket is checked by `cli.envelope_box` (`tools/cli/tests/envelope-box.json`).

use serde_json::json;

use super::{EnvelopeDef, EnvelopeShape, sized_box};
use crate::features::{FeatureDef, SketchPlane};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::BoundingBox;
use crate::test_support::{block, def, extrude, num};
use crate::testing::MockKernel;
use crate::topo::FaceName;
use crate::{Document, FeatureStatus};

/// Sketch1 / Extrude1 (F1, F2; d1-d3) the 60 × 40 × 20 base, Sketch2 /
/// Extrude2 (F3, F4; d4-d6) the 10 × 40 × 50 upright at x 50..60, a body of
/// its own: the L spans 0..60, 0..40, 0..50.
fn l_bracket() -> Document<MockKernel> {
    let mut b = block();
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = b
        .doc
        .add_rectangle(sketch, [50.0, 0.0], &num(10.0), &num(40.0))
        .unwrap()
        .region;
    b.doc
        .add_feature(&extrude(sketch, &[&region], 50.0, "new_body", &[]), None)
        .unwrap();
    b.doc
}

fn bounds(doc: &Document<MockKernel>, feature: FeatureUid) -> BoundingBox {
    doc.body_shape(BodyUid::new(feature, 0))
        .unwrap_or_else(|| panic!("no body of {feature}"))
        .bounds
        .expect("bounds")
}

fn assert_box(doc: &Document<MockKernel>, feature: FeatureUid, min: [f64; 3], max: [f64; 3]) {
    let b = bounds(doc, feature);
    let near = |a: [f64; 3], e: [f64; 3]| (0..3).all(|i| (a[i] - e[i]).abs() < 1e-9);
    assert!(
        near(b.min, min) && near(b.max, max),
        "{feature}: {:?} .. {:?}, expected {min:?} .. {max:?}",
        b.min,
        b.max
    );
}

fn add(doc: &mut Document<MockKernel>, value: serde_json::Value) -> crate::Added {
    let added = doc.add_feature(&def(value), None).unwrap();
    assert_eq!(
        doc.status(added.uid),
        Some(&FeatureStatus::Ok),
        "{}",
        added.name
    );
    added
}

#[test]
fn the_box_fields_read_and_write_and_saved_wraps_stay_as_they_were() {
    let read: FeatureDef<f64> = serde_json::from_value(json!({
        "type": "envelope", "shape": "box",
        "orientation": {"type": "origin", "plane": "yz"},
        "offset": 5, "offset_z_min": 0, "round": 10
    }))
    .unwrap();
    let FeatureDef::Envelope(envelope) = &read else {
        panic!("{read:?}");
    };
    assert_eq!(envelope.shape, EnvelopeShape::Box);
    assert_eq!(envelope.offset, Some(5.0));
    assert_eq!(envelope.offset_z_min, Some(0.0));
    assert_eq!(envelope.offset_x_min, None);
    assert_eq!(envelope.round, Some(10.0));
    assert!(envelope.orientation.is_some());
    let written = serde_json::to_value(&read).unwrap();
    assert_eq!(written["shape"], json!("box"));
    assert_eq!(written["offset_z_min"], json!(0.0));
    assert!(written.get("offset_x_max").is_none(), "{written}");
    // A wrap writes none of the new fields: saved designs read and write
    // as before.
    let wrap: EnvelopeDef<f64> = serde_json::from_value(json!({"detail": 20})).unwrap();
    assert_eq!(wrap.shape, EnvelopeShape::Wrap);
    assert_eq!(
        serde_json::to_value(&wrap).unwrap(),
        json!({"detail": 20.0})
    );
    assert!(serde_json::from_value::<EnvelopeDef<f64>>(json!({"shape": "cylinder"})).is_err());
}

#[test]
fn offsets_grow_the_box_and_rounding_grows_it_evenly() {
    let b = BoundingBox {
        min: [0.0; 3],
        max: [60.0, 40.0, 50.0],
    };
    let same = sized_box(&b, [0.0; 3], [0.0; 3], 0.0).unwrap();
    assert_eq!((same.min, same.max), (b.min, b.max));
    let grown = sized_box(&b, [5.0, 5.0, 0.0], [5.0, 5.0, 5.0], 0.0).unwrap();
    assert_eq!(grown.min, [-5.0, -5.0, 0.0]);
    assert_eq!(grown.max, [65.0, 45.0, 55.0]);
    // 70 × 50 × 55 to multiples of 25: 75 × 50 × 75, the growth halved.
    let rounded = sized_box(&b, [5.0, 5.0, 0.0], [5.0, 5.0, 5.0], 25.0).unwrap();
    assert_eq!(rounded.min, [-7.5, -5.0, -10.0]);
    assert_eq!(rounded.max, [67.5, 45.0, 65.0]);
    // A size a hair above a multiple from its sum stays that multiple.
    let hair = BoundingBox {
        min: [0.0; 3],
        max: [0.1 + 0.2 + 29.7; 3],
    };
    let kept = sized_box(&hair, [0.0; 3], [0.0; 3], 10.0).unwrap();
    assert!((kept.max[0] - kept.min[0] - 30.0).abs() < 1e-9, "{kept:?}");
    // Negative offsets down to just under half the size; at it, no box.
    assert!(sized_box(&b, [-19.0; 3], [-19.0; 3], 0.0).is_ok());
    let error = sized_box(&b, [-20.0; 3], [-20.0; 3], 0.0).unwrap_err();
    assert!(error.contains("leave no box"), "{error}");
    assert!(sized_box(&b, [f64::NAN; 3], [0.0; 3], 0.0).is_err());
    assert!(sized_box(&b, [0.0; 3], [0.0; 3], -1.0).is_err());
}

/// Square to the component's axes, 5 mm out on every side: a new body,
/// the box primitive named after the feature with its faces by side; the
/// L stays as it was, the size is in the feature's information, and the
/// box follows the offset, the base made longer and the saved design.
#[test]
fn a_box_holds_the_source_and_follows_it() {
    let mut doc = l_bracket();
    let base_body: BodyUid = "F2.b0".parse().unwrap();
    let base = doc.body_shape(base_body).unwrap().clone();
    let added = add(
        &mut doc,
        json!({"type": "envelope", "shape": "box", "offset": 5}),
    );
    assert_eq!(added.name, "Envelope1");
    assert_eq!(added.parameters.len(), 1, "{:?}", added.parameters);
    let uid = added.uid;
    assert_box(&doc, uid, [-5.0, -5.0, -5.0], [65.0, 45.0, 55.0]);
    let body = BodyUid::new(uid, 0);
    assert_eq!(doc.body_name(body), "Envelope1");
    let shape = doc.body_shape(body).unwrap().clone();
    assert!(shape.history.starts_with("box("), "{}", shape.history);
    for role in ["bottom", "top", "side0", "side1", "side2", "side3"] {
        assert!(
            shape.faces.contains(&FaceName::new(uid, role, None)),
            "{role}: {:?}",
            shape.faces
        );
    }
    assert_eq!(
        doc.body_shape(base_body),
        Some(&base),
        "the source is only read"
    );
    let info = doc.infos(uid).join("; ");
    assert!(info.contains("box 70 × 50 × 60 mm"), "{info}");
    // The offset's parameter: 0 is the L's own box.
    doc.set_parameter(&added.parameters[0], 0.0).unwrap();
    assert_box(&doc, uid, [0.0; 3], [60.0, 40.0, 50.0]);
    doc.set_parameter(&added.parameters[0], 5.0).unwrap();
    // The base 80 long: the box follows.
    doc.set_parameter("d1", 80.0).unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_box(&doc, uid, [-5.0, -5.0, -5.0], [85.0, 45.0, 55.0]);
    // Saved and opened again: the same box, the shape kept.
    let saved = doc.to_json();
    assert!(saved.contains("\"shape\":\"box\"") || saved.contains("\"shape\": \"box\""));
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(opened.status(uid), Some(&FeatureStatus::Ok));
    assert_box(&opened, uid, [-5.0, -5.0, -5.0], [85.0, 45.0, 55.0]);
    // A negative offset that leaves nothing fails the feature in words.
    doc.set_parameter(&added.parameters[0], -25.0).unwrap();
    assert!(matches!(
        doc.status(uid),
        Some(FeatureStatus::Failed(m)) if m.contains("leave no box")
    ));
}

/// Per-side offsets override the uniform one on their sides; rounding
/// grows each size to a multiple evenly on both sides.
#[test]
fn per_side_offsets_and_rounding_shape_the_box() {
    let mut doc = l_bracket();
    let sided = add(
        &mut doc,
        json!({"type": "envelope", "shape": "box", "bodies": ["F2.b0", "F4.b0"],
               "offset": 5, "offset_z_min": 0, "offset_x_max": 12}),
    );
    assert_eq!(sided.parameters.len(), 3, "{:?}", sided.parameters);
    assert_box(&doc, sided.uid, [-5.0, -5.0, 0.0], [72.0, 45.0, 55.0]);
    // 70 × 50 × 60 to multiples of 25: 75 × 50 × 75.
    let rounded = add(
        &mut doc,
        json!({"type": "envelope", "shape": "box", "bodies": ["F2.b0", "F4.b0"],
               "offset": 5, "round": 25}),
    );
    assert_box(&doc, rounded.uid, [-7.5, -5.0, -12.5], [67.5, 45.0, 62.5]);
    let info = doc.infos(rounded.uid).join("; ");
    assert!(info.contains("box 75 × 50 × 75 mm"), "{info}");
}

/// Square to a picked frame: a plane through x = 10 facing along x, its x
/// axis along the component's y (its y axis along z). The box's sizes go
/// along that frame (40 along its x, 50 along its y, 60 along its
/// normal), its corner where the frame's lowest coordinates are, and its
/// per-side offsets are the frame's sides: its lowest x is the
/// component's lowest y.
#[test]
fn a_box_is_square_to_a_picked_frame() {
    let mut doc = l_bracket();
    let added = add(
        &mut doc,
        json!({"type": "envelope", "shape": "box",
               "orientation": {"type": "fixed", "origin": [10, 0, 0], "normal": [1, 0, 0],
                               "x_axis": [0, 1, 0]},
               "offset": 2, "offset_x_min": 7}),
    );
    let calls = doc.kernel().calls.borrow().get("transform").copied();
    assert!(calls.is_some_and(|n| n >= 2), "turned copies: {calls:?}");
    // The mock places a box at its frame's corner and sizes it along the
    // component's axes: the corner and the sizes are read from its box.
    let b = bounds(&doc, added.uid);
    let near = |a: [f64; 3], e: [f64; 3]| (0..3).all(|i| (a[i] - e[i]).abs() < 1e-9);
    // In the frame: 0..40 along x grown 7 and 2, 0..50 along y and
    // -10..50 along the normal grown 2: corner (-7, -2, -12), sizes
    // 49 × 54 × 64; the corner is (10 - 12, -7, -2) in the component.
    assert!(near(b.min, [-2.0, -7.0, -2.0]), "{b:?}");
    let size: [f64; 3] = std::array::from_fn(|i| b.max[i] - b.min[i]);
    assert!(near(size, [49.0, 54.0, 64.0]), "{size:?}");
    let info = doc.infos(added.uid).join("; ");
    assert!(info.contains("box 49 × 54 × 64 mm"), "{info}");
    // The upright made higher (the frame's y): the box follows.
    doc.set_parameter("d6", 70.0).unwrap();
    let b = bounds(&doc, added.uid);
    let size: [f64; 3] = std::array::from_fn(|i| b.max[i] - b.min[i]);
    assert!(near(size, [49.0, 74.0, 64.0]), "{size:?}");
    // An orientation that is not a plane is refused.
    let error = doc
        .add_feature(
            &def(json!({"type": "envelope", "shape": "box",
                        "orientation": {"type": "origin", "axis": "x"}})),
            None,
        )
        .unwrap_err();
    assert!(error.to_string().contains("plane"), "{error}");
}

/// A detail size with a box, and a box's values with a wrap, are refused
/// in words; so is a negative rounding.
#[test]
fn the_shapes_refuse_each_others_values() {
    let mut doc = l_bracket();
    let error = doc
        .add_feature(
            &def(json!({"type": "envelope", "shape": "box", "detail": 10})),
            None,
        )
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("detail size is for the Wrap shape"),
        "{error}"
    );
    let error = doc
        .add_feature(&def(json!({"type": "envelope", "offset": 5})), None)
        .unwrap_err();
    assert!(error.to_string().contains("for the Box shape"), "{error}");
    let error = doc
        .add_feature(
            &def(json!({"type": "envelope", "shape": "box", "round": -1})),
            None,
        )
        .unwrap_err();
    assert!(error.to_string().contains("rounding"), "{error}");
    // With nothing in the component there is nothing to hold.
    let mut empty = Document::new(MockKernel::default());
    let added = empty
        .add_feature(&def(json!({"type": "envelope", "shape": "box"})), None)
        .unwrap();
    assert!(matches!(
        empty.status(added.uid),
        Some(FeatureStatus::Failed(m)) if m.contains("no bodies")
    ));
}
