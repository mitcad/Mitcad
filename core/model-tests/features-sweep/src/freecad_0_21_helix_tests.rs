// SPDX-License-Identifier: MIT
//! FreeCAD 0.21's construction of growing helices (mitcad#2818), with the
//! mock kernel: `"construction": "freecad_0_21"` reaches the kernel as
//! FreeCAD's construction of that version for a reversed narrowing helix, and
//! is kept by an edit without a construction and by saving and opening.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{Block, block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

fn last_spec(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .last()
        .cloned()
        .unwrap_or_default()
}

fn feature_def(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let answer: Value = serde_json::from_str(
        &doc.query(&json!({"query": "feature", "uid": uid}).to_string())
            .unwrap(),
    )
    .unwrap();
    answer["def"].clone()
}

/// The block (Body1 F2.b0) and a profile sketch on YZ (F3) with a circle:
/// region `r{c1}`.
fn with_profile() -> Block {
    let mut b = block();
    command(&mut b.doc, json!({"cmd": "sketch.create", "plane": "yz"}));
    command(
        &mut b.doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F3", "center": [8, 0], "diameter": 2}),
    );
    b
}

fn helix(extra: Value) -> Value {
    let mut value = json!({"type": "helix", "profiles": [{"sketch": "F3", "region": "r{c1}"}],
        "axis": "y", "pitch": 4, "revolutions": 3, "operation": "new_body",
        "construction": "freecad_0_21"});
    for (key, item) in extra.as_object().unwrap() {
        value[key] = item.clone();
    }
    value
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    let uid = doc.add_feature(&def(value), None).unwrap().uid;
    assert_eq!(
        doc.status(uid),
        Some(&FeatureStatus::Ok),
        "{:?}",
        doc.status(uid)
    );
    uid
}

#[test]
fn a_reversed_narrowing_helix_is_built_as_freecad_0_21_builds_it() {
    let mut b = with_profile();
    let growth = 4.0 * (-8f64).to_radians().tan();
    let uid = add(&mut b.doc, helix(json!({"growth": growth, "flip": true})));
    let spec = last_spec(&b.doc);
    assert!(spec.starts_with("helix F4 "), "{spec}");
    assert!(
        spec.contains("[-0.0, -1.0, -0.0] pitch 4 revolutions 3 left false"),
        "{spec}"
    );
    assert!(spec.ends_with("flip true freecad 0.21"), "{spec}");
    assert_eq!(feature_def(&b.doc, uid)["construction"], "freecad_0_21");
    // An edit without a construction keeps it, and so do saving and
    // opening.
    b.doc
        .edit_feature(
            uid,
            &def(helix(
                json!({"growth": growth, "flip": true, "construction": null}),
            )),
        )
        .unwrap();
    assert!(last_spec(&b.doc).ends_with("flip true freecad 0.21"));
    let reopened = Document::from_json(&b.doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(feature_def(&reopened, uid)["construction"], "freecad_0_21");
}
