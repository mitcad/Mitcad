// SPDX-License-Identifier: MIT
//! Shaft grooves (mitcad#6397) in documents with the mock kernel: a
//! retaining ring's groove that follows its shaft's diameter, the failure
//! that names the nearest sizes, a chosen size and typed values that stay,
//! E-clips whose shafts overlap, an offset to the far side, a hub's keyway
//! mating a shaft's (also another component's, both turned), the refusals
//! in words, and a design saved and read back. That mate through Replace
//! Component of the shaft and Save Component as Design of the hub and of
//! the shaft (mitcad#6886).

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, GrooveStandard, ShaftGrooveDef, SketchPlane, ValueInput};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{FaceName, SegmentKey};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus, ModelError};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

/// A document whose cuts leave a body's bounds as they are: the mock's
/// round faces are as wide as the bounds.
fn document() -> Document<MockKernel> {
    let doc = Document::new(MockKernel::default());
    doc.kernel().cuts_keep_bounds.set(true);
    doc
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> Result<FeatureUid, ModelError> {
    doc.add_feature(&def(value), None).map(|added| added.uid)
}

fn made(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    let uid = add(doc, value).unwrap();
    ok(doc, uid);
    uid
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    assert_eq!(status(doc, uid), FeatureStatus::Ok, "{uid}");
}

/// What a failed feature says to a person.
fn failure(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match status(doc, uid) {
        FeatureStatus::Failed(error) => error.message,
        other => panic!("expected a failure, got {other:?}"),
    }
}

/// Why a definition is refused, or what its feature fails with; the
/// feature is taken back.
fn rejected(doc: &mut Document<MockKernel>, value: Value) -> String {
    match add(doc, value) {
        Err(error) => error.to_string(),
        Ok(uid) => {
            let message = failure(doc, uid);
            doc.undo();
            message
        }
    }
}

fn set(doc: &mut Document<MockKernel>, name: &str, expression: &str) {
    command(
        doc,
        json!({"cmd": "set_parameter", "name": name, "expression": expression}),
    );
}

/// A round bar on XY about the origin, `diameter` across (the parameter
/// `name`) and `length` up z: its body and side face.
fn bar(
    doc: &mut Document<MockKernel>,
    name: &str,
    diameter: &str,
    length: f64,
) -> (String, String) {
    command(
        doc,
        json!({"cmd": "add_parameter", "name": name, "expression": diameter}),
    );
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let added = doc
        .add_circle(sketch, [0.0, 0.0], &ValueInput::Name(name.into()))
        .unwrap();
    let extrude = made(
        doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": added.region}],
               "extent": {"type": "distance", "distance": length},
               "operation": "new_body"}),
    );
    let side = FaceName::side(extrude, SegmentKey::closed(added.curves[0]));
    (format!("{extrude}.b0"), side.to_string())
}

/// Makes `face` a bore's wall `diameter` across, `length` up z from the
/// origin.
fn bore(doc: &Document<MockKernel>, face: &str, diameter: f64, length: f64) {
    bore_in(doc.kernel(), face, diameter, length);
}

/// [`bore`] in a kernel no document has yet.
fn bore_in(kernel: &MockKernel, face: &str, diameter: f64, length: f64) {
    kernel.face_cylinders.borrow_mut().insert(
        face.to_owned(),
        Cylinder {
            axis: Axis {
                origin: [0.0; 3],
                direction: [0.0, 0.0, 1.0],
            },
            radius: diameter / 2.0,
            length,
            internal: true,
        },
    );
}

fn groove(on: &(String, String), extra: Value) -> Value {
    let mut value = json!({"type": "shaft_groove", "body": on.0, "face": on.1});
    for (k, v) in extra.as_object().unwrap() {
        value[k] = v.clone();
    }
    value
}

/// The feature's own size parameter: its name and value.
fn size(doc: &Document<MockKernel>, uid: FeatureUid) -> (String, f64) {
    let FeatureDef::ShaftGroove(def) = &doc.feature(uid).unwrap().def else {
        panic!("{uid} is no shaft groove");
    };
    let id = def.size_parameter.expect("its size parameter");
    let params = doc.parameters();
    (params.name(id), params.value(id).unwrap())
}

/// Where the feature's last tool starts and how far it goes: a ring's near
/// wall and width, a keyway's sketch outside the material and its depth
/// from there.
fn tool(doc: &Document<MockKernel>, uid: FeatureUid) -> ([f64; 3], f64) {
    let lead = format!("gear_sweep {uid} at ");
    let specs = doc.kernel().specs.borrow();
    let spec = specs
        .iter()
        .rev()
        .find_map(|s| s.strip_prefix(&lead))
        .unwrap_or_else(|| panic!("no sweep of {uid}"));
    let (origin, rest) = spec.split_once(" curves ").unwrap();
    let length = rest
        .split_once(" length ")
        .and_then(|(_, rest)| rest.split_once(' '))
        .map(|(length, _)| length.parse().unwrap())
        .unwrap();
    (serde_json::from_str(origin).unwrap(), length)
}

