// SPDX-License-Identifier: MIT
//! Sketch text in a font that draws its letters as overlapping strokes
//! (mitcad#3465, GitHub mitcad/Mitcad#1175), with the mock kernel's
//! "Mock Strokes": each letter is one profile region with its counters as
//! holes, so that Extrude takes every letter whole; a letter of two pieces
//! apart is two regions; the box letters of "Mock Sans", which do not
//! overlap, give one region per letter as before; and an Extrude whose
//! references name the pieces the strokes cut the letters into, as a
//! design saved them, extrudes the whole letters on recompute and says
//! that it found them under new keys.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::ProfileRef;
use mitcad_model::ids::FeatureUid;
use mitcad_model::internal::features::selected_regions;
use mitcad_model::sketch::text::letter_contours;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::CurveId;
use mitcad_model_api::DocumentApi;

const F1: FeatureUid = FeatureUid(1);

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn timeline_entry(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "timeline"}))["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == json!(uid))
        .cloned()
        .unwrap_or_else(|| panic!("no {uid} in the timeline"))
}

/// Sketch1 (F1) with `word` 10 mm high at the origin in `font`.
fn text(word: &str, font: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_text", "sketch": "F1", "text": word, "at": [0, 0],
               "height": 10, "font": font}),
    );
    doc
}

/// The glyph a region's outer loop lies on.
fn glyph_of(key: &mitcad_model::topo::RegionKey) -> Option<u32> {
    key.segments().find_map(|s| match &s.curve {
        CurveId::Glyph { glyph, .. } => Some(*glyph),
        _ => None,
    })
}

/// The letters' regions of Sketch1 (those bounded by the letters' ink, not
/// a counter's inside) in the order of their glyphs: each with its glyph,
/// its holes and its reference.
fn letters(doc: &Document<MockKernel>) -> Vec<(u32, usize, ProfileRef)> {
    let output = doc.sketch_output(F1).expect("Sketch1 evaluated");
    let ink: std::collections::BTreeSet<CurveId> =
        output.texts.iter().flat_map(letter_contours).collect();
    let mut out: Vec<(u32, usize, ProfileRef)> = output
        .region_info
        .iter()
        .filter(|r| r.profile.key.segments().all(|s| ink.contains(&s.curve)))
        .map(|r| {
            (
                glyph_of(&r.profile.key).expect("a letter's region"),
                r.holes.len(),
                ProfileRef {
                    sketch: F1,
                    region: r.profile.key.clone(),
                },
            )
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.region.cmp(&b.2.region)));
    out
}

