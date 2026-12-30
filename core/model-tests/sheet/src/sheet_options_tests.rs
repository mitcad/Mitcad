// SPDX-License-Identifier: MIT
//! Sheet Parts options of mitcad#3125 on the mock kernel: a Flange's
//! picked geometry (length To, Angle From, width Between) and its corner
//! shape, a double bend's shape and Corner Chamfer by distance and angle,
//! saved and reopened, the picks the flange depends on, and the refusals
//! that come before any geometry. The geometry itself is checked with
//! OCCT by the CLI fixtures `sheet_flange_picks` and
//! `sheet_double_bend_shapes`; the arithmetic by the unit tests of
//! `sheet/folded/flange_refs.rs`.

use mitcad_model::Document;
use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use serde_json::{Value, json};

/// A 100 x 80 sheet face and its sketch.
fn sheet() -> (Document<MockKernel>, BodyUid, FeatureUid) {
    let mut doc = Document::new(MockKernel::default());
    let rules = json!({"type":"sheet_rules","thickness":1,"bend_radius":1,
        "allowance":{"type":"k_factor","k":0.44},"reference_side":"front",
        "bend_relief":{"type":"rectangular","width":1,"depth":2},
        "corner_relief":{"type":"tear","width":1,"depth":2}});
    let rules = doc.add_feature(&def(rules), None).unwrap().uid;
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(100.0), &num(80.0))
        .unwrap()
        .region;
    let face = doc
        .add_feature(
            &def(json!({"type":"sheet_face","rules":rules,
                "profiles":[{"sketch":sketch,"region":region}]})),
            None,
        )
        .unwrap()
        .uid;
    (doc, BodyUid::new(face, 0), sketch)
}

fn edge(body: BodyUid, sketch: FeatureUid, segment: &str) -> Value {
    json!({"panel":{"feature":body.feature,"slot":0},
        "curve":{"type":"sketch","sketch":sketch,"segment":segment}})
}

fn plane(doc: &mut Document<MockKernel>, base: &str, distance: f64) -> FeatureUid {
    doc.add_feature(
        &def(json!({"type":"construction_plane",
            "definition":{"type":"offset","plane":base,"distance":distance}})),
        None,
    )
    .unwrap()
    .uid
}

#[test]
fn picked_sizes_and_shapes_are_kept_reopened_and_depended_on() {
    let (mut doc, body, sketch) = sheet();
    let top = plane(&mut doc, "xy", 30.0);
    let from = plane(&mut doc, "yz", 20.0);
    let to = plane(&mut doc, "yz", 70.0);
    let flange = json!({"type":"sheet_flange","body":body,
        "boundary":edge(body, sketch, "c1[c4,c2]"),
        "angle":std::f64::consts::FRAC_PI_2,"angle_from":"xz",
        "length":{"mode":"outer","value":10,"to":top},"position":"edge",
        "width":{"type":"between","from":from,"to":to,"root":0}});
    let uid = doc.add_feature(&def(flange), None).unwrap().uid;
    let FeatureDef::SheetFlange(d) = &doc.feature(uid).unwrap().def else {
        panic!("flange definition");
    };
    // The picks are the flange's dependencies.
    let references = doc.feature(uid).unwrap().def.references();
    for plane in [top, from, to] {
        assert!(references.features.contains(&plane), "{plane}");
    }
    assert_eq!(d.picked().len(), 4);
    // The overhang root of a width between picks is a parameter.
    let mut slots = Vec::new();
    d.map_params(&mut |slot, p| {
        slots.push(slot.to_owned());
        Ok::<_, ()>(*p)
    })
    .unwrap();
    assert!(slots.iter().any(|s| s == "width.root"), "{slots:?}");
    // A flange on two edges with Trim to Bend corners.
    let corners = json!({"type":"sheet_flange","body":body,
        "boundary":edge(body, sketch, "c1[c4,c2]"),
        "boundaries":[edge(body, sketch, "c2[c1,c3]")],
        "angle":std::f64::consts::FRAC_PI_2,"length":{"mode":"tangent","value":20},
        "position":"inside","corner_shape":"trim_to_bend",
        "corner_miters":[{"edges":[0,1],"miter":"bisect","shape":"weld_gap"}]});
    let shaped = doc.add_feature(&def(corners), None).unwrap().uid;
    // A corner chamfer by distance and angle.
    let chamfer = json!({"type":"sheet_corner_chamfer","body":body,
        "corners":[{"panel":{"feature":body.feature,"slot":0},
            "incoming":{"type":"sketch","sketch":sketch,"segment":"c4[c3,c1]"},
            "outgoing":{"type":"sketch","sketch":sketch,"segment":"c1[c4,c2]"}}],
        "distances":{"first":2,"angle":0.5235987755982988}});
    let bevel = doc.add_feature(&def(chamfer), None).unwrap().uid;
    let FeatureDef::SheetCornerChamfer(c) = &doc.feature(bevel).unwrap().def else {
        panic!("chamfer definition");
    };
    assert!(c.distances.second.is_none() && c.distances.angle.is_some());
    let mut slots = Vec::new();
    c.map_params(&mut |slot, p| {
        slots.push(slot.to_owned());
        Ok::<_, ()>(*p)
    })
    .unwrap();
    assert!(slots.iter().any(|s| s == "distances.angle"), "{slots:?}");
    // Saved and opened again, the definitions are the same.
    let reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    for feature in [uid, shaped, bevel] {
        assert_eq!(
            reopened.feature(feature).unwrap().def,
            doc.feature(feature).unwrap().def
        );
    }
    let params = doc.parameters();
    let saved_def = doc
        .feature(shaped)
        .unwrap()
        .def
        .map_params(&mut |_, id| Ok::<_, ()>(params.name(*id)))
        .unwrap();
    let saved = serde_json::to_value(&saved_def).unwrap();
    assert_eq!(saved["corner_shape"], json!("trim_to_bend"));
    assert_eq!(saved["corner_miters"][0]["shape"], json!("weld_gap"));
}