/// The groove's frame, in its component's coordinates.
fn frame(doc: &Document<MockKernel>, uid: FeatureUid) -> Transform {
    doc.last_result()
        .result(uid)
        .and_then(|r| r.output.as_ref())
        .and_then(|o| o.extras.mounts.as_ref())
        .and_then(|m| m.get("groove").copied())
        .unwrap_or_else(|| panic!("{uid} has no frame groove"))
}

fn z_of(frame: &Transform) -> [f64; 3] {
    std::array::from_fn(|r| frame.linear[r][2])
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1.0e-6, "{a} is not {b}");
}

fn near3(a: [f64; 3], b: [f64; 3]) {
    assert!(
        (0..3).all(|i| (a[i] - b[i]).abs() < 1.0e-6),
        "{a:?} is not {b:?}"
    );
}

const RING: &str = "retaining_ring";

#[test]
fn a_ring_groove_follows_the_shafts_diameter() {
    let mut doc = document();
    let shaft = bar(&mut doc, "shaft_d", "25 mm", 60.0);
    let uid = made(&mut doc, groove(&shaft, json!({"kind": RING})));
    assert_eq!(size(&doc, uid), ("ring_size1".to_owned(), 25.0));
    // DIN 471's groove for 25: 1.3 wide, at its smallest margin of 1.7.
    let (at, width) = tool(&doc, uid);
    near3(at, [0.0, 0.0, 1.7]);
    near(width, 1.3);
    // The ring's frame: on the axis at the far wall, out of it.
    let seat = frame(&doc, uid);
    near3(seat.translation, [0.0, 0.0, 3.0]);
    near3(z_of(&seat), [0.0, 0.0, -1.0]);

    // The shaft made 30: the ring for 30, 1.6 wide at 2.1.
    set(&mut doc, "shaft_d", "30 mm");
    ok(&doc, uid);
    assert_eq!(size(&doc, uid), ("ring_size1".to_owned(), 30.0));
    let (at, width) = tool(&doc, uid);
    near3(at, [0.0, 0.0, 2.1]);
    near(width, 1.6);
    near3(frame(&doc, uid).translation, [0.0, 0.0, 3.7]);
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));

    // Picked nearer the top, it is measured from there, and Flip from the
    // other end again.
    let top = made(
        &mut doc,
        groove(
            &shaft,
            json!({"kind": RING, "near": [15, 0, 58], "offset": 10}),
        ),
    );
    near3(tool(&doc, top).0, [0.0, 0.0, 50.0]);
    near3(z_of(&frame(&doc, top)), [0.0, 0.0, 1.0]);
    let flipped = made(
        &mut doc,
        groove(
            &shaft,
            json!({"kind": RING, "near": [15, 0, 58], "flip": true, "offset": 10}),
        ),
    );
    near3(tool(&doc, flipped).0, [0.0, 0.0, 10.0]);
}

#[test]
fn a_diameter_without_a_size_fails_with_the_nearest() {
    let mut doc = document();
    let shaft = bar(&mut doc, "shaft_d", "25 mm", 60.0);
    let uid = made(&mut doc, groove(&shaft, json!({"kind": RING})));
    set(&mut doc, "shaft_d", "23 mm");
    assert_eq!(
        failure(&doc, uid),
        "DIN 471 has no ring for a 23 mm shaft. The nearest sizes are 22 mm and 24 mm: \
         change the shaft, select a Size or use Custom Ring Groove."
    );
    // It is about the picked face, which only the agents' text names.
    let FeatureStatus::Failed(error) = status(&doc, uid) else {
        unreachable!("it failed above");
    };
    assert_eq!(error.places.len(), 1, "{error:?}");
    assert!(error.agent_text().contains(&shaft.1), "{error:?}");
    // The query says the same before anything is cut.
    let sizes = query(
        &doc,
        json!({"query": "shaft_groove_sizes", "face": {"body": shaft.0, "face": shaft.1},
               "standard": "din_471"}),
    );
    assert_eq!(sizes["hole"], false, "{sizes}");
    assert_eq!(sizes["standards"][0]["by_diameter"], Value::Null, "{sizes}");
    assert_eq!(
        sizes["standards"][0]["message"],
        failure(&doc, uid),
        "{sizes}"
    );

    set(&mut doc, "shaft_d", "25 mm");
    ok(&doc, uid);
    assert_eq!(size(&doc, uid).1, 25.0);

    // Keys: over 6 up to 500 mm.
    let thin = bar(&mut doc, "pin_d", "5 mm", 20.0);
    assert_eq!(
        rejected(&mut doc, groove(&thin, json!({"kind": "keyway"}))),
        "DIN 6885-1 has no key for a 5 mm shaft. Its keys are for shafts over 6 mm up to 500 mm: \
         change the shaft or select a Size."
    );
}

