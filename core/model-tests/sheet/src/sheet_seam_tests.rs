// SPDX-License-Identifier: MIT
//! Corner Seam and Rip on an existing sheet (mitcad#3123), independent of
//! OCCT: the definitions' inputs and refusals, their round trip, and what
//! each refuses before any trim. The trims, the bodies and the Flat
//! Patterns are covered by the CLI fixtures `sheet_corner_seam` and
//! `sheet_rip`; the corner's geometry and each seam type's ends by the unit
//! tests of `sheet/folded/seam.rs`.

use mitcad_model::features::{FeatureDef, GeomRef, SketchPlane};
use mitcad_model::ids::BodyUid;
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

/// A 40 x 20 face in z in [0, 1] from the sketch's rectangle.
fn fixture() -> (Document<MockKernel>, BodyUid, String) {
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
    (doc, BodyUid::new(uid, 0), sketch.to_string())
}

fn edge(body: BodyUid, sketch: &str, segment: &str) -> Value {
    json!({"panel":{"feature":body.feature,"slot":0},
        "curve":{"type":"sketch","sketch":sketch,"segment":segment}})
}

fn refused(doc: &mut Document<MockKernel>, feature: Value) -> String {
    doc.add_feature(&def(feature), None)
        .unwrap_err()
        .to_string()
}

/// The message of a feature that failed to evaluate.
fn failure(doc: &Document<MockKernel>, uid: mitcad_model::ids::FeatureUid) -> String {
    let Some(FeatureStatus::Failed(message)) = doc.status(uid) else {
        panic!("the feature is refused: {:?}", doc.status(uid));
    };
    message.to_string()
}

#[test]
fn a_corner_seam_joins_two_walls_and_its_gap_is_not_negative() {
    let (mut doc, body, sketch) = fixture();
    let seam = json!({"type":"sheet_corner_seam","body":body,
        "edges":[edge(body, &sketch, "c1[c4,c2]"), edge(body, &sketch, "c2[c1,c3]")]});
    let said = refused(&mut doc, seam.clone());
    assert!(
        said.contains("both edges of a corner seam are on one wall"),
        "{said}"
    );
    // Edges named on two panels, so that the gap is what is refused.
    let mut negative = seam.clone();
    negative["edges"][1]["panel"]["slot"] = json!(1);
    negative["gap"] = json!(-1);
    let said = refused(&mut doc, negative);
    assert!(said.contains("must not be negative"), "{said}");
    let mut unknown = seam;
    unknown["seam"] = json!("weld");
    // An unknown seam type is refused when the definition is read.
    let said = serde_json::from_value::<mitcad_model::features::FeatureDef<String>>(unknown)
        .unwrap_err()
        .to_string();
    assert!(said.contains("unknown variant"), "{said}");
}

#[test]
fn a_rip_takes_the_inputs_of_its_mode() {
    let (mut doc, body, sketch) = fixture();
    let panel = json!({"feature":body.feature,"slot":0});
    let line_sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let line = json!({"sketch":line_sketch,"curve":"c1"});
    let said = refused(
        &mut doc,
        json!({"type":"sheet_rip","body":body,"panel":panel,"mode":"face_extents"}),
    );
    assert!(said.contains("runs along a sketch line"), "{said}");
    let said = refused(
        &mut doc,
        json!({"type":"sheet_rip","body":body,"panel":panel,"mode":"point_to_point","line":line,
            "edge":edge(body, &sketch, "c1[c4,c2]")}),
    );
    assert!(said.contains("takes no edge or offset"), "{said}");
    let said = refused(
        &mut doc,
        json!({"type":"sheet_rip","body":body,"panel":panel,"mode":"single_point"}),
    );
    assert!(said.contains("needs the straight edge"), "{said}");
    let said = refused(
        &mut doc,
        json!({"type":"sheet_rip","body":body,"panel":panel,"mode":"single_point","line":line,
            "edge":edge(body, &sketch, "c1[c4,c2]")}),
    );
    assert!(said.contains("takes no sketch line"), "{said}");
    let mut other = edge(body, &sketch, "c1[c4,c2]");
    other["panel"]["slot"] = json!(1);
    let said = refused(
        &mut doc,
        json!({"type":"sheet_rip","body":body,"panel":panel,"mode":"single_point","edge":other}),
    );
    assert!(
        said.contains("must be an edge of the face it rips"),
        "{said}"
    );
    let said = refused(
        &mut doc,
        json!({"type":"sheet_rip","body":body,"panel":panel,"mode":"single_point",
            "edge":edge(body, &sketch, "c1[c4,c2]"),"gap":0}),
    );
    assert!(said.contains("gap must be above 0"), "{said}");
}

