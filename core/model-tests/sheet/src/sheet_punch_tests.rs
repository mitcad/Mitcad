// SPDX-License-Identifier: MIT
//! Punch (mitcad#3121) on the mock kernel: louvers and dimples at four
//! sketch points of a plate, kept in the sheet's state in their panel's
//! chart, saved, reopened and edited (a size and a point); the Flat
//! Pattern's forms drawn formed, as footprints and as marks, and the DXF's
//! layer following that choice; a sheet without forms unchanged; the
//! refusals in words. The solids (a thickness thick, on a folded sheet,
//! near a bend refused) are checked with OCCT by the CLI test
//! `cli.sheet_punch`, the forms' plane geometry by `sheet::punch::tests`.

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

/// A 120 x 80 plate (t 1, r 2, front reference on XY), the kernel
/// measuring.
fn plate() -> (Document<MockKernel>, BodyUid) {
    let mut doc = Document::new(MockKernel::default());
    let rules = json!({"type":"sheet_rules","thickness":1,"bend_radius":2,
        "allowance":{"type":"k_factor","k":0.4},"reference_side":"front",
        "bend_relief":{"type":"round","width":1,"depth":3},
        "corner_relief":{"type":"rectangular","width":1,"depth":3}});
    let rules = doc.add_feature(&def(rules), None).unwrap().uid;
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(120.0), &num(80.0))
        .unwrap()
        .region;
    let face =
        json!({"type":"sheet_face","rules":rules,"profiles":[{"sketch":sketch,"region":region}]});
    let uid = doc.add_feature(&def(face), None).unwrap().uid;
    doc.kernel().measures.set(true);
    (doc, BodyUid::new(uid, 0))
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A new sketch on `plane` with a point at each of `at` (its `p1`, `p2`,
/// …).
fn points_sketch(doc: &mut Document<MockKernel>, plane: &str, at: &[[f64; 2]]) -> FeatureUid {
    let made = command(doc, json!({"cmd":"sketch.create","plane":plane}));
    let sketch: FeatureUid = serde_json::from_value(made["uid"].clone()).unwrap();
    for p in at {
        command(
            doc,
            json!({"cmd":"sketch.add_point","sketch":sketch,"at":p}),
        );
    }
    sketch
}

/// The four corners of a 60 x 40 rectangle about the plate's middle.
const FOUR: [[f64; 2]; 4] = [[30.0, 20.0], [90.0, 20.0], [30.0, 60.0], [90.0, 60.0]];

fn punch(body: BodyUid, sketch: FeatureUid, form: &str, extra: Value) -> Value {
    let mut def = json!({"type":"sheet_punch","body":body,"sketch":sketch,
        "points":["p1","p2","p3","p4"],"form":form});
    let sizes = match form {
        "louver" => json!({"length":30,"width":10,"height":4}),
        "dimple" => json!({"diameter":12,"depth":3}),
        _ => json!({}),
    };
    for (key, value) in sizes
        .as_object()
        .unwrap()
        .iter()
        .chain(extra.as_object().unwrap())
    {
        def[key] = value.clone();
    }
    def
}

/// Whether a text carries an internal feature id (`F26`).
fn has_feature_id(text: &str) -> bool {
    text.as_bytes()
        .windows(2)
        .any(|w| w[0] == b'F' && w[1].is_ascii_digit())
}

fn on_layer(drawing: &mitcad_dxf::Drawing, layer: &str) -> usize {
    drawing.entities.iter().filter(|e| e.layer == layer).count()
}

#[test]
fn louvers_and_dimples_at_four_points_are_kept_saved_reopened_and_edited() {
    let (mut doc, body) = plate();
    let sketch = points_sketch(&mut doc, "xy", &FOUR);
    let uid = doc
        .add_feature(&def(punch(body, sketch, "louver", json!({}))), None)
        .unwrap()
        .uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let state = query(&doc, json!({"query":"sheet_state","body":body}));
    assert_eq!(state["status"], "valid", "{state}");
    let overlay = &state["overlays"][0];
    assert_eq!(overlay["type"], "punch", "{overlay}");
    assert_eq!(overlay["feature"], json!(uid));
    assert_eq!(overlay["panel"], json!({"feature":body.feature,"slot":0}));
    assert_eq!(overlay["side"], "front");
    assert_eq!(overlay["points"], json!(FOUR));
    assert_eq!(overlay["u_axis"], json!([1.0, 0.0]));
    assert_eq!(overlay["shape"]["form"], "louver");
    assert_eq!(overlay["shape"]["open_side"], "left");
    assert_eq!(overlay["flat"], "formed");
    // The default clearance: twice the thickness and the bend radius.
    assert_eq!(overlay["clearance"], 4.0);

    // Saved and reopened: the same punch.
    let text = doc.to_json();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.kernel().measures.set(true);
    opened.recompute();
    assert_eq!(opened.status(uid), Some(&FeatureStatus::Ok));
    let again = query(&opened, json!({"query":"sheet_state","body":body}));
    assert_eq!(again["overlays"][0], *overlay);

    // A size edited: the forms follow.
    doc.edit_feature(
        uid,
        &def(punch(
            body,
            sketch,
            "louver",
            json!({"height":5,"angle":0.5}),
        )),
    )
    .unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let state = query(&doc, json!({"query":"sheet_state","body":body}));
    assert_eq!(state["overlays"][0]["shape"]["height"], 5.0);
    let u = state["overlays"][0]["u_axis"][0].as_f64().unwrap();
    assert!((u - 0.5f64.cos()).abs() < 1e-12, "{u}");

    // A point moved: the form moves with it.
    command(
        &mut doc,
        json!({"cmd":"sketch.drag","sketch":sketch,"entity":"p1","to":[35,25]}),
    );
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let state = query(&doc, json!({"query":"sheet_state","body":body}));
    let moved = &state["overlays"][0]["points"][0];
    let at = |k: usize| moved[k].as_f64().unwrap();
    assert!(
        (at(0) - 35.0).abs() < 1e-6 && (at(1) - 25.0).abs() < 1e-6,
        "{moved}"
    );

    // A dimple, pressed into the face: it stands out of the back.
    let dimples = points_sketch(&mut doc, "xy", &[[60.0, 40.0]]);
    let dimple = json!({"type":"sheet_punch","body":body,"sketch":dimples,"points":["p1"],
        "form":"dimple","diameter":12,"depth":3,"direction":"in"});
    let dimple = doc.add_feature(&def(dimple), None).unwrap().uid;
    assert_eq!(doc.status(dimple), Some(&FeatureStatus::Ok));
    let state = query(&doc, json!({"query":"sheet_state","body":body}));
    let overlay = &state["overlays"][1];
    assert_eq!(overlay["side"], "back");
    assert_eq!(overlay["shape"]["form"], "dimple");
    // The rules' bend radius and the default draft of 30 degrees.
    assert_eq!(overlay["shape"]["radius"], 2.0);
    let draft = overlay["shape"]["draft"].as_f64().unwrap();
    assert!((draft - std::f64::consts::FRAC_PI_6).abs() < 1e-12);

    // Undo leaves the sheet without the dimple.
    doc.undo();
    let state = query(&doc, json!({"query":"sheet_state","body":body}));
    assert_eq!(state["overlays"].as_array().unwrap().len(), 1, "{state}");
}

#[test]
fn the_flat_pattern_draws_the_forms_as_each_punch_says_and_the_dxf_follows() {
    let (mut doc, body) = plate();
    // A sheet without forms: no forms and no form layer.
    command(&mut doc, json!({"cmd":"set_flat_pattern","body":body}));
    let flat = query(&doc, json!({"query":"flat_pattern","body":body}));
    assert_eq!(flat["status"], "valid", "{flat}");
    assert_eq!(flat["forms"], json!([]));
    let dir = mitcad_model::testing::unique_temp_dir("punch-dxf");
    let export = |doc: &mut Document<MockKernel>, name: &str| {
        let path = dir.join(name).to_string_lossy().into_owned();
        command(
            doc,
            json!({"cmd":"export_flat_pattern_dxf","body":body,"path":path}),
        );
        mitcad_dxf::read_file(&path).unwrap()
    };
    let plain = export(&mut doc, "plain.dxf");
    assert!(plain.layer("FORM").is_none());
    assert_eq!(on_layer(&plain, "CUT_OUTER"), 4);

    let louvers = points_sketch(&mut doc, "xy", &FOUR);
    let louver = doc
        .add_feature(&def(punch(body, louvers, "louver", json!({}))), None)
        .unwrap()
        .uid;
    let dimples = points_sketch(&mut doc, "xy", &[[45.0, 40.0], [75.0, 40.0]]);
    let dimple = json!({"type":"sheet_punch","body":body,"sketch":dimples,
        "points":["p1","p2"],"form":"dimple","diameter":12,"depth":3});
    let dimple = doc.add_feature(&def(dimple), None).unwrap().uid;
    assert_eq!(doc.status(louver), Some(&FeatureStatus::Ok));
    assert_eq!(doc.status(dimple), Some(&FeatureStatus::Ok));
    command(&mut doc, json!({"cmd":"set_flat_pattern","body":body}));
    let flat = query(&doc, json!({"query":"flat_pattern","body":body}));
    assert_eq!(flat["status"], "valid", "{flat}");
    // The blank stays flat.
    assert_eq!(flat["area"], 9600.0);
    let forms = flat["forms"].as_array().unwrap();
    assert_eq!(forms.len(), 2);
    assert_eq!(forms[0]["feature"], json!(louver));
    assert_eq!(forms[0]["form"], "louver");
    assert_eq!(forms[0]["flat"], "formed");
    assert_eq!(forms[0]["direction"], "up");
    // Seen from the front, below the plate (mitcad#4967): mirrored.
    assert_eq!(forms[0]["points"], json!(FOUR.map(|p| [-p[0], p[1]])));
    // Formed: each louver's outline and the two creases of its ends, where
    // the 45-degree ramps reach the height 4: 11 mm from the point.
    let curves = forms[0]["curves"].as_array().unwrap();
    assert_eq!(curves.len(), 4 * 6);
    let crease = |a: [f64; 2], b: [f64; 2]| {
        curves.contains(&json!({"type":"line","start":a,"end":b}))
            || curves.contains(&json!({"type":"line","start":b,"end":a}))
    };
    assert!(
        crease([-19.0, 15.0], [-19.0, 25.0]),
        "{}",
        forms[0]["curves"]
    );
    assert!(
        crease([-41.0, 15.0], [-41.0, 25.0]),
        "{}",
        forms[0]["curves"]
    );
    // Each dimple's lip and the edge of its flat top.
    assert_eq!(forms[1]["curves"].as_array().unwrap().len(), 2 * 2);
    let drawing = export(&mut doc, "formed.dxf");
    assert!(drawing.layer("FORM").is_some());
    assert_eq!(on_layer(&drawing, "FORM"), 24 + 4);
    // The forms are not cut: the cut layer holds the plate's rectangle.
    assert_eq!(on_layer(&drawing, "CUT_OUTER"), 4);

    // Footprints: the louvers' rectangles and the dimples' lips.
    let as_footprints = |flat: &str| {
        let mut d = punch(body, louvers, "louver", json!({}));
        d["flat"] = json!(flat);
        d
    };
    doc.edit_feature(louver, &def(as_footprints("footprint")))
        .unwrap();
    let mut footprint = json!({"type":"sheet_punch","body":body,"sketch":dimples,
        "points":["p1","p2"],"form":"dimple","diameter":12,"depth":3,"flat":"footprint"});
    doc.edit_feature(dimple, &def(footprint.clone())).unwrap();
    let flat = query(&doc, json!({"query":"flat_pattern","body":body}));
    assert_eq!(flat["forms"][0]["flat"], "footprint");
    assert_eq!(flat["forms"][0]["curves"].as_array().unwrap().len(), 16);
    assert_eq!(flat["forms"][1]["curves"].as_array().unwrap().len(), 2);
    let drawing = export(&mut doc, "footprint.dxf");
    assert_eq!(on_layer(&drawing, "FORM"), 16 + 2);

    // Marks: a cross at each point.
    doc.edit_feature(louver, &def(as_footprints("mark")))
        .unwrap();
    footprint["flat"] = json!("mark");
    doc.edit_feature(dimple, &def(footprint)).unwrap();
    let flat = query(&doc, json!({"query":"flat_pattern","body":body}));
    assert_eq!(flat["forms"][0]["flat"], "mark");
    assert_eq!(flat["forms"][0]["curves"].as_array().unwrap().len(), 8);
    assert_eq!(
        flat["forms"][0]["curves"][0],
        json!({"type":"line","start":[-27.5,20.0],"end":[-32.5,20.0]})
    );
    let drawing = export(&mut doc, "mark.dxf");
    assert_eq!(on_layer(&drawing, "FORM"), 8 + 4);

    // Viewed from the back the louvers stand away from the viewer.
    command(
        &mut doc,
        json!({"cmd":"set_flat_pattern","body":body,"reference_side":"back"}),
    );
    let back = query(&doc, json!({"query":"flat_pattern","body":body}));
    assert_eq!(back["forms"][0]["direction"], "down");
    assert_eq!(back["forms"][0]["points"][0], json!([30.0, 20.0]));
}

#[test]
fn punches_that_do_not_fit_are_refused_in_words() {
    let (mut doc, body) = plate();
    let refused = |doc: &mut Document<MockKernel>, def_: Value, part: &str| {
        let uid = doc.add_feature(&def(def_), None).unwrap().uid;
        let Some(FeatureStatus::Failed(error)) = doc.status(uid) else {
            panic!("not refused: {:?}", doc.status(uid));
        };
        assert!(error.message.contains(part), "{}", error.message);
        assert!(!has_feature_id(&error.message), "{}", error.message);
        doc.undo();
    };
    // A sketch that is not on a face of the sheet.
    let off = points_sketch(&mut doc, "xz", &FOUR);
    refused(
        &mut doc,
        punch(body, off, "louver", json!({})),
        "must lie on a flat face of the sheet",
    );
    // A point off the plate.
    let beyond = points_sketch(
        &mut doc,
        "xy",
        &[[30.0, 20.0], [90.0, 20.0], [30.0, 60.0], [130.0, 60.0]],
    );
    refused(
        &mut doc,
        punch(body, beyond, "louver", json!({})),
        "runs off its face",
    );
    // A louver whose end runs over the plate's left edge.
    let near_edge = points_sketch(
        &mut doc,
        "xy",
        &[[10.0, 20.0], [90.0, 20.0], [30.0, 60.0], [90.0, 60.0]],
    );
    refused(
        &mut doc,
        punch(body, near_edge, "louver", json!({})),
        "runs off its face",
    );
    // Two louvers over each other.
    let crowded = points_sketch(
        &mut doc,
        "xy",
        &[[30.0, 20.0], [50.0, 20.0], [30.0, 60.0], [90.0, 60.0]],
    );
    refused(
        &mut doc,
        punch(body, crowded, "louver", json!({})),
        "punched forms overlap",
    );
    let four = points_sketch(&mut doc, "xy", &FOUR);
    // A louver shorter than its two end ramps.
    refused(
        &mut doc,
        punch(body, four, "louver", json!({"length":7})),
        "more than twice its height",
    );
    // A size the form does not take, and one it needs left out: the
    // definition itself is refused.
    let invalid = |doc: &mut Document<MockKernel>, def_: Value, part: &str| {
        let error = match doc.add_feature(&def(def_), None) {
            Ok(_) => panic!("not refused: {part}"),
            Err(error) => error.to_string(),
        };
        assert!(error.contains(part), "{error}");
        assert!(!has_feature_id(&error), "{error}");
    };
    invalid(
        &mut doc,
        punch(body, four, "dimple", json!({"length":7})),
        "a dimple takes a diameter, a depth, a draft and a bend radius",
    );
    invalid(
        &mut doc,
        punch(body, four, "knockout", json!({})),
        "a knockout takes a diameter, tabs, a tab width and a slot",
    );
    invalid(
        &mut doc,
        punch(body, four, "knockout", json!({"diameter":10,"tabs":13})),
        "one to twelve tabs",
    );
    invalid(
        &mut doc,
        punch(body, four, "dimple", json!({"open_side":"right"})),
        "only a louver has an open side",
    );
    // A dimple whose bends do not fit its depth.
    refused(
        &mut doc,
        punch(body, four, "dimple", json!({"depth":1,"draft":0})),
        "bends do not fit",
    );
}