#[test]
fn a_chosen_size_stays_and_warns() {
    let mut doc = document();
    let shaft = bar(&mut doc, "shaft_d", "24.98 mm", 60.0);
    let by_diameter = rejected(&mut doc, groove(&shaft, json!({"kind": RING})));
    assert!(
        by_diameter.contains("no ring for a 24.98 mm shaft"),
        "{by_diameter}"
    );
    let uid = made(&mut doc, groove(&shaft, json!({"kind": RING, "size": 25})));
    assert_eq!(size(&doc, uid).1, 25.0);
    assert_eq!(
        doc.warnings(uid),
        ["The ring of size 25 is for a 25 mm shaft: this shaft is 24.98 mm."]
    );
    set(&mut doc, "shaft_d", "30 mm");
    ok(&doc, uid);
    assert_eq!(size(&doc, uid).1, 25.0);
    assert_eq!(doc.warnings(uid).len(), 1);

    // Nearer the end than the standard asks for.
    set(&mut doc, "shaft_d", "25 mm");
    let close = made(&mut doc, groove(&shaft, json!({"kind": RING, "offset": 1})));
    assert_eq!(
        doc.warnings(close),
        ["The groove is 1 mm from the shaft's end: DIN 471 asks for at least 1.7 mm."]
    );

    // A keyway shorter than any key of its width.
    let short = made(
        &mut doc,
        groove(
            &shaft,
            json!({"kind": "keyway", "offset": 20, "length": 12}),
        ),
    );
    assert_eq!(
        doc.warnings(short),
        ["No standard key fits this keyway: the shortest key 8 mm wide is 18 mm long."]
    );
    // No such size.
    let unknown = rejected(&mut doc, groove(&shaft, json!({"kind": RING, "size": 23})));
    assert_eq!(
        unknown,
        "DIN 471 has no size 23 mm. The nearest sizes are 22 mm and 24 mm."
    );
}

#[test]
fn typed_values_replace_the_tables() {
    let mut doc = document();
    let shaft = bar(&mut doc, "shaft_d", "25 mm", 60.0);
    let uid = made(
        &mut doc,
        groove(
            &shaft,
            json!({"kind": RING, "width": 2, "diameter": 22, "offset": 5}),
        ),
    );
    let (at, width) = tool(&doc, uid);
    near3(at, [0.0, 0.0, 5.0]);
    near(width, 2.0);
    // They stay when the size follows the shaft.
    set(&mut doc, "shaft_d", "30 mm");
    ok(&doc, uid);
    assert_eq!(size(&doc, uid).1, 30.0);
    near(tool(&doc, uid).1, 2.0);
    let outside = rejected(
        &mut doc,
        groove(&shaft, json!({"kind": RING, "diameter": 30})),
    );
    assert_eq!(
        outside,
        "The groove's bottom, 30 mm across, is not below the shaft's surface of 30 mm."
    );

    // A keyway's typed depth: from 1 mm outside the shaft.
    let key = made(
        &mut doc,
        groove(
            &shaft,
            json!({"kind": "keyway", "offset": 20, "depth": 3, "width": 9}),
        ),
    );
    near(tool(&doc, key).1, 4.0);
    assert_eq!(size(&doc, key), ("key_size1".to_owned(), 8.0));

    // A custom groove has no size of its own and needs both values.
    let custom = made(
        &mut doc,
        groove(
            &shaft,
            json!({"kind": "custom", "width": 3, "diameter": 20, "offset": 10}),
        ),
    );
    let (at, width) = tool(&doc, custom);
    near3(at, [0.0, 0.0, 10.0]);
    near(width, 3.0);
    let FeatureDef::ShaftGroove(def) = &doc.feature(custom).unwrap().def else {
        panic!("no shaft groove");
    };
    assert_eq!(def.size_parameter, None);
    let half = rejected(
        &mut doc,
        groove(&shaft, json!({"kind": "custom", "width": 3})),
    );
    assert!(
        half.contains("needs its width and its bottom diameter"),
        "{half}"
    );
}

#[test]
fn e_clip_sizes_overlap_and_the_largest_is_taken() {
    let mut doc = document();
    // 28 mm: the clips 19 (shafts of 20 to 31) and 24 (25 to 38).
    let shaft = bar(&mut doc, "shaft_d", "28 mm", 60.0);
    let clip = |extra: Value| {
        let mut value = json!({"kind": RING, "standard": "din_6799"});
        for (k, v) in extra.as_object().unwrap() {
            value[k] = v.clone();
        }
        value
    };
    let uid = made(&mut doc, groove(&shaft, clip(json!({}))));
    assert_eq!(size(&doc, uid).1, 24.0);
    near(tool(&doc, uid).1, 2.05);
    // The smaller one by its Size, without a warning: it fits too.
    let small = made(
        &mut doc,
        groove(&shaft, clip(json!({"size": 19, "offset": 20}))),
    );
    assert_eq!(size(&doc, small).1, 19.0);
    assert!(doc.warnings(small).is_empty(), "{:?}", doc.warnings(small));
}

