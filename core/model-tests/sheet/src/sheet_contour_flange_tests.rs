// SPDX-License-Identifier: MIT
//! Contour Flange on an edge of a sheet (mitcad#3127, GitHub
//! mitcad/Mitcad#877) on the mock kernel: the reported case's definition (a
//! 3 mm sheet, a two-line cross-section at one end of a free straight edge)
//! across the whole edge and with each kind of width accepted, its
//! parameters and references, an edit of the section, save and reopen, and
//! the refusals in words that leave the sheet as it was. The mock kernel
//! does not trim a sheet's panels, so the built bodies, their bends and the
//! Flat Pattern are checked with OCCT by the CLI fixture
//! `sheet_contour_flange`.

use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

/// The 35 x 20 plate x in [-30, 5], y in [0, 20], z in [-3, 0] (t 3, r 3,
/// the rules' back on the sketch, so the panel's front is z = -3), and on
/// the XZ plane (sketch y = -z) the section from the top corner of the
/// edge x = 5: up 20 (`c1`), then 15 outwards (`c4`).
fn sheet() -> (Document<MockKernel>, BodyUid, FeatureUid, FeatureUid) {
    let mut doc = Document::new(MockKernel::default());
    let rules = doc
        .add_feature(
            &def(json!({"type":"sheet_rules","thickness":3,"bend_radius":3,
                "allowance":{"type":"k_factor","k":0.3},"reference_side":"back",
                "bend_relief":{"type":"rectangular","width":2,"depth":3},
                "corner_relief":{"type":"round","width":2,"depth":3}})),
            None,
        )
        .unwrap()
        .uid;
    let base = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(base, [-30.0, 0.0], &num(35.0), &num(20.0))
        .unwrap()
        .region;
    let face = doc
        .add_feature(
            &def(json!({"type":"sheet_face","rules":rules,
                "profiles":[{"sketch":base,"region":region}]})),
            None,
        )
        .unwrap()
        .uid;
    assert_eq!(doc.status(face), Some(&FeatureStatus::Ok));
    let section = doc.add_sketch(SketchPlane::Xz).unwrap().uid;
    for (start, end) in [
        (json!([5, 0]), json!([5, -20])),
        (json!("p3"), json!([20, -20])),
    ] {
        doc.command(
            &json!({"cmd":"sketch.add_line","sketch":section,"start":start,"end":end}).to_string(),
        )
        .unwrap();
    }
    (doc, BodyUid::new(face, 0), base, section)
}

fn contour(body: BodyUid, base: FeatureUid, section: FeatureUid, curves: &[&str]) -> Value {
    json!({"type":"sheet_contour_flange","body":body,
        "boundary":{"panel":{"feature":body.feature,"slot":0},
                    "curve":{"type":"sketch","sketch":base,"segment":"c2[c1,c3]"}},
        "sketch":section,"curves":curves})
}

/// Whether the contour flange got past its own checks to the flange it
/// builds: built, or stopped where the mock kernel cannot trim the panel.
fn accepted(doc: &Document<MockKernel>, uid: FeatureUid) -> bool {
    match doc.status(uid) {
        Some(FeatureStatus::Ok) => true,
        Some(FeatureStatus::Failed(error)) => error
            .message
            .contains("does not support sheet domain trimming"),
        _ => false,
    }
}

