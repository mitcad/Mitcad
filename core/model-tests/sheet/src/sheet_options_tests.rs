// SPDX-License-Identifier: MIT
//! Sheet Parts options of mitcad#3125 on the mock kernel: a Flange's
//! picked geometry (length To, Angle From, width Between) and its corner
//! shape, a double bend's shape and Corner Chamfer by distance and angle,
//! saved and reopened, the picks the flange depends on, and the refusals
//! that come before any geometry. The geometry itself is checked with
//! OCCT by the CLI fixtures `sheet_flange_picks` and
//! `sheet_double_bend_shapes`; the arithmetic by the unit tests of
//! `sheet/folded/flange_refs.rs`.

use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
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

/// The message a definition is refused with, when it is added or when it
/// is evaluated (a failed feature is taken back).
fn refused(doc: &mut Document<MockKernel>, definition: Value) -> String {
    match doc.add_feature(&def(definition), None) {
        Err(error) => error.to_string(),
        Ok(added) => {
            let message = match doc.status(added.uid) {
                Some(FeatureStatus::Failed(m)) => m.agent_text().to_owned(),
                other => panic!("not refused: {other:?}"),
            };
            doc.undo();
            message
        }
    }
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

#[test]
fn wrong_picks_a_shape_without_a_double_bend_and_unsized_chamfers_are_refused() {
    let (mut doc, body, sketch) = sheet();
    // The angle is measured from a face or plane, not an axis.
    let axis = json!({"type":"sheet_flange","body":body,
        "boundary":edge(body, sketch, "c1[c4,c2]"),
        "angle":std::f64::consts::FRAC_PI_2,"angle_from":"x",
        "length":{"mode":"tangent","value":10},"position":"edge"});
    let message = refused(&mut doc, axis);
    assert!(message.contains("plane"), "{message}");
    // A bend's shape is a double bend's only.
    let bend = json!({"type":"sheet_bend","body":body,
        "stationary":edge(body, sketch, "c1[c4,c2]"),
        "moving":edge(body, sketch, "c3[c2,c4]"),
        "angle":1,"shape":"full_radius"});
    let message = refused(&mut doc, bend);
    assert!(message.contains("only for a double bend"), "{message}");
    // A chamfer takes a second distance or an angle, one of the two.
    let corner = json!({"panel":{"feature":body.feature,"slot":0},
        "incoming":{"type":"sketch","sketch":sketch,"segment":"c4[c3,c1]"},
        "outgoing":{"type":"sketch","sketch":sketch,"segment":"c1[c4,c2]"}});
    for distances in [
        json!({"first":2,"second":3,"angle":0.5}),
        json!({"first":2}),
    ] {
        let chamfer = json!({"type":"sheet_corner_chamfer","body":body,
            "corners":[corner],"distances":distances});
        let message = refused(&mut doc, chamfer);
        assert!(message.contains("one of the two"), "{message}");
    }
    // A hem takes no picked sizes.
    let top = plane(&mut doc, "xy", 30.0);
    let hem = json!({"type":"sheet_flange","body":body,
        "boundary":edge(body, sketch, "c1[c4,c2]"),
        "angle":std::f64::consts::FRAC_PI_2,
        "length":{"mode":"outer_tangent","value":10,"to":top},"position":"edge",
        "hem":{"form":"teardrop","gap":1}});
    let message = refused(&mut doc, hem);
    assert!(message.contains("not from picked geometry"), "{message}");
}

/// A double bend's Extend (mitcad#3266): read and written as given, left
/// out when not chosen, and refused on a bend that is not a double bend.
/// The extended sheets themselves: the CLI fixture
/// `sheet_double_bend_extend` and `sheet/folded/double_extend_tests.rs`.
#[test]
fn a_double_bends_extend_is_kept_and_refused_on_a_single_bend() {
    use mitcad_model::features::SheetBendDef;
    use mitcad_model::features::sheet_folded::DoubleBendExtend;
    let (mut doc, body, sketch) = sheet();
    let single = json!({"type":"sheet_bend","body":body,
        "stationary":edge(body, sketch, "c1[c4,c2]"),
        "moving":edge(body, sketch, "c3[c2,c4]"),
        "angle":1,"extend":"aligned"});
    let message = refused(&mut doc, single);
    assert!(message.contains("only for a double bend"), "{message}");
    let double = |extend: Value| {
        let mut d = json!({"body":"F3.b0","moving_body":"F5.b0",
            "stationary":{"panel":{"feature":"F3","slot":0},
                "curve":{"type":"sketch","sketch":"F2","segment":"c2[c1,c3]"}},
            "moving":{"panel":{"feature":"F5","slot":0},
                "curve":{"type":"sketch","sketch":"F4","segment":"c4[c3,c1]"}},
            "angle":1.0,"port_mode":"double","shape":"degrees_90"});
        if !extend.is_null() {
            d["extend"] = extend;
        }
        serde_json::from_value::<SheetBendDef<f64>>(d).unwrap()
    };
    for (given, extend) in [
        ("aligned", DoubleBendExtend::Aligned),
        ("perpendicular", DoubleBendExtend::Perpendicular),
    ] {
        let d = double(json!(given));
        assert_eq!(d.extend, Some(extend));
        assert_eq!(serde_json::to_value(&d).unwrap()["extend"], json!(given));
    }
    let d = double(Value::Null);
    assert_eq!(d.extend, None);
    assert!(serde_json::to_value(&d).unwrap().get("extend").is_none());
}