#[test]
fn offset_to_the_far_side() {
    let mut doc = document();
    let shaft = bar(&mut doc, "shaft_d", "25 mm", 60.0);
    // A bearing 15 wide and a ring 1.2 thick: the wall the ring bears on is
    // 16.2 from the end.
    let uid = made(
        &mut doc,
        groove(
            &shaft,
            json!({"kind": RING, "offset": 16.2, "offset_to": "far_side"}),
        ),
    );
    near3(frame(&doc, uid).translation, [0.0, 0.0, 16.2]);
    near3(tool(&doc, uid).0, [0.0, 0.0, 14.9]);
    // Without an offset the groove is where the near side's is.
    let own = made(
        &mut doc,
        groove(&shaft, json!({"kind": RING, "offset_to": "far_side"})),
    );
    near3(tool(&doc, own).0, [0.0, 0.0, 1.7]);
    // Closer than the groove is wide.
    let before = rejected(
        &mut doc,
        groove(
            &shaft,
            json!({"kind": RING, "offset": 1, "offset_to": "far_side"}),
        ),
    );
    assert_eq!(
        before,
        "The groove starts before the end of the face: it is 1.3 mm wide and its far side is 1 mm from the end."
    );
}

/// A placement turned `degrees` about z and moved `up` along it.
fn turned(degrees: f64, up: f64) -> Transform {
    Transform::translation([0.0, 0.0, up])
        .after(&Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], degrees.to_radians()).unwrap())
}