fn refusal(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match doc.status(uid) {
        Some(FeatureStatus::Failed(error)) => error.message.clone(),
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn the_reported_section_and_every_width_are_accepted() {
    let (mut doc, body, base, section) = sheet();
    let uid = doc
        .add_feature(&def(contour(body, base, section, &["c4", "c1"])), None)
        .unwrap()
        .uid;
    assert!(accepted(&doc, uid), "{:?}", doc.status(uid));
    // The sketch, the face and the edge's sketch are references of the
    // feature.
    let refs = doc.feature(uid).unwrap().def.info().references().features;
    assert!(refs.contains(&section) && refs.contains(&base) && refs.contains(&body.feature));
    for extent in [
        json!({"type":"offsets","start":4,"end":6}),
        json!({"type":"width","width":"12 mm"}),
        json!({"type":"width","width":"6 mm","reverse":true,"from":{"point":[5,12,0]}}),
        json!({"type":"between","from":{"point":[5,3,0]},
            "to":{"origin":[0,15,0],"normal":[0,1,0]}}),
    ] {
        let mut d = contour(body, base, section, &["c1", "c4"]);
        d["extent"] = extent.clone();
        doc.edit_feature(uid, &def(d)).unwrap();
        assert!(accepted(&doc, uid), "{extent}: {:?}", doc.status(uid));
    }
}

#[test]
fn edits_of_the_section_and_the_offsets_survive_save_and_reopen() {
    let (mut doc, body, base, section) = sheet();
    let mut offsets = contour(body, base, section, &["c1", "c4"]);
    offsets["extent"] = json!({"type":"offsets","start":"4 mm","end":"6 mm"});
    let uid = doc.add_feature(&def(offsets), None).unwrap().uid;
    assert!(accepted(&doc, uid), "{:?}", doc.status(uid));
    // The offsets are parameters of the feature, under the extent's slots.
    let FeatureDef::SheetContourFlange(d) = &doc.feature(uid).unwrap().def else {
        panic!("contour flange definition");
    };
    let mut slots = Vec::new();
    d.map_params(&mut |slot, p| {
        slots.push(slot.to_owned());
        Ok::<_, ()>(*p)
    })
    .unwrap();
    assert_eq!(slots, ["extent.start", "extent.end"]);
    // The section's last line made longer: the feature follows it.
    doc.command(
        &json!({"cmd":"sketch.move","sketch":section,"entities":["p5"],"by":[5,0]}).to_string(),
    )
    .unwrap();
    assert!(accepted(&doc, uid), "{:?}", doc.status(uid));
    let saved = doc.to_json();
    assert!(saved.contains("sheet_contour_flange"), "{saved}");
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    // A design read is evaluated by its first recompute.
    reopened.recompute();
    assert!(accepted(&reopened, uid), "{:?}", reopened.status(uid));
    let FeatureDef::SheetContourFlange(again) = &reopened.feature(uid).unwrap().def else {
        panic!("contour flange definition");
    };
    assert_eq!(again.curves.len(), 2);
    assert!(again.extent.is_some());
}

/// Each refusal on a sheet of its own (a failed feature blocks the sheet
/// for the features after it): what is wrong in words, no names of curves,
/// the plate as it was.
#[test]
fn refusals_say_what_is_wrong_and_leave_the_sheet_as_it_was() {
    let cases: [(&str, &[&str], Option<Value>, &str); 4] = [
        (
            "offsets",
            &["c1", "c4"],
            Some(json!({"type":"offsets","start":12,"end":8})),
            "leave no width",
        ),
        ("apart", &["c1", "c4", "c6"], None, "not joined end to end"),
        ("off the edge", &["c6"], None, "does not start on the edge"),
        ("flat", &["c1"], None, "not at right angles to the edge"),
    ];
    for (case, curves, extent, part) in cases {
        let (mut doc, body, base, section) = sheet();
        let before = doc.body_shape(body).unwrap().bounds.unwrap();
        // A line apart from the chain, `c6`.
        doc.command(
            &json!({"cmd":"sketch.add_line","sketch":section,"start":[40,-5],"end":[50,-5]})
                .to_string(),
        )
        .unwrap();
        // The section on the plate's own plane is not at right angles to it.
        let sketch = if case == "flat" {
            let flat = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
            doc.command(
                &json!({"cmd":"sketch.add_line","sketch":flat,"start":[5,0],"end":[5,10]})
                    .to_string(),
            )
            .unwrap();
            flat
        } else {
            section
        };
        let mut d = contour(body, base, sketch, curves);
        if let Some(extent) = extent {
            d["extent"] = extent;
        }
        let uid = doc.add_feature(&def(d), None).unwrap().uid;
        let message = refusal(&doc, uid);
        assert!(message.contains(part), "{case}: {message}");
        assert!(
            !message.contains("c6") && !message.contains("sheet_"),
            "{case}: {message}"
        );
        let now = doc.body_shape(body).unwrap().bounds.unwrap();
        assert!(now.min == before.min && now.max == before.max, "{case}");
    }
    // Refused before any geometry: a line listed twice, negative offsets.
    let (mut doc, body, base, section) = sheet();
    let twice = contour(body, base, section, &["c1", "c1"]);
    assert!(doc.add_feature(&def(twice), None).is_err());
    let mut negative = contour(body, base, section, &["c1", "c4"]);
    negative["extent"] = json!({"type":"offsets","start":-1,"end":0});
    assert!(doc.add_feature(&def(negative), None).is_err());
}

/// The reported section along a chain of three edges of the plate
/// (mitcad#3380): `c2` (the section's), then `c1` and `c3` meeting it at
/// its ends.
fn on_chain(body: BodyUid, base: FeatureUid, section: FeatureUid) -> Value {
    let mut d = contour(body, base, section, &["c1", "c4"]);
    d["boundaries"] = json!([
        {"panel":{"feature":body.feature,"slot":0},
         "curve":{"type":"sketch","sketch":base,"segment":"c1[c4,c2]"}},
        {"panel":{"feature":body.feature,"slot":0},
         "curve":{"type":"sketch","sketch":base,"segment":"c3[c2,c4]"}}
    ]);
    d
}

/// A section of two lines on several edges is taken (mitcad#3380: every
/// wall and bend mitred at the corners, checked with OCCT by the CLI
/// fixture `sheet_contour_flange_edges`), and so is a corner's own miter
/// (the Corners list), which survives save and reopen; a corner that names
/// an edge the flange does not have is refused before any geometry.
#[test]
fn a_two_line_section_on_several_edges_and_a_corners_own_miter_are_taken() {
    let (mut doc, body, base, section) = sheet();
    let uid = doc
        .add_feature(&def(on_chain(body, base, section)), None)
        .unwrap()
        .uid;
    assert!(accepted(&doc, uid), "{:?}", doc.status(uid));
    let mut own = on_chain(body, base, section);
    own["corner_gap"] = json!("1 mm");
    own["corner_miters"] = json!([{"edges":[0,1],"miter":"earlier_runs_past"}]);
    doc.edit_feature(uid, &def(own)).unwrap();
    assert!(accepted(&doc, uid), "{:?}", doc.status(uid));
    let saved = doc.to_json();
    assert!(saved.contains("earlier_runs_past"), "{saved}");
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert!(accepted(&reopened, uid), "{:?}", reopened.status(uid));
    let FeatureDef::SheetContourFlange(again) = &reopened.feature(uid).unwrap().def else {
        panic!("contour flange definition");
    };
    assert_eq!(again.boundaries.len(), 2);
    assert_eq!(again.corner_miters.len(), 1);
    assert_eq!(again.corner_miters[0].edges, [0, 1]);
    // The corner gap is a parameter of the feature.
    let mut slots = Vec::new();
    again
        .map_params(&mut |slot, p| {
            slots.push(slot.to_owned());
            Ok::<_, ()>(*p)
        })
        .unwrap();
    assert_eq!(slots, ["corner_gap"]);
    // A corner of edges the flange does not have, or of one edge twice.
    for edges in [json!([0, 3]), json!([1, 1])] {
        let mut beyond = on_chain(body, base, section);
        beyond["corner_miters"] = json!([{"edges":edges,"miter":"bisect"}]);
        let e = doc.edit_feature(uid, &def(beyond)).expect_err("refused");
        assert!(
            e.to_string().contains("names edges it does not have"),
            "{e}"
        );
    }
}
