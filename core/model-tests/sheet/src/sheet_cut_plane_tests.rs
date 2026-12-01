// SPDX-License-Identifier: MIT
//! Sheet Cut to a plane (mitcad#2675), independent of OCCT: the
//! definition's inputs and refusals, its round trip, and what is decided
//! before any trim (a face parallel to the plane removed whole or left as
//! it is). The trim of inclined flanges and their Flat Pattern are covered
//! by the CLI fixture `sheet_cut_plane`; the line's placement by the unit
//! tests of `sheet/folded/plane_trim.rs`.

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::BodyUid;
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use serde_json::{Value, json};

/// A 40 x 20 face in z in [0, 1].
fn fixture() -> (Document<MockKernel>, BodyUid) {
    let mut doc = Document::new(MockKernel::default());
    let rules = json!({"type":"sheet_rules","thickness":1,"bend_radius":2,
        "allowance":{"type":"k_factor","k":0.4},"reference_side":"front",
        "bend_relief":{"type":"round","width":1,"depth":3},
        "corner_relief":{"type":"rectangular","width":1,"depth":3}});
    let rules = doc.add_feature(&def(rules), None).unwrap().uid;
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(40.0), &num(20.0))
        .unwrap()
        .region;
    let face =
        json!({"type":"sheet_face","rules":rules,"profiles":[{"sketch":sketch,"region":region}]});
    let uid = doc.add_feature(&def(face), None).unwrap().uid;
    (doc, BodyUid::new(uid, 0))
}

fn plane_cut(body: BodyUid, plane: Value) -> Value {
    json!({"type":"sheet_cut","body":body,"mode":"plane","plane":plane,
        "panels":[{"feature":body.feature,"slot":0}]})
}

fn refused(doc: &mut Document<MockKernel>, cut: Value) -> String {
    doc.add_feature(&def(cut), None).unwrap_err().to_string()
}

#[test]
fn a_cut_to_a_plane_needs_its_plane_and_faces_and_nothing_else() {
    let (mut doc, body) = fixture();
    let face = body.feature;
    let mut cut = plane_cut(body, json!("xy"));
    cut.as_object_mut().unwrap().remove("plane");
    assert!(refused(&mut doc, cut).contains("needs its plane"));
    let mut cut = plane_cut(body, json!("xy"));
    cut["panels"] = json!([]);
    assert!(refused(&mut doc, cut).contains("flat faces to trim"));
    let mut cut = plane_cut(body, json!("xy"));
    cut["panels"] = json!([{"feature":face,"slot":0},{"feature":face,"slot":0}]);
    assert!(refused(&mut doc, cut).contains("more than once"));
    let mut cut = plane_cut(body, json!("xy"));
    cut["stationary"] = json!({"feature":face,"slot":0});
    assert!(refused(&mut doc, cut).contains("takes no profiles"));
    let mut cut = plane_cut(body, json!("xy"));
    cut["extent"] = json!({"type":"through_all"});
    assert!(refused(&mut doc, cut).contains("takes no profiles"));
    // The other modes name no plane or faces to trim.
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [5.0, 5.0], &num(4.0), &num(4.0))
        .unwrap()
        .region;
    let developed = json!({"type":"sheet_cut","body":body,"stationary":{"feature":face,"slot":0},
        "profiles":[{"sketch":sketch,"region":region}],
        "panels":[{"feature":face,"slot":0}]});
    assert!(refused(&mut doc, developed).contains("only a sheet cut to a plane"));
}

#[test]
fn a_face_parallel_to_the_plane_is_removed_whole_or_left_as_it_is() {
    let (mut doc, body) = fixture();
    // The plane z = 0 takes what lies above it: the face's back, z = 1,
    // is past it, so the whole face would go.
    let uid = doc
        .add_feature(&def(plane_cut(body, json!("xy"))), None)
        .unwrap()
        .uid;
    let Some(FeatureStatus::Failed(message)) = doc.status(uid) else {
        panic!("a face the plane removes whole is refused");
    };
    assert!(
        message.contains("would remove a selected face whole"),
        "{message}"
    );
    // Flipped, the plane keeps what lies above it: the face stays whole,
    // with a warning.
    let mut kept = plane_cut(body, json!("xy"));
    kept["flip"] = json!(true);
    doc.edit_feature(uid, &def(kept)).unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let warnings = doc.warnings(uid);
    assert!(
        warnings.iter().any(|w| w.contains("parallel to the plane")),
        "{warnings:?}"
    );
    // Saved and opened again, the definition is the same.
    let reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(
        reopened.feature(uid).unwrap().def,
        doc.feature(uid).unwrap().def
    );
}
