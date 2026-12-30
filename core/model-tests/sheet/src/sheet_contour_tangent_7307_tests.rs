// SPDX-License-Identifier: MIT
//! Contour Flange measured by Tangent Length, a line's own reading and
//! Position (mitcad#7307) on the mock kernel: what the definition keeps
//! and leaves out, the straight the preview lists, save and reopen, and the
//! refusals. The bent geometry is checked with OCCT by the CLI fixtures
//! `sheet_contour_tangent` and `sheet_contour_flange_tangent`.

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

type Doc = Document<MockKernel>;

fn command(doc: &mut Doc, command: Value) {
    doc.command(&command.to_string()).unwrap();
}

/// The definition the feature keeps, as the `feature` query gives it.
fn kept(doc: &Doc, uid: FeatureUid) -> Value {
    let answer: Value = serde_json::from_str(
        &doc.query(&json!({"query":"feature","uid":uid}).to_string())
            .unwrap(),
    )
    .unwrap();
    answer["def"].clone()
}

/// Rules (t 2, r 3) and the section (0,0)-(40,0)-(40,30), `c1` and `c4`, on
/// XY.
fn chain() -> (Doc, FeatureUid, FeatureUid) {
    let mut doc = Document::new(MockKernel::default());
    let rules = doc.add_feature(&def(rules(2, "front")), None).unwrap().uid;
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    command(
        &mut doc,
        json!({"cmd":"sketch.add_line","sketch":sketch,"start":[0,0],"end":[40,0]}),
    );
    command(
        &mut doc,
        json!({"cmd":"sketch.add_line","sketch":sketch,"start":"p3","end":[40,30]}),
    );
    (doc, rules, sketch)
}

fn rules(thickness: u32, side: &str) -> Value {
    json!({"type":"sheet_rules","thickness":thickness,"bend_radius":3,
        "allowance":{"type":"k_factor","k":0.3},"reference_side":side,
        "bend_relief":{"type":"rectangular","width":2,"depth":3},
        "corner_relief":{"type":"round","width":2,"depth":3}})
}

fn with(mut def: Value, more: Value) -> Value {
    for (key, value) in more.as_object().unwrap() {
        def[key] = value.clone();
    }
    def
}

