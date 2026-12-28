// SPDX-License-Identifier: MIT
//! Knurls (mitcad#4614) in documents with the mock kernel: a crossed knurl
//! over a round bar's whole side, its teeth rounded to close round the face
//! and said in a remark; a straight knurl on part of the face whose pitch
//! is a parameter; the knurled bands as the preview's tool; and the
//! refusals in words: a face that is not cylindrical, a hole's wall, a band
//! past the face's end and a pitch too coarse for the face.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::features::ValueInput;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{FaceName, SegmentKey};
use mitcad_model::{Document, FeatureStatus, ModelError};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> Result<FeatureUid, ModelError> {
    doc.add_feature(&def(value), None).map(|added| added.uid)
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn rejected(doc: &mut Document<MockKernel>, value: Value) -> String {
    match add(doc, value) {
        Err(error) => error.to_string(),
        Ok(uid) => match status(doc, uid) {
            FeatureStatus::Failed(message) => message.agent_text().to_owned(),
            other => panic!("expected a failure, got {other:?}"),
        },
    }
}

fn last_knurl(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|s| s.starts_with("knurl "))
        .cloned()
        .expect("a knurl")
}

/// A round bar on XY about the origin, 20 mm across and 30 mm up z: its
/// body, its top end face and its side face.
fn bar(doc: &mut Document<MockKernel>) -> (String, String, String) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let added = doc
        .add_circle(sketch, [0.0, 0.0], &ValueInput::Number(20.0))
        .unwrap();
    let extrude = add(
        doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": added.region}],
               "extent": {"type": "distance", "distance": 30.0},
               "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(doc, extrude), FeatureStatus::Ok);
    let side = FaceName::side(extrude, SegmentKey::closed(added.curves[0]));
    let end = FaceName::end(extrude, added.region);
    (format!("{extrude}.b0"), end.to_string(), side.to_string())
}

fn knurl(body: &str, face: &str, extra: Value) -> Value {
    let mut value = json!({"type": "knurl", "faces": [{"body": body, "face": face}]});
    for (k, v) in extra.as_object().unwrap() {
        value[k] = v.clone();
    }
    value
}

#[test]
fn a_crossed_knurl_closes_its_teeth_round_the_bar() {
    let mut doc = Document::new(MockKernel::default());
    let (body, _, side) = bar(&mut doc);
    let uid = add(
        &mut doc,
        knurl(
            &body,
            &side,
            json!({"form": "crossed_raised", "pitch": 1.0}),
        ),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // pi 20 cos 30 = 54.41 across the grooves: 54 teeth, the whole face.
    let spec = last_knurl(&doc);
    assert!(
        spec.starts_with(&format!(
            "knurl {side} CrossedRaised angle 30.0000 teeth [54]"
        )),
        "{spec}"
    );
    assert!(spec.ends_with("part None"), "{spec}");
    let remarks: Vec<String> = doc.remarks(uid).iter().map(|(m, _)| m.clone()).collect();
    assert_eq!(
        remarks,
        vec!["54 teeth close round the face, 1.0077 mm apart across the grooves".to_owned()]
    );
    // The body keeps its id and takes the knurl's faces.
    let shape = doc.body_shape(body.parse().unwrap()).expect("the body");
    assert!(shape.history.starts_with("knurl("), "{}", shape.history);
    assert!(
        shape
            .faces
            .iter()
            .any(|f| f.to_string() == format!("{uid}:knurl({side})")),
        "{:?}",
        shape.faces
    );
    // The tool a preview of the same knurl on another bar shows: the
    // knurled band.
    let mut preview = Document::new(MockKernel::default());
    let (body, _, side) = bar(&mut preview);
    preview
        .preview_add(
            &def(knurl(
                &body,
                &side,
                json!({"form": "crossed_raised", "pitch": 1.0}),
            )),
            None,
        )
        .unwrap();
    let tool = preview.preview_tool().expect("the knurled band");
    assert_eq!(tool.history, format!("knurl_band({side})"));
}

#[test]
fn a_straight_knurl_on_part_of_the_face_follows_its_pitch() {
    let mut doc = Document::new(MockKernel::default());
    let (body, _, side) = bar(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "kp", "expression": "1 mm"}),
    );
    let uid = add(
        &mut doc,
        knurl(
            &body,
            &side,
            json!({"form": "straight", "pitch": "kp", "length": 10, "offset": 5}),
        ),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // pi 20 = 62.83: 63 teeth; 10 mm from 5 mm below the high end.
    let spec = last_knurl(&doc);
    assert!(spec.contains("Straight angle 0.0000 teeth [63]"), "{spec}");
    assert!(spec.ends_with("part Some((10.0, 5.0, true))"), "{spec}");
    // A finer pitch: 78.54 rounds to 79.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "kp", "value": 0.8}),
    );
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert!(
        last_knurl(&doc).contains("teeth [79]"),
        "{}",
        last_knurl(&doc)
    );
}

#[test]
fn knurls_are_refused_in_words() {
    let mut doc = Document::new(MockKernel::default());
    let (body, end, side) = bar(&mut doc);
    // An end of the bar is flat.
    let error = rejected(
        &mut doc,
        knurl(&body, &end, json!({"form": "straight", "pitch": 1.0})),
    );
    assert!(error.contains("is not cylindrical"), "{error}");
    // Past the face's end: 20 mm from 15 mm on a face 30 mm long.
    let error = rejected(
        &mut doc,
        knurl(
            &body,
            &side,
            json!({"form": "diagonal_left", "pitch": 1.0, "length": 20, "offset": 15}),
        ),
    );
    assert!(error.contains("runs past the end of face"), "{error}");
    // Too coarse: 62.8 / 20 rounds to 3 teeth.
    let error = rejected(
        &mut doc,
        knurl(&body, &side, json!({"form": "straight", "pitch": 20.0})),
    );
    assert!(error.contains("too coarse"), "{error}");
    // A hole's wall.
    doc.kernel().face_cylinders.borrow_mut().insert(
        side.clone(),
        Cylinder {
            axis: Axis {
                origin: [0.0, 0.0, 0.0],
                direction: [0.0, 0.0, 1.0],
            },
            radius: 10.0,
            length: 30.0,
            internal: true,
        },
    );
    let error = rejected(
        &mut doc,
        knurl(
            &body,
            &side,
            json!({"form": "diagonal_right", "pitch": 1.0}),
        ),
    );
    assert!(error.contains("is a hole's wall"), "{error}");
    // An offset without a length.
    let error = rejected(
        &mut doc,
        knurl(
            &body,
            &side,
            json!({"form": "straight", "pitch": 1.0, "offset": 2}),
        ),
    );
    assert!(error.contains("has no offset"), "{error}");
}