/// Single Point at a picked point (mitcad#3378): a point reference or a
/// place along the edge, not both, the place from 0 to 1, and neither on a
/// rip along a sketch line.
#[test]
fn a_single_point_rip_takes_one_picked_point() {
    let (mut doc, body, sketch) = fixture();
    let panel = json!({"feature":body.feature,"slot":0});
    let points = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    doc.command(&json!({"cmd":"sketch.add_point","sketch":points,"at":[12,0]}).to_string())
        .unwrap();
    let point = json!({"sketch":points,"point":"p1"});
    let rip = |extra: Value| {
        let mut rip = json!({"type":"sheet_rip","body":body,"panel":panel,"mode":"single_point",
            "edge":edge(body, &sketch, "c1[c4,c2]")});
        for (k, v) in extra.as_object().unwrap() {
            rip[k] = v.clone();
        }
        rip
    };
    let said = refused(&mut doc, rip(json!({"point":point,"at":0.5})));
    assert!(said.contains("starts from one point"), "{said}");
    let said = refused(&mut doc, rip(json!({"at":1.5})));
    assert!(
        said.contains("from 0 at its start to 1 at its end"),
        "{said}"
    );
    let said = refused(
        &mut doc,
        rip(json!({"point":{"sketch":points,"point":"p9"}})),
    );
    assert!(said.contains("p9"), "{said}");
    let line_sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let said = refused(
        &mut doc,
        json!({"type":"sheet_rip","body":body,"panel":panel,"mode":"face_extents",
            "line":{"sketch":line_sketch,"curve":"c1"},"at":0.5}),
    );
    assert!(said.contains("no point"), "{said}");
    // A rip at the sketch point and one at a place on the edge are taken;
    // saved and opened again, their definitions are the same.
    let at_point = doc
        .add_feature(&def(rip(json!({"point":point}))), None)
        .unwrap()
        .uid;
    let stored = |doc: &Document<MockKernel>| match &doc.feature(at_point).unwrap().def {
        FeatureDef::SheetRip(rip) => (rip.point.clone(), rip.at),
        other => panic!("not a rip: {other:?}"),
    };
    let reference: GeomRef = serde_json::from_value(point.clone()).unwrap();
    assert_eq!(stored(&doc), (Some(reference), None));
    doc.edit_feature(at_point, &def(rip(json!({"at":0.25,"offset":2}))))
        .unwrap();
    assert_eq!(stored(&doc), (None, Some(0.25)));
    let reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    for f in doc.features() {
        assert_eq!(reopened.feature(f.uid).unwrap().def, f.def);
    }
}

#[test]
fn a_rip_refuses_a_line_off_the_face_and_a_point_off_its_edge() {
    let (mut doc, body, sketch) = fixture();
    let panel = json!({"feature":body.feature,"slot":0});
    // A line 3 mm away from the face, on a plane across it.
    let across = doc.add_sketch(SketchPlane::Xz).unwrap().uid;
    doc.command(
        &json!({"cmd":"sketch.add_line","sketch":across,"start":[5,3],"end":[30,3]}).to_string(),
    )
    .unwrap();
    let uid = doc
        .add_feature(
            &def(
                json!({"type":"sheet_rip","body":body,"panel":panel,"mode":"point_to_point",
                "line":{"sketch":across,"curve":"c1"}}),
            ),
            None,
        )
        .unwrap()
        .uid;
    let said = failure(&doc, uid);
    assert!(said.contains("not on a surface of the face"), "{said}");
    // The same rip from a point 30 mm from the middle of a 40 mm edge (a
    // second rip after a failed one would find the sheet blocked).
    let rip = json!({"type":"sheet_rip","body":body,"panel":panel,"mode":"single_point",
        "edge":edge(body, &sketch, "c1[c4,c2]"),"offset":30});
    doc.edit_feature(uid, &def(rip)).unwrap();
    let said = failure(&doc, uid);
    assert!(said.contains("lies off its edge"), "{said}");
    // Saved and opened again, the definitions are the same.
    let reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    for f in doc.features() {
        assert_eq!(reopened.feature(f.uid).unwrap().def, f.def);
    }
}