#[test]
fn a_bores_keyway_mates_the_shafts() {
    // In one component: the hub's keyway over the shaft's.
    let mut doc = document();
    let shaft = bar(&mut doc, "shaft_d", "25 mm", 60.0);
    let key = made(
        &mut doc,
        groove(
            &shaft,
            json!({"kind": "keyway", "offset": 5, "length": 32, "angle": "90 deg"}),
        ),
    );
    // Its frame: in the middle of the bottom, 8.5 from the axis, z out of
    // the shaft and x along it.
    let bottom = frame(&doc, key);
    near3(bottom.translation, [0.0, 8.5, 21.0]);
    near3(z_of(&bottom), [0.0, 1.0, 0.0]);
    near3(bottom.apply_vector([1.0, 0.0, 0.0]), [0.0, 0.0, 1.0]);
    let hub = bar(&mut doc, "hub_d", "60 mm", 20.0);
    bore(&doc, &hub.1, 25.0, 20.0);
    let inside = made(&mut doc, groove(&hub, mate_of(key)));
    assert_eq!(size(&doc, inside).1, 8.0);
    // The whole bore's length, 3.3 deep on the shaft's side.
    let seat = frame(&doc, inside);
    near3(seat.translation, [0.0, 15.8, 10.0]);
    near3(z_of(&seat), [0.0, -1.0, 0.0]);
    // The shaft's keyway made for another key: the hub's follows it.
    set(&mut doc, "shaft_d", "35 mm");
    ok(&doc, key);
    assert_eq!(size(&doc, inside).1, 10.0);
    assert_eq!(
        doc.warnings(inside),
        ["The key 10 mm wide is for bores over 30 mm up to 38 mm: this bore is 25 mm."]
    );

    // Two components, the shaft's turned 90 degrees and the hub's 30.
    let mut doc = document();
    let shaft_at = turned(90.0, 0.0);
    doc.create_component(Some("Shaft"), shaft_at, true).unwrap();
    let shaft = bar(&mut doc, "shaft_d", "25 mm", 60.0);
    let key = made(
        &mut doc,
        groove(&shaft, json!({"kind": "keyway", "angle": "10 deg"})),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let mut hub_at = turned(30.0, 10.0);
    doc.create_component(Some("Hub"), hub_at, true).unwrap();
    let hub = bar(&mut doc, "hub_d", "60 mm", 20.0);
    bore(&doc, &hub.1, 25.0, 20.0);
    let link = json!({"source": "O1", "target": "O2"});
    let inside = made(
        &mut doc,
        groove(
            &hub,
            json!({"kind": "keyway", "mate": key, "mate_link": link}),
        ),
    );
    // In the assembly the two bottoms face each other.
    let faces = |doc: &Document<MockKernel>, hub_at: &Transform| {
        let out = shaft_at.apply_vector(z_of(&frame(doc, key)));
        let back = hub_at.apply_vector(z_of(&frame(doc, inside)));
        near3(out, back.map(|v| -v));
    };
    faces(&doc, &hub_at);
    // The hub turned on the shaft: its keyway turns back with it.
    hub_at = turned(45.0, 10.0);
    doc.set_occurrence_transform(OccurrenceUid(2), hub_at, false)
        .unwrap();
    ok(&doc, inside);
    faces(&doc, &hub_at);
    let entry = doc.feature(inside).unwrap();
    let used = mitcad_model::internal::joints::referenced_occurrences(&entry.def);
    assert!(used.contains(&OccurrenceUid(1)) && used.contains(&OccurrenceUid(2)));

    // The shaft's keyway suppressed: the hub's says so.
    doc.set_suppressed(key, true).unwrap();
    assert!(
        failure(&doc, inside)
            .contains("the shaft's keyway it mates with is not made at this point of the timeline"),
        "{}",
        failure(&doc, inside)
    );
    doc.set_suppressed(key, false).unwrap();
    ok(&doc, inside);
    let unlinked = rejected(&mut doc, groove(&hub, mate_of(key)));
    assert!(
        unlinked.contains("pick the shaft's keyway in its occurrence"),
        "{unlinked}"
    );
}

fn mate_of(key: FeatureUid) -> Value {
    json!({"kind": "keyway", "mate": key})
}

#[test]
fn wrong_faces_are_refused_in_words() {
    let mut doc = document();
    let shaft = bar(&mut doc, "shaft_d", "25 mm", 12.0);
    let hub = bar(&mut doc, "hub_d", "60 mm", 20.0);
    bore(&doc, &hub.1, 25.0, 20.0);
    assert_eq!(
        rejected(
            &mut doc,
            groove(&hub, json!({"kind": RING, "standard": "din_471"}))
        ),
        "DIN 471 is for shafts, and this face is a bore: use DIN 472."
    );
    assert_eq!(
        rejected(
            &mut doc,
            groove(&shaft, json!({"kind": RING, "standard": "din_472"}))
        ),
        "DIN 472 is for bores, and this face is a shaft: use DIN 471."
    );
    // Left out, the standard is the face's.
    let ring = made(&mut doc, groove(&hub, json!({"kind": RING})));
    near(tool(&doc, ring).1, 1.3);
    near3(tool(&doc, ring).0, [0.0, 0.0, 1.8]);

    assert_eq!(
        rejected(
            &mut doc,
            groove(&shaft, json!({"kind": RING, "offset": 11}))
        ),
        "The groove runs past the end of the face: the face is 12 mm long, the groove ends at 12.3 mm."
    );
    // A mate that is no keyway, and one picked for a shaft.
    let no_key = rejected(&mut doc, groove(&hub, mate_of(ring)));
    assert!(
        no_key.contains("Pick a face of a shaft's keyway."),
        "{no_key}"
    );
    let key = made(
        &mut doc,
        groove(&shaft, json!({"kind": "keyway", "length": 10})),
    );
    assert_eq!(
        rejected(&mut doc, groove(&shaft, mate_of(key))),
        "Mate With is for a hub's keyway: pick the wall of its bore."
    );
    // No round face, and no such field.
    let flat = (shaft.0.clone(), format!("{}:end", &shaft.0[..2]));
    let refused = rejected(&mut doc, groove(&flat, json!({"kind": RING})));
    assert!(!refused.is_empty());
    let field = rejected(&mut doc, groove(&shaft, json!({"kind": RING, "depth": 2})));
    assert!(
        field.contains("a retaining ring's groove takes no depth"),
        "{field}"
    );
}

#[test]
fn saved_and_read_back() {
    let mut doc = document();
    let shaft = bar(&mut doc, "shaft_d", "25 mm", 60.0);
    let ring = made(&mut doc, groove(&shaft, json!({"kind": RING})));
    let key = made(
        &mut doc,
        groove(
            &shaft,
            json!({"kind": "keyway", "offset": 10, "ends": "square", "fit": "tight"}),
        ),
    );
    // Its own parameters are read only, and the groove does not use them.
    let own = doc
        .command(&json!({"cmd": "set_parameter", "name": "ring_size1", "value": 30}).to_string());
    assert!(own.is_err(), "{own:?}");
    let itself = doc.command(
        &json!({"cmd": "edit_feature", "uid": ring,
                "def": groove(&shaft, json!({"kind": RING, "offset": "ring_size1"}))})
        .to_string(),
    );
    assert!(itself.is_err(), "{itself:?}");

    let kernel = MockKernel::default();
    kernel.cuts_keep_bounds.set(true);
    let mut reopened = Document::from_json(&doc.to_json(), kernel).unwrap();
    reopened.recompute();
    for uid in [ring, key] {
        let shown = |doc: &Document<MockKernel>| {
            query(doc, json!({"query": "feature", "uid": uid}))["def"].clone()
        };
        assert_eq!(shown(&reopened), shown(&doc), "{uid}");
        ok(&reopened, uid);
        assert_eq!(size(&reopened, uid), size(&doc, uid), "{uid}");
    }
    // It follows its shaft there too, with the same parameters.
    set(&mut reopened, "shaft_d", "30 mm");
    ok(&reopened, ring);
    assert_eq!(size(&reopened, ring), ("ring_size1".to_owned(), 30.0));
    let names: Vec<String> = query(&reopened, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["name"].as_str())
        .filter(|name| name.contains("_size") || name.contains("_length"))
        .map(str::to_owned)
        .collect();
    assert_eq!(names, ["ring_size1", "key_size1", "key_length1"]);
}

// ---------------------------------------------------------------------------
// The mate through Replace Component and Save Component as Design
// (mitcad#6886), as a Shaft Spline's (mitcad#6486, mitcad#6500)

/// Where the shaft's component is placed.
fn shaft_place() -> Transform {
    turned(90.0, 0.0)
}

/// Where the hub's component is placed.
fn hub_place() -> Transform {
    turned(30.0, 10.0)
}

/// A shaft's component `name` at [`shaft_place`], a bar `across` with
/// `grooves` cut into it in turn: those.
fn shaft_component(
    doc: &mut Document<MockKernel>,
    name: &str,
    across: &str,
    grooves: &[Value],
) -> Vec<FeatureUid> {
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some(name), shaft_place(), true)
        .unwrap();
    let shaft = bar(doc, &format!("{name}_d"), across, 60.0);
    let cut = grooves
        .iter()
        .map(|extra| made(doc, groove(&shaft, extra.clone())))
        .collect();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    cut
}

