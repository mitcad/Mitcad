// SPDX-License-Identifier: MIT
//! A failed feature does not block the sheets its evaluation leaves out of
//! the bodies it works on (mitcad#6843): the bodies a Thicken without
//! participants thickens, and the tools of a Combine's cut across
//! components. The other sheets it reaches are blocked, with the mock kernel.

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

/// Three flat sheets 40 x 20 x 1 of the root component.
fn three_sheets(doc: &mut Document<MockKernel>) -> [BodyUid; 3] {
    let rules = json!({"type":"sheet_rules","thickness":1,"bend_radius":2,
        "allowance":{"type":"k_factor","k":0.4},"reference_side":"front",
        "bend_relief":{"type":"round","width":1,"depth":3},
        "corner_relief":{"type":"rectangular","width":1,"depth":3}});
    let rules = doc.add_feature(&def(rules), None).unwrap().uid;
    [(); 3].map(|()| {
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(sketch, [0.0, 0.0], &num(40.0), &num(20.0))
            .unwrap()
            .region;
        let face = json!({"type":"sheet_face","rules":rules,
            "profiles":[{"sketch": sketch, "region": region}]});
        let uid = doc.add_feature(&def(face), None).unwrap().uid;
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
        BodyUid::new(uid, 0)
    })
}

fn statuses(doc: &Document<MockKernel>, bodies: [BodyUid; 3]) -> [String; 3] {
    bodies.map(|body| {
        let query = json!({"query":"sheet_state","body":body}).to_string();
        let state: Value = serde_json::from_str(&doc.query(&query).unwrap()).unwrap();
        state["status"].as_str().unwrap().to_owned()
    })
}

/// Adds the feature, which fails, and returns it with the failure's words.
fn add_failing(doc: &mut Document<MockKernel>, definition: Value) -> (FeatureUid, String) {
    let uid = doc.add_feature(&def(definition), None).unwrap().uid;
    match doc.status(uid) {
        Some(FeatureStatus::Failed(error)) => (uid, error.message.clone()),
        other => panic!("not failed: {other:?}"),
    }
}

/// A sheet metal body is a solid, which Thicken refuses.
#[test]
fn a_failed_thicken_without_participants_leaves_the_sheet_it_thickens_valid() {
    let mut doc = Document::new(MockKernel::default());
    let sheets = three_sheets(&mut doc);
    let [a, b, _] = sheets;
    for operation in ["join", "cut", "intersect"] {
        let thicken = |bodies: Value| json!({"type":"thicken","bodies":bodies,"thickness":2,"operation":operation});
        let (failed, message) = add_failing(&mut doc, thicken(json!([a])));
        assert!(message.contains("is a solid"), "{operation}: {message}");
        assert_eq!(
            statuses(&doc, sheets),
            ["valid", "blocked", "blocked"],
            "{operation}"
        );
        // Suppressed, it is no failure any more.
        doc.set_suppressed(failed, true).unwrap();
        assert_eq!(statuses(&doc, sheets), ["valid"; 3], "{operation}");
        // Every body it thickens is left out, not only the first.
        add_failing(&mut doc, thicken(json!([a, b])));
        assert_eq!(
            statuses(&doc, sheets),
            ["valid", "valid", "blocked"],
            "{operation} of two"
        );
        doc.undo();
        assert_eq!(statuses(&doc, sheets), ["valid"; 3], "{operation} undone");
    }
}

#[test]
fn a_failed_combine_across_components_leaves_its_tool_sheet_valid() {
    let mut doc = Document::new(MockKernel::default());
    let sheets = three_sheets(&mut doc);
    doc.kernel().fail.borrow_mut().insert("cut");
    let combine = json!({"type":"combine","tools":[sheets[2]],"operation":"cut",
        "cut_scope":{"context":{"component":"C0","occurrence":""},
            "targets":{"type":"automatic","excluded":[]}}});
    add_failing(&mut doc, combine);
    assert_eq!(statuses(&doc, sheets), ["blocked", "blocked", "valid"]);
    doc.undo();
    assert_eq!(statuses(&doc, sheets), ["valid"; 3]);
}
