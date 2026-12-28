// SPDX-License-Identifier: MIT
//! Living Hinge (mitcad#7214) in documents with the mock kernel: one sweep
//! of all the slits and one cut, what is told, the slits' names through a
//! longer plate, targets, a parameter change, undo, save and reopen, a
//! piece that comes off, a whole sketch text as the area (mitcad#7533), and
//! the refusals in words.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::features::cell_grid::cell_curve;
use mitcad_model::features::living_hinge::EdgeSlits;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{FaceName, SegmentKey};
use mitcad_model::{Document, FeatureDef, FeatureStatus, ModelError};
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, value: Value) -> Result<FeatureUid, ModelError> {
    doc.add_feature(&def(value), None).map(|added| added.uid)
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn error(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match status(doc, uid) {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

fn calls(doc: &Document<MockKernel>, name: &str) -> usize {
    doc.kernel().calls.borrow().get(name).copied().unwrap_or(0)
}

fn sweeps_of(doc: &Document<MockKernel>, feature: FeatureUid) -> Vec<String> {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with(&format!("extrude {feature} ")))
        .cloned()
        .collect()
}

fn remarks(doc: &Document<MockKernel>, uid: FeatureUid) -> Vec<String> {
    doc.remarks(uid).iter().map(|(m, _)| m.clone()).collect()
}

fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    // The plate's flat faces, which the feature lists.
    kernel.lists_geometry.set(true);
    kernel
}

/// A plate: Sketch1 (F1) with a 100 x 60 rectangle from the origin (d1, d2)
/// extruded 3 (d3) by Extrude1 (F2) into F2.b0; Sketch2 (F3) on the same
/// plane with the area, from x 30 to 70 over the plate's whole width.
struct Plate {
    doc: Document<MockKernel>,
    body: BodyUid,
    area: FeatureUid,
    region: String,
}

fn plate() -> Plate {
    let mut doc = Document::new(kernel());
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(100.0), &num(60.0))
        .unwrap()
        .region;
    let extruded = doc
        .add_feature(&extrude(sketch, &[&region], 3.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    let area = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(area, [30.0, 0.0], &num(40.0), &num(60.0))
        .unwrap()
        .region
        .to_string();
    Plate {
        doc,
        body: BodyUid::new(extruded, 0),
        area,
        region,
    }
}

impl Plate {
    fn hinge(&self, extra: Value) -> Value {
        let mut value = json!({"type": "living_hinge",
            "profiles": [{"sketch": self.area, "region": self.region}],
            "slit_length": 20, "gap": 3, "pitch": 1.5, "slit_width": 0.2,
            "through_all": true, "angle": "90 deg"});
        if let (Some(value), Some(extra)) = (value.as_object_mut(), extra.as_object()) {
            for (key, v) in extra {
                value.insert(key.clone(), v.clone());
            }
        }
        value
    }

    fn add(&mut self, extra: Value) -> Result<FeatureUid, ModelError> {
        let hinge = self.hinge(extra);
        add(&mut self.doc, hinge)
    }

    fn faces(&self) -> Vec<String> {
        self.doc
            .body_shape(self.body)
            .unwrap()
            .faces
            .iter()
            .map(ToString::to_string)
            .collect()
    }
}

/// Side `side` of the slit `index` of `feature`.
fn slit_side(feature: FeatureUid, index: [i64; 2], side: u32) -> String {
    let curve = |k: u32| cell_curve(index, k % 4);
    FaceName::side(
        feature,
        SegmentKey::between(curve(side), curve(side + 3), curve(side + 1)),
    )
    .to_string()
}

#[test]
fn the_slits_are_swept_once_and_cut_once() {
    let mut p = plate();
    let cuts = calls(&p.doc, "cut");
    let hinge = p.add(json!({})).unwrap();
    assert_eq!(status(&p.doc, hinge), FeatureStatus::Ok);
    assert_eq!(p.doc.feature(hinge).unwrap().name, "LivingHinge1");
    // Through all: one sweep both ways from the sketch, one cut.
    let sweeps = sweeps_of(&p.doc, hinge);
    assert_eq!(sweeps.len(), 1, "{sweeps:?}");
    assert_eq!(sweeps[0].matches("distance ").count(), 2, "{sweeps:?}");
    assert_eq!(calls(&p.doc, "cut"), cuts + 1);
    // 27 rows over 40 mm; a plate of 3 mm: 3 x 1.5 / 0.4 - 1.5 = 9.75 mm
    // and 2 x 27 x 0.2 / 3 = 3.6 rad.
    assert_eq!(
        remarks(&p.doc, hinge),
        [
            "95 slits (rows: 27, whole: 41, shortened: 26, run out: 28)",
            "the slits close at an inside radius of 9.75 mm and an angle of 206.3°",
        ]
    );
    assert!(p.doc.warnings(hinge).is_empty());
    // The body keeps its id and has the slits' faces, the middle one's too.
    let names = p.faces();
    for (index, side) in [([0, 0], 0), ([0, 0], 1), ([1, 1], 2), ([-13, 1], 3)] {
        let face = slit_side(hinge, index, side);
        assert!(names.contains(&face), "{face} in {names:?}");
    }
    // One slit is told in the singular (mitcad#7374).
    p.doc
        .edit_feature(
            hinge,
            &def(p.hinge(json!({"slit_length": 50, "gap": 6, "pitch": 50}))),
        )
        .unwrap();
    assert_eq!(
        remarks(&p.doc, hinge)[0],
        "1 slit (rows: 1, whole: 1, shortened: 0, run out: 0)"
    );
}

#[test]
fn a_depth_goes_one_way_and_says_no_bend() {
    let mut p = plate();
    let hinge = p
        .add(json!({"through_all": false, "depth": 2, "direction": "positive"}))
        .unwrap();
    assert_eq!(status(&p.doc, hinge), FeatureStatus::Ok);
    assert_eq!(
        sweeps_of(&p.doc, hinge),
        [format!(
            "extrude {hinge} along [0.0, 0.0, 1.0] from offset 0: distance 2 taper 0"
        )]
    );
    // 2 of 3 mm deep: the slits do not go through, so nothing closes.
    assert_eq!(remarks(&p.doc, hinge).len(), 1);
    // As deep as the plate: through.
    p.doc
        .edit_feature(
            hinge,
            &def(p.hinge(json!({"through_all": false, "depth": 3, "direction": "positive"}))),
        )
        .unwrap();
    assert_eq!(remarks(&p.doc, hinge).len(), 2);
}

#[test]
fn the_names_stay_through_a_longer_plate_and_a_changed_value() {
    let mut p = plate();
    let hinge = p.add(json!({})).unwrap();
    let before = p.faces();
    // The plate longer: the same slits under the same names.
    p.doc.set_parameter("d1", 140.0).unwrap();
    assert_eq!(status(&p.doc, hinge), FeatureStatus::Ok);
    assert_eq!(p.faces(), before);
    // Rows closer together: the middle slit keeps its name.
    let FeatureDef::LivingHinge(made) = &p.doc.feature(hinge).unwrap().def else {
        panic!("not a living hinge")
    };
    let pitch = p
        .doc
        .parameters()
        .get(made.pitch)
        .unwrap()
        .name()
        .to_string();
    p.doc.set_parameter(&pitch, 2.0).unwrap();
    assert_eq!(status(&p.doc, hinge), FeatureStatus::Ok);
    assert!(remarks(&p.doc, hinge)[0].contains(" slits (rows: 20, "));
    assert!(p.faces().contains(&slit_side(hinge, [0, 0], 0)));
    assert!(p.doc.undo().is_some());
    assert_eq!(p.faces(), before);
}

/// What a hinge says of its slits whose area is the regions `keys` of the
/// text `t1`, 40 mm high on the plate, added while the text reads `first`
/// and followed to `then`.
fn lettered(keys: &[&str], first: &str, then: &str) -> String {
    let mut p = plate();
    let command = |p: &mut Plate, value: Value| -> Value {
        let done = p.doc.command(&value.to_string());
        serde_json::from_str(&done.unwrap_or_else(|e| panic!("{value}: {e}"))).unwrap()
    };
    command(
        &mut p,
        json!({"cmd": "add_parameter", "name": "Label", "expression": first}),
    );
    let sketch = command(&mut p, json!({"cmd": "sketch.create"}));
    let text = command(
        &mut p,
        json!({"cmd": "sketch.add_text", "sketch": sketch["uid"], "value": "Label",
               "at": [5, 10], "height": 40}),
    );
    assert_eq!(text["texts"], json!(["t1"]));
    let area: Vec<Value> = keys
        .iter()
        .map(|region| json!({"sketch": sketch["uid"], "region": region}))
        .collect();
    let hinge = p
        .add(json!({"profiles": area, "slit_length": 4, "gap": 1}))
        .unwrap();
    assert_eq!(status(&p.doc, hinge), FeatureStatus::Ok, "{keys:?}");
    command(
        &mut p,
        json!({"cmd": "set_parameter", "name": "Label", "expression": then}),
    );
    assert_eq!(status(&p.doc, hinge), FeatureStatus::Ok, "{keys:?}");
    remarks(&p.doc, hinge)[0].clone()
}

#[test]
fn a_whole_text_is_its_letters_as_they_read_now() {
    // Added on "IO" and followed to "BOX": the slits of the three letters
    // picked one by one, the added one's too.
    let followed = lettered(&["r{t1}"], "'IO'", "'BOX'");
    let letters = ["r{t1.g0.c0}", "r{t1.g1.c0}", "r{t1.g2.c0}"];
    assert_eq!(followed, lettered(&letters, "'BOX'", "'BOX'"));
    // The mock's "I" is the block of its "B" and "O" without their openings,
    // which slits would fill.
    assert_ne!(followed, lettered(&["r{t1}"], "'IO'", "'III'"));
}

#[test]
fn saved_and_opened_again() {
    let mut p = plate();
    let hinge = p
        .add(json!({"edge_slits": "shorten", "margin": 1, "targets": [p.body]}))
        .unwrap();
    assert_eq!(status(&p.doc, hinge), FeatureStatus::Ok);
    let mut opened = Document::from_json(&p.doc.to_json(), kernel()).unwrap();
    opened.recompute();
    assert_eq!(status(&opened, hinge), FeatureStatus::Ok);
    assert_eq!(remarks(&opened, hinge), remarks(&p.doc, hinge));
    let FeatureDef::LivingHinge(saved) = &opened.feature(hinge).unwrap().def else {
        panic!("not a living hinge")
    };
    assert_eq!(saved.edge_slits, EdgeSlits::Shorten);
    assert_eq!(saved.targets, [p.body]);
    let value = |id| opened.parameters().value(id).unwrap();
    assert_eq!(saved.margin.map(value), Some(1.0));
    assert!((saved.angle.map(value).unwrap() - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
}

#[test]
fn what_keeps_the_plate_from_bending_is_a_warning() {
    let mut p = plate();
    let hinge = p.add(json!({"edge_slits": "whole"})).unwrap();
    assert!(
        p.doc.warnings(hinge)[0].starts_with("a solid border is left at the plate's edge"),
        "{:?}",
        p.doc.warnings(hinge)
    );
    p.doc
        .edit_feature(hinge, &def(p.hinge(json!({"gap": 20}))))
        .unwrap();
    assert!(
        p.doc.warnings(hinge)[0].starts_with("the slits are not longer than the gap"),
        "{:?}",
        p.doc.warnings(hinge)
    );
}

#[test]
fn a_target_the_slits_do_not_reach_is_a_warning() {
    let mut p = plate();
    let sketch = p.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = p
        .doc
        .add_rectangle(sketch, [200.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let other = p
        .doc
        .add_feature(&extrude(sketch, &[&region], 3.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    let other = BodyUid::new(other, 0);
    *p.doc.kernel().touch.borrow_mut() = Some(vec![true, false]);
    let hinge = p.add(json!({"targets": [p.body, other]})).unwrap();
    assert_eq!(status(&p.doc, hinge), FeatureStatus::Ok);
    assert_eq!(
        p.doc.warnings(hinge),
        [format!("the slits do not reach body {other}")]
    );
    *p.doc.kernel().touch.borrow_mut() = None;
}

#[test]
fn the_refusals_are_in_words() {
    let mut p = plate();
    // Values a new hinge must not start with.
    for (extra, words) in [
        (
            json!({"slit_width": 0}),
            "the slit width must be greater than zero",
        ),
        (json!({"gap": 0}), "the slit gap must be greater than zero"),
        (
            json!({"slit_length": -5}),
            "the slit length must be greater than zero",
        ),
        (
            json!({"pitch": 0.2}),
            "the row pitch must be larger than the slit width",
        ),
        (
            json!({"slit_length": 0.2}),
            "a slit must be longer than its width",
        ),
        (json!({"margin": -1}), "the margin must not be negative"),
        (
            json!({"through_all": false, "depth": 0}),
            "the slits' depth must be greater than zero",
        ),
    ] {
        let refused = p.add(extra).unwrap_err().to_string();
        assert!(refused.contains(words), "{refused}");
    }
    // More slits than one feature cuts: refused with the count, nothing cut.
    let hinge = p.add(json!({})).unwrap();
    let cuts = calls(&p.doc, "cut");
    p.doc
        .edit_feature(
            hinge,
            &def(p.hinge(json!({"slit_length": 2, "gap": 0.5, "pitch": 0.5}))),
        )
        .unwrap();
    let refused = error(&p.doc, hinge);
    assert!(
        refused.starts_with("the hinge has ")
            && refused.contains(" slits, more than the 1000 one Living Hinge cuts: use longer"),
        "{refused}"
    );
    assert_eq!(calls(&p.doc, "cut"), cuts);
    // No room for one slit.
    p.doc
        .edit_feature(
            hinge,
            &def(p.hinge(json!({"slit_length": 80, "edge_slits": "whole"}))),
        )
        .unwrap();
    assert!(error(&p.doc, hinge).starts_with("no slit fits in the area"));
    // Areas of a sketch on XZ, whose y axis points down: one under the
    // plate, and one through a round body beside it, which has no flat face
    // parallel to the sketch.
    let foot = p.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let circle = p
        .doc
        .add_circle(foot, [200.0, 30.0], &num(40.0))
        .unwrap()
        .region;
    p.doc
        .add_feature(&extrude(foot, &[&circle], 40.0, "new_body", &[]), None)
        .unwrap();
    let side = p.doc.add_sketch(SketchPlane::Xz).unwrap().uid;
    for (corner, words) in [
        (
            [10.0, 5.0],
            "the area does not lie over a plate the slits reach",
        ),
        (
            [190.0, -30.0],
            "the body has no flat faces parallel to the sketch: a living hinge is cut in a flat plate",
        ),
    ] {
        let region = p
            .doc
            .add_rectangle(side, corner, &num(20.0), &num(20.0))
            .unwrap()
            .region
            .to_string();
        let mut value = p.hinge(json!({}));
        value["profiles"] = json!([{"sketch": side, "region": region}]);
        let hinge = add(&mut p.doc, value).unwrap();
        assert_eq!(error(&p.doc, hinge), words);
    }
}