/// A hub's component `name` at [`hub_place`], its bore 25 across with a
/// keyway of the fields `extra`: that keyway.
fn hub_component(doc: &mut Document<MockKernel>, name: &str, extra: Value) -> FeatureUid {
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some(name), hub_place(), true).unwrap();
    let hub = bar(doc, &format!("{name}_d"), "60 mm", 20.0);
    bore(doc, &hub.1, 25.0, 20.0);
    let inside = made(doc, groove(&hub, extra));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    inside
}

/// A keyway mating `key`, seen from the occurrence `target` in `source`.
fn mate_in(key: FeatureUid, source: &str, target: &str) -> Value {
    json!({"kind": "keyway", "mate": key, "mate_link": {"source": source, "target": target}})
}

/// The hub's keyway faces the shaft's in the assembly.
fn on_the_key(doc: &Document<MockKernel>, key: FeatureUid, inside: FeatureUid) {
    let out = shaft_place().apply_vector(z_of(&frame(doc, key)));
    let back = hub_place().apply_vector(z_of(&frame(doc, inside)));
    near3(out, back.map(|v| -v));
}

#[test]
fn a_replaced_shafts_keyway_is_the_hubs_mate_again_or_is_listed_as_not_found() {
    // In all occurrences and in This one: the code differs (the old
    // component goes, or stays).
    for all in [true, false] {
        let mut doc = document();
        let old = shaft_component(
            &mut doc,
            "Shaft",
            "25 mm",
            &[json!({"kind": "keyway", "angle": "10 deg"})],
        )[0];
        // The replacement is thicker, its keyway elsewhere, after a ring's
        // groove: the same feature type, but no mate for a hub.
        let ring = json!({"kind": RING});
        let new = shaft_component(
            &mut doc,
            "ShaftB",
            "35 mm",
            &[
                ring.clone(),
                json!({"kind": "keyway", "offset": 20, "angle": "35 deg"}),
            ],
        )[1];
        // A shaft with a ring's groove alone, and a sleeve whose one keyway
        // mates another shaft's.
        shaft_component(&mut doc, "Plain", "25 mm", &[ring]);
        hub_component(&mut doc, "Sleeve", mate_in(new, "O2", "O4"));
        let inside = hub_component(&mut doc, "Hub", mate_in(old, "O1", "O5"));
        on_the_key(&doc, old, inside);
        near(size(&doc, inside).1, 8.0);
        let hub_name = doc.feature(inside).unwrap().name.clone();

        let reply = command(
            &mut doc,
            json!({"cmd": "replace_component", "occurrence": "O1", "all": all,
                   "with": "ShaftB"}),
        );
        assert_eq!(reply["unmatched"], 0, "{reply}");
        assert_eq!(reply["removed"], all, "{reply}");
        let rows = reply["references"].as_array().unwrap();
        assert_eq!(rows.len(), 1, "{reply}");
        assert_eq!(rows[0]["feature"], json!(inside), "{reply}");
        assert_eq!(rows[0]["feature_name"], hub_name, "{reply}");
        assert_eq!(rows[0]["slot"], "mate", "{reply}");
        assert_eq!(rows[0]["matched"], "name", "{reply}");
        // The hub's keyway mates the replacement's, for its key and on its
        // side.
        ok(&doc, inside);
        let feature = query(&doc, json!({"query": "feature", "uid": inside}));
        assert_eq!(feature["def"]["mate"], json!(new), "{feature}");
        assert_eq!(
            feature["def"]["mate_link"],
            json!({"source": "O1", "target": "O5"}),
            "{feature}"
        );
        near(size(&doc, inside).1, 10.0);
        on_the_key(&doc, new, inside);
        assert_eq!(doc.feature(old).is_none(), all);
        doc.undo();
        ok(&doc, inside);
        on_the_key(&doc, old, inside);

        // Without a shaft's keyway: listed, and the hub's stays and says so.
        let words = "the component it mates with has no such keyway: pick the shaft's keyway";
        for without in ["Sleeve", "Plain"] {
            let reply = command(
                &mut doc,
                json!({"cmd": "replace_component", "occurrence": "O1", "all": all,
                       "with": without}),
            );
            assert_eq!(reply["unmatched"], 1, "{without}: {reply}");
            let rows = reply["references"].as_array().unwrap();
            assert_eq!(rows.len(), 1, "{without}: {reply}");
            assert_eq!(rows[0]["feature"], json!(inside), "{without}: {reply}");
            assert_eq!(rows[0]["slot"], "mate", "{without}: {reply}");
            assert_eq!(rows[0]["matched"], Value::Null, "{without}: {reply}");
            assert_eq!(
                rows[0]["message"],
                "the replacement has no shaft keyway that matches it; it stays, marked as \
                 broken, until it is given new geometry"
            );
            let said = failure(&doc, inside);
            assert!(said.contains(words), "{without}: {said}");
            if without == "Sleeve" {
                doc.undo();
                ok(&doc, inside);
            }
        }
        // The design reads back with it.
        let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
        opened.recompute();
        let said = failure(&opened, inside);
        assert!(said.contains(words), "{said}");
        // Given the other shaft's keyway, seen in its occurrence, it is
        // made again.
        let on = match &doc.feature(inside).unwrap().def {
            FeatureDef::ShaftGroove(g) => (g.body.to_string(), g.face.to_string()),
            other => panic!("a shaft groove, got {other:?}"),
        };
        doc.edit_feature(inside, &def(groove(&on, mate_in(new, "O2", "O5"))))
            .unwrap();
        ok(&doc, inside);
        on_the_key(&doc, new, inside);
    }
}