/// The current keys of the regions `profiles` select in Sketch1, sorted.
fn selected_keys(doc: &Document<MockKernel>, profiles: &[ProfileRef]) -> Vec<String> {
    let output = doc.sketch_output(F1).expect("Sketch1 evaluated");
    let selected =
        selected_regions(output, profiles).unwrap_or_else(|p| panic!("no region for {}", p.region));
    let mut keys: Vec<String> = output
        .region_info
        .iter()
        .filter(|r| selected.iter().any(|s| s.loops == r.profile.loops))
        .map(|r| r.profile.key.to_string())
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

fn extrude(doc: &mut Document<MockKernel>, profiles: &[ProfileRef]) -> String {
    let def = json!({"type": "extrude", "profiles": profiles,
                     "extent": {"type": "distance", "distance": 2}, "operation": "new_body"});
    let added = command(doc, json!({"cmd": "add_feature", "def": def}));
    added["uid"].as_str().unwrap().to_owned()
}

#[test]
fn overlapping_strokes_make_whole_letters_that_extrude() {
    let mut doc = text("TteRABi", "Mock Strokes");
    let found = letters(&doc);
    // One region per letter with its counters as holes: the T and the t
    // without seams, the e's body with its two counters open, the R, the A
    // (whose counter only its strokes close) and the B with theirs; the
    // i's stem and dot apart, two regions.
    let shape: Vec<(u32, usize)> = found.iter().map(|(g, holes, _)| (*g, *holes)).collect();
    assert_eq!(
        shape,
        [
            (0, 0),
            (1, 0),
            (2, 2),
            (3, 1),
            (4, 1),
            (5, 2),
            (6, 0),
            (6, 0)
        ]
    );
    // Every region of the sketch is a letter or a counter's inside: no
    // piece of a stroke inside a letter is a region of its own.
    let all = doc.sketch_output(F1).unwrap().region_info.len();
    assert_eq!(all, found.len() + 2 + 1 + 1 + 2);
    let picked: Vec<ProfileRef> = found.into_iter().map(|(_, _, p)| p).collect();
    let extrusion = extrude(&mut doc, &picked);
    assert_eq!(timeline_entry(&doc, &extrusion)["status"], json!("ok"));
    let selected = selected_regions(doc.sketch_output(F1).unwrap(), &picked).unwrap();
    assert_eq!(selected.len(), 8);
}

#[test]
fn letters_that_do_not_overlap_stay_one_region_each() {
    // The control: box letters, each one contour with its counters, as
    // before (mitcad#1993's letters).
    let mut doc = text("TteRAB", "Mock Sans");
    let output = doc.sketch_output(F1).unwrap();
    assert!(output.texts.iter().all(|t| t.unmerged.is_none()));
    let found = letters(&doc);
    let shape: Vec<(u32, usize)> = found.iter().map(|(g, holes, _)| (*g, *holes)).collect();
    assert_eq!(shape, [(0, 0), (1, 0), (2, 1), (3, 1), (4, 1), (5, 2)]);
    let picked: Vec<ProfileRef> = found.into_iter().map(|(_, _, p)| p).collect();
    let extrusion = extrude(&mut doc, &picked);
    assert_eq!(timeline_entry(&doc, &extrusion)["status"], json!("ok"));
}

#[test]
fn references_to_the_pieces_the_strokes_cut_extrude_the_whole_letters() {
    // An Extrude saved while the T's and the t's strokes cut them into
    // pieces: its references name those pieces (the regions of the
    // contours as the font gives them), every piece picked.
    let mut doc = text("Tt", "Mock Strokes");
    let output = doc.sketch_output(F1).unwrap();
    let pieces: Vec<ProfileRef> = output
        .own
        .unmerged()
        .iter()
        .map(|r| ProfileRef {
            sketch: F1,
            region: r.profile.key.clone(),
        })
        .collect();
    // The T's bar left and right of the stem, where they overlap, and the
    // stem below; the t's crossing and its four arms.
    assert_eq!(pieces.len(), 4 + 5, "{pieces:?}");
    let whole: Vec<String> = letters(&doc)
        .iter()
        .map(|(_, _, p)| p.region.to_string())
        .collect();
    assert_eq!(whole.len(), 2);
    // On recompute each finds the letter it lies in: the two letters whole.
    let extrusion = extrude(&mut doc, &pieces);
    let mut expected = whole.clone();
    expected.sort();
    assert_eq!(selected_keys(&doc, &pieces), expected);
    let selected = selected_regions(doc.sketch_output(F1).unwrap(), &pieces).unwrap();
    assert_eq!(selected.len(), 2, "each letter once");
    // Found under new keys, which the Extrude says, the letters its places.
    let entry = timeline_entry(&doc, &extrusion);
    assert_eq!(entry["status"], json!("warning"), "{entry}");
    let places: Vec<&Value> = entry["notices"]
        .as_array()
        .unwrap_or_else(|| panic!("{entry}"))
        .iter()
        .flat_map(|n| n["places"].as_array().into_iter().flatten())
        .collect();
    assert!(
        places.iter().all(|p| p["kind"] == json!("region")),
        "{entry}"
    );
    // A reference to the letter as it is now is exact: no warning.
    let now: Vec<ProfileRef> = letters(&doc).into_iter().map(|(_, _, p)| p).collect();
    let exact = extrude(&mut doc, &now);
    assert_eq!(timeline_entry(&doc, &exact)["status"], json!("ok"));
}
