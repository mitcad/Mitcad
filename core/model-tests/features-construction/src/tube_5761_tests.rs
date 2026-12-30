// SPDX-License-Identifier: MIT
//! Tube (mitcad#5761): a cylinder less a coaxial cylinder, placed as a
//! cylinder, its faces, its parameters, its edits and its refusals, with
//! the mock kernel. The volumes are OCCT's: `cli.primitive_tube`
//! (`tools/cli/tests/primitive_tube.json`).

use serde_json::{Value, json};

use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::{Document, FeatureStatus};

const REFUSAL: &str = "Inner Diameter must be above 0 and below Outer Diameter.";

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

fn shape(doc: &Document<MockKernel>, body: &str) -> MockShape {
    let uid: BodyUid = body.parse().unwrap();
    doc.body_shape(uid)
        .unwrap_or_else(|| panic!("no body {body}"))
        .clone()
}

fn faces(doc: &Document<MockKernel>, body: &str) -> Vec<String> {
    shape(doc, body)
        .faces
        .iter()
        .map(ToString::to_string)
        .collect()
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn tube(extra: Value) -> Value {
    let mut value = json!({"type": "tube", "plane": {"type": "origin", "plane": "xy"},
        "diameter": 20, "inner_diameter": 16, "height": 30, "operation": "new_body"});
    for (key, item) in extra.as_object().unwrap() {
        value[key] = item.clone();
    }
    value
}

/// A tube is one new body with its end discs, its outside and its bore;
/// its three sizes are parameters, and a parameter changed in its inner
/// diameter builds it again with the new bore, the face names kept.
#[test]
fn a_tube_names_its_faces_and_follows_its_parameters() {
    let mut doc = Document::new(MockKernel::default());
    let added = doc.add_feature(&def(tube(json!({}))), None).unwrap();
    assert_eq!(added.name, "Tube1");
    assert_eq!(added.parameters, vec!["d1", "d2", "d3"]);
    let uid = added.uid;
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_eq!(doc.bodies().len(), 1);
    assert_eq!(
        faces(&doc, "F1.b0"),
        ["F1:bottom", "F1:top", "F1:side0", "F1:side1"]
    );
    let history = shape(&doc, "F1.b0").history;
    assert!(history.contains("tube(F1:10x8x30@0,0,0)"), "{history}");
    let FeatureDef::Tube(stored) = &doc.feature(uid).unwrap().def else {
        panic!("not a tube")
    };
    assert!(!stored.symmetric);

    doc.set_parameter("d2", 12.0).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let history = shape(&doc, "F1.b0").history;
    assert!(history.contains("tube(F1:10x6x30@0,0,0)"), "{history}");
    assert_eq!(
        faces(&doc, "F1.b0"),
        ["F1:bottom", "F1:top", "F1:side0", "F1:side1"]
    );
}

/// Refused in words: an inner diameter of 0 or less, equal to or above
/// the outer one, a zero height; a parameter changed into one of these
/// fails the feature with the same words, and a good value mends it.
#[test]
fn a_tube_refuses_a_bad_inner_diameter() {
    let mut doc = Document::new(MockKernel::default());
    let refused = |doc: &mut Document<MockKernel>, extra: Value| {
        doc.add_feature(&def(tube(extra)), None)
            .unwrap_err()
            .to_string()
    };
    for inner in [0.0, -2.0, 20.0, 24.0] {
        let error = refused(&mut doc, json!({ "inner_diameter": inner }));
        assert!(error.contains(REFUSAL), "{inner}: {error}");
    }
    let error = refused(&mut doc, json!({"height": 0}));
    assert!(error.contains("tube height must not be zero"), "{error}");
    assert!(doc.features().next().is_none());

    let uid = add(&mut doc, tube(json!({})));
    doc.set_parameter("d2", 20.0).unwrap();
    let FeatureStatus::Failed(error) = status(&doc, uid) else {
        panic!("the tube did not fail")
    };
    assert!(format!("{error:?}").contains(REFUSAL), "{error:?}");
    doc.set_parameter("d2", 10.0).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
}