/// The one groove of a design saved from the hub.
fn only_groove(doc: &Document<MockKernel>) -> (FeatureUid, ShaftGrooveDef<f64>) {
    let grooves: Vec<_> = doc
        .features()
        .filter_map(|f| match &f.def {
            FeatureDef::ShaftGroove(g) => Some((f.uid, g)),
            _ => None,
        })
        .collect();
    assert_eq!(grooves.len(), 1);
    let (uid, groove) = grooves[0];
    let values = groove
        .map_params(&mut |_, id| doc.parameters().value(*id).ok_or(()))
        .unwrap();
    (uid, values)
}

/// Saves the hub as a design at `path` and opens it, its bore as the kernel
/// gives it: the command's answer and the design.
fn hub_saved(doc: &mut Document<MockKernel>, path: &Path) -> (Value, Document<MockKernel>) {
    let reply = command(
        doc,
        json!({"cmd": "save_component_as_design", "component": "Hub", "path": path}),
    );
    let text = std::fs::read_to_string(path).unwrap();
    // The bore's name in the new design, read from it.
    let read = Document::from_json(&text, MockKernel::default()).unwrap();
    let wall = only_groove(&read).1.face.to_string();
    let kernel = MockKernel::default();
    kernel.cuts_keep_bounds.set(true);
    bore_in(&kernel, &wall, 25.0, 20.0);
    let mut opened = Document::from_json(&text, kernel).unwrap();
    opened.recompute();
    (reply, opened)
}

