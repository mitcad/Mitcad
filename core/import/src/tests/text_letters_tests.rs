// SPDX-License-Identifier: MIT
//! The letters of a text as an extrusion's profiles where neighbouring
//! letters overlap a little (mitcad#2930) and where a sketch curve crosses
//! a letter (mitcad#5104).

use super::*;

/// A sketch on XY with the text "AB" of 10 mm, its outlines stored as the
/// file drew them (cm, from each pen): two 6 x 7 mm boxes, the second's pen
/// 5 mm on, so that they overlap by 1 mm.
fn overlapping_letters() -> Value {
    let square = |x0: f64, x1: f64| {
        json!([[
            [[x0, 0.0], [x1, 0.0]],
            [[x1, 0.0], [x1, 0.7]],
            [[x1, 0.7], [x0, 0.7]],
            [[x0, 0.7], [x0, 0.0]]
        ]])
    };
    json!({
        "index": 0, "name": "Sketch1", "objectType": "Sketch",
        "detail": {
            "referencePlane": {"kind": "construction_plane", "name": "XY", "origin": "XY"},
            "model_frame": {"sketch_to_model": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                                                [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "points": [], "curves": [],
            "texts": [{"id": "text0", "text": "AB", "height": 1.0, "position": [0.0, 0.0, 0.0],
                       "fontName": "Mock Sans", "penAligned": true, "glyphsAsDrawn": true,
                       "glyphs": [{"advance": 0.5, "contours": square(0.0, 0.6)},
                                  {"advance": 0.6, "contours": square(0.0, 0.6)}]}]
        }
    })
}

/// The text's letters are its profiles: the two letters' regions and the
/// one where they overlap, each bounded by the letters' outlines alone,
/// all three (before, none of them: no region's outline was one letter's).
#[test]
fn overlapping_letters_are_all_the_text_s_profiles() {
    let mut item = extrude(1, 0, "NewBodyFeatureOperation", "d2");
    item["detail"]["_f3d_text_profiles"] = json!({"texts": ["text0"], "profiles": 2, "only": true});
    let items = vec![overlapping_letters(), item];
    let mut doc = Document::new(MockKernel::default());
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut NoGeometry,
        &Options::default(),
    );
    assert_eq!(
        report.items[1].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let uid: FeatureUid = report.items[1].features[0].parse().unwrap();
    let Some(FeatureDef::Extrude(def)) = doc.feature(uid).map(|f| &f.def) else {
        panic!("{}", report.text());
    };
    assert_eq!(def.profiles.len(), 3, "{:?}", def.profiles);
}

/// A letter that a sketch curve crosses comes in pieces, all of them the
/// text's profiles (mitcad#5104: letters dipping below their baseline into
/// the profile circle they run along): "AB" as two 4 x 7 mm boxes 1 mm
/// apart and a circle of 4 mm round 3 mm below the first's middle, which
/// cuts the first box's bottom off. The first letter's two pieces and the
/// second letter are the extrusion's profiles, not the rest of the circle
/// (before, only the second letter: no other region's outline was a
/// letter's alone).
#[test]
fn a_letter_a_sketch_curve_crosses_is_a_profile_in_its_pieces() {
    let mut sketch = overlapping_letters();
    let square = |x0: f64, x1: f64| {
        json!([[
            [[x0, 0.0], [x1, 0.0]],
            [[x1, 0.0], [x1, 0.7]],
            [[x1, 0.7], [x0, 0.7]],
            [[x0, 0.7], [x0, 0.0]]
        ]])
    };
    let detail = &mut sketch["detail"];
    detail["texts"][0]["glyphs"] = json!([{"advance": 0.5, "contours": square(0.0, 0.4)},
                                          {"advance": 0.5, "contours": square(0.0, 0.4)}]);
    detail["points"] = json!([{"id": "p0", "xyz": [0.2, -0.3, 0.0]}]);
    detail["curves"] = json!([{"id": "c0", "type": "SketchCircle", "centerSketchPoint": "p0",
                               "radius": 0.4,
                               "geometry": {"type": "Circle3D", "center": [0.2, -0.3, 0.0],
                                            "normal": [0.0, 0.0, 1.0], "radius": 0.4}}]);
    let mut item = extrude(1, 0, "NewBodyFeatureOperation", "d2");
    item["detail"]["_f3d_text_profiles"] = json!({"texts": ["text0"], "profiles": 2, "only": true});
    let mut doc = Document::new(MockKernel::default());
    let report = import_design(
        &mut doc,
        &timeline_dump(vec![sketch, item]),
        &mut NoGeometry,
        &Options::default(),
    );
    assert_eq!(
        report.items[1].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let uid: FeatureUid = report.items[1].features[0].parse().unwrap();
    let Some(FeatureDef::Extrude(def)) = doc.feature(uid).map(|f| &f.def) else {
        panic!("{}", report.text());
    };
    // The first letter's pieces (above the circle and inside it) and the
    // second letter: 3 of the sketch's 4 regions.
    assert_eq!(def.profiles.len(), 3, "{:?}", def.profiles);
}

/// A glyph's `edges` (how many of a contour's pieces make each edge, the
/// file's curves, mitcad#2930) come with its stored outlines where they
/// take the contour's pieces: the first letter's box as two edges of two
/// pieces each; the second's, whose one edge of three leaves a piece out,
/// without them.
#[test]
fn a_glyph_s_edges_come_with_its_outlines() {
    let mut sketch = overlapping_letters();
    let glyphs = &mut sketch["detail"]["texts"][0]["glyphs"];
    glyphs[0]["edges"] = json!([[2, 2]]);
    glyphs[1]["edges"] = json!([[3]]);
    let mut doc = Document::new(MockKernel::default());
    let report = import_design(
        &mut doc,
        &timeline_dump(vec![sketch]),
        &mut NoGeometry,
        &Options::default(),
    );
    assert_eq!(
        report.items[0].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    // (The sketch's definition: the sketch query gives the stored outlines
    // only as `has_glyphs`, mitcad#416.)
    let uid: FeatureUid = report.items[0].features[0].parse().unwrap();
    let Some(FeatureDef::Sketch(def)) = doc.feature(uid).map(|f| &f.def) else {
        panic!("{}", report.text());
    };
    let stored = def.texts[0]
        .glyphs
        .as_ref()
        .unwrap_or_else(|| panic!("{:?}", def.texts[0]));
    assert!(stored.as_drawn, "{stored:?}");
    assert_eq!(stored.glyphs[0].edges, vec![vec![2, 2]], "{stored:?}");
    assert!(stored.glyphs[1].edges.is_empty(), "{stored:?}");
}
