// SPDX-License-Identifier: MIT
//! A symmetric extrusion with a negative distance (mitcad#4090): a
//! reported `.f3d` design gives one as a formula (`-CoverThickness / 2`).
//! Turned round, the same extrusion is the same solid, so it goes both ways
//! by the distance's size, as the design builds it; zero is still refused.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::{FeatureStatus, ModelError};
use mitcad_model_api::DocumentApi;

const RECT: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn last_spec(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .last()
        .cloned()
        .unwrap_or_default()
}

fn symmetric(distance: Value, full_length: bool) -> FeatureDef<mitcad_model::ValueInput> {
    def(
        json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": RECT}],
               "extent": {"type": "symmetric", "distance": distance, "full_length": full_length},
               "operation": "new_body"}),
    )
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

#[test]
fn a_negative_symmetric_distance_goes_both_ways_by_its_size() {
    let mut b = block();
    b.doc
        .command(
            &json!({"cmd": "add_parameter", "name": "CoverThickness", "value": "4 mm"}).to_string(),
        )
        .unwrap();
    // A number, a formula of a parameter, and the whole length.
    for (distance, full_length, expected) in [
        (json!(-3), false, "distance 3 taper 0; distance 3 taper 0"),
        (
            json!("-CoverThickness / 2"),
            false,
            "distance 2 taper 0; distance 2 taper 0",
        ),
        (json!(-20), true, "distance 10 taper 0; distance 10 taper 0"),
    ] {
        let uid = b
            .doc
            .add_feature(&symmetric(distance.clone(), full_length), None)
            .unwrap()
            .uid;
        let spec = last_spec(&b.doc);
        assert!(spec.ends_with(expected), "{distance}: {spec}");
        assert_eq!(status(&b.doc, uid), FeatureStatus::Ok, "{distance}");
        b.doc.undo();
    }
    // The formula follows its parameter, sign and all. The new value is
    // one no case above read: results are cached by the definition and
    // the values it read, so a value seen before (-3 above) is a cache hit
    // that calls no kernel.
    let uid = b
        .doc
        .add_feature(&symmetric(json!("-CoverThickness / 2"), false), None)
        .unwrap()
        .uid;
    b.doc.set_parameter("CoverThickness", 7.0).unwrap();
    let spec = last_spec(&b.doc);
    assert!(
        spec.ends_with("distance 3.5 taper 0; distance 3.5 taper 0"),
        "{spec}"
    );
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    // Zero leaves nothing to extrude: refused when added, failed when a
    // parameter brings it in.
    b.doc.set_parameter("CoverThickness", 0.0).unwrap();
    match status(&b.doc, uid) {
        FeatureStatus::Failed(error) => {
            assert!(error.to_string().contains("must not be zero"), "{error}")
        }
        other => panic!("{other:?}"),
    }
    let error: ModelError = b
        .doc
        .add_feature(&symmetric(json!(0), false), None)
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("extrude distance must not be zero"),
        "{error}"
    );
}