#[test]
fn a_hub_saved_as_a_design_keeps_its_mates_size_and_angle_as_its_own() {
    let dir = mitcad_model::testing::unique_temp_dir("6886-hub");
    let mut doc = document();
    // A key of 1/4 inch by the shaft's diameter, its keyway a typed width.
    let key = shaft_component(
        &mut doc,
        "Shaft",
        "25 mm",
        &[
            json!({"kind": "keyway", "standard": "asme_b17_1", "width": 6.5, "fit": "tight",
                 "angle": "10 deg"}),
        ],
    )[0];
    let mut mated = mate_in(key, "O1", "O2");
    mated["length"] = json!(15);
    let inside = hub_component(&mut doc, "Hub", mated);
    near(size(&doc, inside).1, 6.35);
    let hub_name = doc.feature(inside).unwrap().name.clone();

    // The dialog lists the mate before saving.
    let asked = json!({"query": "save_component_as_design", "component": "Hub"});
    let listed = query(&doc, asked.clone());
    assert_eq!(listed["blocked"], Value::Null, "{listed}");
    let rows = listed["references"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{listed}");
    assert_eq!(rows[0]["feature"], json!(inside), "{listed}");
    assert_eq!(rows[0]["kind"], "mate", "{listed}");
    assert_eq!(rows[0]["target"], "Shaft:1", "{listed}");
    assert_eq!(rows[0]["frozen"], true, "{listed}");
    assert_eq!(
        rows[0]["message"],
        format!("{hub_name}: its mate in Shaft:1, frozen at its current geometry")
    );

    // Saved: the shaft's standard, size and width are the keyway's own, its
    // angle the one it has in the hub (10 + 90 - 30 degrees), and the design
    // is unchanged.
    let before = doc.to_json();
    let (reply, opened) = hub_saved(&mut doc, &dir.join("Hub.mitcad"));
    assert_eq!(reply["references"], listed["references"], "{reply}");
    assert_eq!(doc.to_json(), before);
    let check = |groove: &ShaftGrooveDef<f64>| {
        assert_eq!(groove.mate, None);
        assert_eq!(groove.mate_link, None);
        assert_eq!(groove.standard, Some(GrooveStandard::AsmeB17));
        near(groove.size.unwrap(), 6.35);
        near(groove.width.unwrap(), 6.5);
        near(groove.angle.unwrap().to_degrees(), 70.0);
        // Its own length stays; the fit is the shaft's.
        near(groove.length.unwrap(), 15.0);
        assert_eq!(groove.fit, None);
        assert_eq!(groove.depth, None);
    };
    let same = |opened: &Document<MockKernel>, doc: &Document<MockKernel>, saved: FeatureUid| {
        ok(opened, saved);
        near(size(opened, saved).1, 6.35);
        let (theirs, ours) = (frame(opened, saved), frame(doc, inside));
        near3(theirs.translation, ours.translation);
        near3(z_of(&theirs), z_of(&ours));
    };
    let (saved, values) = only_groove(&opened);
    check(&values);
    same(&opened, &doc, saved);

    // Suppressed, the hub's keyway has no result of its own: its angle is
    // read from the shaft's, and it is right once it is unsuppressed.
    doc.set_suppressed(inside, true).unwrap();
    let (reply, mut opened) = hub_saved(&mut doc, &dir.join("Suppressed.mitcad"));
    assert_eq!(reply["references"][0]["frozen"], true, "{reply}");
    let (saved, values) = only_groove(&opened);
    check(&values);
    opened.set_suppressed(saved, false).unwrap();
    doc.set_suppressed(inside, false).unwrap();
    ok(&doc, inside);
    same(&opened, &doc, saved);

    // Without the shaft's keyway there is no angle to keep: refused, naming
    // what is left.
    doc.set_suppressed(key, true).unwrap();
    let blocked = query(&doc, asked);
    let words = format!("Hub cannot be saved as a design: {hub_name} refers to Shaft:1");
    assert!(
        blocked["blocked"]
            .as_str()
            .is_some_and(|b| b.contains(&words)),
        "{blocked}"
    );
    mitcad_model::testing::remove_temp(&dir);
}

/// Save Component as Design of a shaft with Replace with a Link takes its
/// keyway out of this design: refused in words while a hub outside mates
/// with it, and done once the hub's keyway has its own size and angle.
#[test]
fn a_shaft_is_not_replaced_by_a_link_while_a_hub_mates_its_keyway() {
    let dir = mitcad_model::testing::unique_temp_dir("6886-shaft-link");
    let mut doc = document();
    let key = shaft_component(&mut doc, "Shaft", "25 mm", &[json!({"kind": "keyway"})])[0];
    let inside = hub_component(&mut doc, "Hub", mate_in(key, "O1", "O2"));
    let key_name = doc.feature(key).unwrap().name.clone();
    let hub_name = doc.feature(inside).unwrap().name.clone();

    // The hub's keyway is named, no file is written and the design stays as
    // it was.
    let path = dir.join("Shaft.mitcad");
    let save = json!({"cmd": "save_component_as_design", "component": "Shaft", "base": dir,
                      "path": path, "replace": true});
    let before = doc.to_json();
    let error = doc.command(&save.to_string()).unwrap_err().to_string();
    let words = format!(
        "Shaft cannot be replaced by a link while {hub_name} mates with {key_name} in it: a \
         linked component keeps no keyways to mate with; give {hub_name} its own size and angle \
         first"
    );
    assert!(error.contains(&words), "{error}");
    assert!(!path.exists());
    assert_eq!(doc.to_json(), before);
    ok(&doc, inside);

    // As the words say: with its own size and angle the hub's keyway does
    // not need the shaft's, and the link replaces the shaft.
    let on = match &doc.feature(inside).unwrap().def {
        FeatureDef::ShaftGroove(g) => (g.body.to_string(), g.face.to_string()),
        other => panic!("a shaft groove, got {other:?}"),
    };
    doc.edit_feature(
        inside,
        &def(groove(
            &on,
            json!({"kind": "keyway", "size": 8, "angle": "60 deg"}),
        )),
    )
    .unwrap();
    ok(&doc, inside);
    command(&mut doc, save);
    assert!(path.exists());
    assert!(doc.feature(key).is_none());
    ok(&doc, inside);
    mitcad_model::testing::remove_temp(&dir);
}