/// One line, a flat sheet (the mock kernel builds no bends): its straight is
/// listed for the view under Tangent Length alone.
#[test]
fn the_preview_lists_each_finished_straight_under_tangent_length() {
    let (mut doc, rules, sketch) = chain();
    let line = json!({"type":"sheet_contour","rules":rules,"sketch":sketch,
        "curves":["c1"],"width":50});
    let preview = |doc: &mut Doc, def: &Value| -> Value {
        let add = json!({"cmd":"add_feature","def":def});
        serde_json::from_str(&doc.preview(&add.to_string()).unwrap()).unwrap()
    };
    let sharp = preview(&mut doc, &line);
    assert_eq!(sharp["status"], "ok", "{sharp}");
    assert!(sharp.get("flange_sizes").is_none(), "{sharp}");
    let tangent = preview(&mut doc, &with(line, json!({"length":"tangent"})));
    assert_eq!(tangent["status"], "ok", "{tangent}");
    let lines = tangent["flange_sizes"]["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 1, "{tangent}");
    for (key, expected) in [("origin", [0.0; 3]), ("direction", [1.0, 0.0, 0.0])] {
        for (i, v) in expected.iter().enumerate() {
            assert!((lines[0][key][i].as_f64().unwrap() - v).abs() < 1e-9);
        }
    }
    assert!((lines[0]["length"].as_f64().unwrap() - 40.0).abs() < 1e-9);
}

/// A definition as saved before has no new field, one that names the
/// defaults keeps none either, and what differs is kept, saved and opened
/// again too.
#[test]
fn the_defaults_are_left_out_of_the_definition() {
    let (mut doc, rules, sketch) = chain();
    let plain = json!({"type":"sheet_contour","rules":rules,"sketch":sketch,
        "curves":["c1"],"width":50});
    let named = with(plain, json!({"length":"virtual_sharp","lines":[]}));
    let uid = doc.add_feature(&def(named.clone()), None).unwrap().uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let written = kept(&doc, uid);
    assert!(
        written.get("length").is_none() && written.get("lines").is_none(),
        "{written}"
    );
    let own = json!({"length":"tangent","lines":[{"curve":"c1","length":"virtual_sharp"}]});
    doc.edit_feature(uid, &def(with(named, own.clone())))
        .unwrap();
    let opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    let written = kept(&opened, uid);
    assert_eq!(written["length"], own["length"], "{written}");
    assert_eq!(written["lines"], own["lines"], "{written}");
}

#[test]
fn a_line_outside_the_section_or_given_twice_is_refused() {
    let (mut doc, rules, sketch) = chain();
    let line = json!({"type":"sheet_contour","rules":rules,"sketch":sketch,
        "curves":["c1"],"width":50});
    let own = json!({"curve":"c1","length":"tangent"});
    let outside = with(
        line.clone(),
        json!({"lines":[{"curve":"c4","length":"tangent"}]}),
    );
    let e = doc.add_feature(&def(outside), None).unwrap_err();
    assert!(
        format!("{e:?}").contains("not in the contour flange's section"),
        "{e:?}"
    );
    let twice = with(line, json!({"lines":[own.clone(), own]}));
    let e = doc.add_feature(&def(twice), None).unwrap_err();
    assert!(format!("{e:?}").contains("of its own twice"), "{e:?}");
}

/// A 3 mm plate x in [-30, 5], y in [0, 20], its edge x = 5 with the section
/// up 20 (`c1`) and 15 outwards (`c4`) from the top corner.
fn plate() -> (Doc, BodyUid, Value) {
    let mut doc = Document::new(MockKernel::default());
    let rules = doc.add_feature(&def(rules(3, "back")), None).unwrap().uid;
    let base = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(base, [-30.0, 0.0], &num(35.0), &num(20.0))
        .unwrap()
        .region;
    let face = json!({"type":"sheet_face","rules":rules,
        "profiles":[{"sketch":base,"region":region}]});
    let face = doc.add_feature(&def(face), None).unwrap().uid;
    let section = doc.add_sketch(SketchPlane::Xz).unwrap().uid;
    command(
        &mut doc,
        json!({"cmd":"sketch.add_line","sketch":section,"start":[5,0],"end":[5,-20]}),
    );
    command(
        &mut doc,
        json!({"cmd":"sketch.add_line","sketch":section,"start":"p3","end":[20,-20]}),
    );
    let body = BodyUid::new(face, 0);
    let flange = json!({"type":"sheet_contour_flange","body":body,
        "boundary":{"panel":{"feature":face,"slot":0},
                    "curve":{"type":"sketch","sketch":base,"segment":"c2[c1,c3]"}},
        "sketch":section,"curves":["c1","c4"]});
    (doc, body, flange)
}

/// What the feature's failure says; the mock kernel's own, that it trims no
/// panels, where the definition was taken.
fn said(doc: &Doc, uid: FeatureUid) -> String {
    match doc.status(uid) {
        Some(FeatureStatus::Failed(error)) => error.message.clone(),
        other => format!("{other:?}"),
    }
}

const TAKEN: &str = "does not support sheet domain trimming";

#[test]
fn every_position_is_taken_and_survives_save_and_reopen() {
    let (mut doc, _, flange) = plate();
    let uid = doc.add_feature(&def(flange.clone()), None).unwrap().uid;
    let written = kept(&doc, uid);
    for field in ["length", "lines", "position"] {
        assert!(written.get(field).is_none(), "{written}");
    }
    for position in ["bend_line", "inside", "outside", "side_tangent"] {
        let more = json!({"length":"tangent","position":position,
            "lines":[{"curve":"c4","length":"virtual_sharp"}]});
        doc.edit_feature(uid, &def(with(flange.clone(), more.clone())))
            .unwrap();
        let message = said(&doc, uid);
        assert!(message.contains(TAKEN), "{position}: {message}");
        let opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
        let written = kept(&opened, uid);
        for field in ["length", "lines", "position"] {
            assert_eq!(written[field], more[field], "{written}");
        }
    }
    // A bend that ends at the line is a Fold's and a Jog's (mitcad#7179).
    let end = def(with(flange, json!({"position":"bend_end"})));
    let e = doc.edit_feature(uid, &end).unwrap_err();
    assert!(format!("{e:?}").contains("Only a Fold or a Jog"), "{e:?}");
}

#[test]
fn what_cannot_be_built_is_refused_by_its_line_and_size() {
    for (more, part) in [
        // The line's own reading: 20 less setbacks of 13 and 10.
        (
            json!({"length":"tangent","radius":10,
                "lines":[{"curve":"c1","length":"virtual_sharp"}]}),
            "Line 1 of the cross-section, 20 mm long, is too short",
        ),
        (
            json!({"length":"tangent","radius":40,"position":"inside"}),
            "would start 43 mm inside the edge, but the face is only 35 mm deep",
        ),
    ] {
        let (mut doc, body, flange) = plate();
        let before = doc.body_shape(body).unwrap().bounds.unwrap();
        let uid = doc.add_feature(&def(with(flange, more)), None).unwrap().uid;
        let message = said(&doc, uid);
        assert!(message.contains(part), "{message}");
        let now = doc.body_shape(body).unwrap().bounds.unwrap();
        assert!(now.min == before.min && now.max == before.max);
    }
}
