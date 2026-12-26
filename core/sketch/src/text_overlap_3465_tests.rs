// SPDX-License-Identifier: MIT
//! Overlapping strokes of a glyph merged into the outline of the area the
//! font fills (mitcad#3465, GitHub mitcad/Mitcad#1175), with synthetic
//! glyphs drawn as some fonts draw them: a T of a bar and a stem reaching
//! into it, a t of two crossing strokes, an e whose bar crosses its
//! counter, an R of a stem, a bowl and a leg, an A whose counter only its
//! three strokes close. Each letter is one region with its counters as
//! holes; glyphs without overlaps, separate pieces and letters placed over
//! each other stay as they were; a reference picked on the pieces the
//! strokes cut finds the merged region it lies in.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::SketchText;
use crate::def::{OwnRegions, SketchOutput};
use crate::geometry::{Curve2, P2, polygon_area};
use crate::kernel::{FontGlyphs, Glyph};
use crate::profile::SketchFrame;
use crate::regions::{Region, regions_and_layout};
use crate::solve::Solved;
use crate::text::{self, TextOutline, composite};
use crate::topo::CurveId;

type Contour = Vec<Vec<[f64; 2]>>;

/// A closed contour of lines through the points.
fn polygon(points: &[P2]) -> Contour {
    (0..points.len())
        .map(|i| vec![points[i], points[(i + 1) % points.len()]])
        .collect()
}

/// A rectangle, counter-clockwise or (as TrueType draws outer contours)
/// clockwise.
fn rect(x0: f64, y0: f64, x1: f64, y1: f64, ccw: bool) -> Contour {
    let mut corners = vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    if !ccw {
        corners.reverse();
    }
    polygon(&corners)
}

/// The synthetic glyph of a character (em units).
fn glyph(c: char) -> Vec<Contour> {
    match c {
        // Bar and stem, clockwise: the stem's top on the bar's top.
        'T' => vec![
            rect(0.05, 0.6, 0.6, 0.7, false),
            rect(0.275, 0.0, 0.375, 0.7, false),
        ],
        // Two crossing strokes, clockwise.
        't' => vec![
            rect(0.25, 0.0, 0.35, 0.7, false),
            rect(0.1, 0.4, 0.5, 0.5, false),
        ],
        // A ring with a curved top, and a bar across its counter.
        'e' => vec![
            vec![
                vec![[0.1, 0.0], [0.6, 0.0]],
                vec![[0.6, 0.0], [0.6, 0.5]],
                vec![[0.6, 0.5], [0.35, 0.9], [0.1, 0.5]],
                vec![[0.1, 0.5], [0.1, 0.0]],
            ],
            rect(0.2, 0.1, 0.5, 0.55, false),
            rect(0.15, 0.25, 0.55, 0.35, true),
        ],
        // A stem; a bowl with a curved side and its counter, whose left side
        // lies on the stem's right side; a leg reaching into the bowl.
        'R' => vec![
            rect(0.1, 0.0, 0.25, 0.7, true),
            vec![
                vec![[0.1, 0.35], [0.45, 0.35]],
                vec![[0.45, 0.35], [0.65, 0.525], [0.45, 0.7]],
                vec![[0.45, 0.7], [0.1, 0.7]],
                vec![[0.1, 0.7], [0.1, 0.35]],
            ],
            rect(0.25, 0.45, 0.42, 0.6, false),
            polygon(&[[0.45, 0.0], [0.6, 0.0], [0.42, 0.4], [0.3, 0.4]]),
        ],
        // Two legs meeting at the top and a crossbar: the counter between
        // them is no contour of the font.
        'A' => vec![
            polygon(&[[0.05, 0.0], [0.17, 0.0], [0.4, 0.7], [0.28, 0.7]]),
            polygon(&[[0.53, 0.0], [0.65, 0.0], [0.42, 0.7], [0.3, 0.7]]),
            rect(0.2, 0.2, 0.5, 0.3, true),
        ],
        // A stem and its dot: two pieces apart.
        'i' => vec![
            rect(0.25, 0.0, 0.35, 0.5, true),
            rect(0.25, 0.6, 0.35, 0.7, true),
        ],
        // A letter with a counter, as fonts without overlaps draw it.
        'O' => vec![
            rect(0.1, 0.0, 0.6, 0.7, true),
            rect(0.25, 0.2, 0.45, 0.5, false),
        ],
        // A rectangle drawn twice.
        'I' => vec![
            rect(0.2, 0.0, 0.4, 0.7, true),
            rect(0.2, 0.0, 0.4, 0.7, true),
        ],
        // Half an em wide, for letters placed over each other.
        _ => vec![rect(0.0, 0.0, 0.5, 0.7, true)],
    }
}

/// The synthetic font: `advance` em from one letter to the next.
fn font(content: &str, advance: f64) -> FontGlyphs {
    FontGlyphs {
        family: "Strokes".into(),
        fallback: false,
        ascender: 0.75,
        descender: -0.25,
        cap_height: 0.0,
        line_spacing: 1.2,
        glyphs: content
            .chars()
            .map(|c| Glyph {
                advance,
                contours: glyph(c),
            })
            .collect(),
    }
}

/// `content` 10 mm high at the origin, laid out in the synthetic font.
fn laid_out(content: &str, advance: f64) -> TextOutline {
    let text: SketchText = serde_json::from_value(serde_json::json!({
        "id": "t1", "text": content, "at": [0.0, 0.0], "height": 10.0
    }))
    .unwrap();
    text::layout(
        &text,
        &font(content, advance),
        &BTreeMap::new(),
        &BTreeMap::new(),
    )
    .unwrap()
}

/// The regions of the outline, and those of the outline as the font gives
/// it.
fn regions(outline: &TextOutline) -> Vec<Region> {
    regions_and_layout(&outline.region_curves()).0
}

/// The glyph contour `t1.g<g>.c<c>`.
fn id(g: u32, c: u32) -> CurveId {
    CurveId::Glyph {
        text: crate::EntityUid(1),
        glyph: g,
        contour: c,
    }
}

/// The regions of glyph `g` (those whose outer loop is on its contours).
fn of_glyph(regions: &[Region], g: u32) -> Vec<&Region> {
    regions
        .iter()
        .filter(|r| {
            r.profile
                .key
                .segments()
                .all(|s| matches!(&s.curve, CurveId::Glyph { glyph, .. } if *glyph == g))
        })
        .collect()
}

/// The letter's region: the largest of the glyph's.
fn letter(regions: &[Region], g: u32) -> &Region {
    of_glyph(regions, g)
        .into_iter()
        .max_by(|a, b| a.area.abs().total_cmp(&b.area.abs()))
        .unwrap_or_else(|| panic!("no region of glyph {g}"))
}

/// The signed area a contour bounds (counter-clockwise positive).
fn contour_area(outline: &TextOutline, c: &CurveId) -> f64 {
    let contour = outline
        .contours
        .iter()
        .find(|x| &x.id == c)
        .unwrap_or_else(|| panic!("no contour {c}"));
    let curve = composite(&contour.parts).unwrap();
    let (lo, hi) = curve.domain();
    polygon_area(&curve.sample(lo, hi))
}

#[test]
fn the_t_strokes_merge_without_seams() {
    let outline = laid_out("Tt", 0.7);
    assert!(outline.unmerged.is_some(), "the strokes overlap");
    // One contour per letter, named after its first stroke.
    let ids: Vec<&CurveId> = outline.contours.iter().map(|c| &c.id).collect();
    assert_eq!(ids, [&id(0, 0), &id(1, 0)]);
    // The T's outline: the bar's top whole (the stem's top lay on it), the
    // bar's ends and underside, the stem's sides and foot: eight lines,
    // clockwise as the font draws it.
    let t = &outline.contours[0];
    assert_eq!(t.parts.len(), 8, "{:?}", t.parts);
    assert!(t.parts.iter().all(|p| matches!(p, Curve2::Line { .. })));
    assert!(contour_area(&outline, &id(0, 0)) < 0.0);
    // A cross of twelve sides for the t.
    assert_eq!(outline.contours[1].parts.len(), 12);
    // Each letter one region without holes: no edge inside the ink.
    let all = regions(&outline);
    assert_eq!(all.len(), 2, "{all:?}");
    // 10 mm high: the T's bar 5.5 x 1 mm and its stem 1 x 6 mm below it;
    // the t's stem 1 x 7 mm and its bar 4 x 1 mm less where they cross.
    assert!((letter(&all, 0).area.abs() - 11.5).abs() < 1e-6);
    assert!((letter(&all, 1).area.abs() - 10.0).abs() < 1e-6);
    assert!(all.iter().all(|r| r.holes.is_empty()));
}

#[test]
fn the_e_is_one_body_with_its_counters_open() {
    let outline = laid_out("e", 0.7);
    let unmerged = outline
        .unmerged
        .clone()
        .expect("the bar crosses the counter");
    // The outer contour meets no other: it keeps its name, its pieces and
    // its curved top exactly.
    assert_eq!(outline.contours[0], unmerged[0]);
    assert!(matches!(outline.contours[0].parts[2], Curve2::Nurbs(_)));
    // The counter is two counters now, above and below the bar: the
    // larger keeps the counter's name, the other is numbered after the
    // glyph's three contours.
    let ids: Vec<&CurveId> = outline.contours.iter().map(|c| &c.id).collect();
    assert_eq!(ids, [&id(0, 0), &id(0, 1), &id(0, 3)]);
    let all = regions(&outline);
    // The body with both counters as holes, and the counters' insides.
    assert_eq!(all.len(), 3, "{all:?}");
    let body = letter(&all, 0);
    assert_eq!(body.holes.len(), 2);
    // A 5 x 5 mm block with its arch (two thirds of the 5 x 4 mm triangle
    // of its control points) less the counters, 3 x 2 and 3 x 1.5 mm.
    let expected = 25.0 + 2.0 / 3.0 * 10.0 - 6.0 - 4.5;
    assert!((body.area.abs() - expected).abs() < 1e-6, "{}", body.area);
}

#[test]
fn the_r_is_whole_with_its_counter_open() {
    let outline = laid_out("R", 0.7);
    assert!(outline.unmerged.is_some());
    let all = regions(&outline);
    // The letter with its counter as a hole, and the counter's inside.
    assert_eq!(all.len(), 2, "{all:?}");
    let r = letter(&all, 0);
    assert_eq!(r.holes.len(), 1);
    // Stem, bowl and leg less their overlaps and the counter (em², 10 mm
    // high): 0.105 + 0.145833 - 0.0525 - 0.0255 + 0.054 - 0.0060938.
    let expected =
        100.0 * (0.105 + 0.35 * 0.35 + 2.0 / 3.0 * 0.035 - 0.0525 - 0.0255 + 0.054 - 0.00609375);
    assert!(
        (r.area.abs() - expected).abs() < 1e-6,
        "{} {expected}",
        r.area
    );
    // The bowl's curved side is still a curve.
    assert!(
        outline
            .contours
            .iter()
            .flat_map(|c| &c.parts)
            .any(|p| matches!(p, Curve2::Nurbs(_)))
    );
}

#[test]
fn the_counter_three_strokes_close_is_a_hole() {
    let outline = laid_out("A", 0.7);
    let all = regions(&outline);
    // The letter with the triangle between its legs above the crossbar as
    // a hole, and that triangle's inside; below the crossbar the legs stand
    // apart, open to the baseline.
    assert_eq!(all.len(), 2, "{all:?}");
    let a = letter(&all, 0);
    assert_eq!(a.holes.len(), 1);
    // Outer loop named after the first leg; the counter numbered after the
    // three strokes.
    let ids: Vec<&CurveId> = outline.contours.iter().map(|c| &c.id).collect();
    assert_eq!(ids, [&id(0, 0), &id(0, 3)]);
}

#[test]
fn glyphs_without_overlaps_and_separate_pieces_stay_as_they_were() {
    // The i's stem and dot apart, the O with its counter: nothing merged.
    let outline = laid_out("iO", 0.7);
    assert_eq!(outline.unmerged, None);
    let ids: Vec<&CurveId> = outline.contours.iter().map(|c| &c.id).collect();
    assert_eq!(ids, [&id(0, 0), &id(0, 1), &id(1, 0), &id(1, 1)]);
    let all = regions(&outline);
    // The stem, the dot, the O with its hole, the counter's inside.
    assert_eq!(all.len(), 4, "{all:?}");
    assert_eq!(of_glyph(&all, 0).len(), 2);
}

#[test]
fn a_contour_drawn_twice_is_one() {
    let outline = laid_out("I", 0.7);
    assert!(outline.unmerged.is_some());
    assert_eq!(outline.contours.len(), 1);
    assert_eq!(outline.contours[0], outline.unmerged.as_ref().unwrap()[0]);
    assert_eq!(regions(&outline).len(), 1);
}

#[test]
fn letters_placed_over_each_other_are_not_merged() {
    // Two boxes 5 mm wide, 3 mm apart: each glyph has one contour, and the
    // letters cross each other as before.
    let outline = laid_out("xx", 0.3);
    assert_eq!(outline.unmerged, None);
    assert_eq!(outline.contours.len(), 2);
    assert_eq!(regions(&outline).len(), 3);
}

/// The evaluated sketch of a text alone, with the curves before the merge.
fn output(outline: &TextOutline) -> SketchOutput {
    let (info, layout) = regions_and_layout(&outline.region_curves());
    let before = outline.before_merge().expect("strokes merged");
    SketchOutput {
        frame: SketchFrame::XY,
        plane: SketchFrame::XY,
        base: SketchFrame::XY,
        regions: info.iter().map(|r| r.profile.clone()).collect(),
        region_info: info,
        layout: Arc::new(layout),
        solved: Arc::new(Solved::default()),
        texts: Arc::new(vec![outline.clone()]),
        moved: Default::default(),
        follow: Default::default(),
        offset_point_aliases: Default::default(),
        own: Arc::new(OwnRegions::default().with_unmerged(before.region_curves())),
        retrimmed: None,
        developed: None,
    }
}

#[test]
fn references_to_the_pieces_the_strokes_cut_find_the_merged_regions() {
    let outline = laid_out("e", 0.7);
    let sketch = output(&outline);
    let before = regions(&outline.before_merge().unwrap());
    let body = letter(&sketch.region_info, 0).profile.key.clone();
    // Every region the strokes cut, picked as a design saved them: the
    // pieces of ink find the body, the pieces of the counter the counter
    // they lie in, each under its new key.
    let mut ink = 0;
    for old in &before {
        let found = sketch
            .found(&old.profile.key)
            .unwrap_or_else(|| panic!("{} finds nothing", old.profile.key));
        assert_eq!(found.regions.len(), 1);
        let now = &found.regions[0].profile.key;
        // The ring's key (the outer contour alone) is the body's still;
        // every other one is found under a new key.
        assert_eq!(found.exact, &old.profile.key == now, "{}", old.profile.key);
        let inside = crate::regions::deep_point(&old.outline, &old.holes, old.centroid).unwrap();
        let is_ink = text::letter_contours(&outline)
            .iter()
            .any(|c| now.segments().all(|s| &s.curve == c));
        if is_ink {
            ink += 1;
            assert_eq!(now, &body, "{}", old.profile.key);
        } else {
            // A counter: the region it lies in has no holes.
            assert!(found.regions[0].holes.is_empty());
            assert!(crate::geometry::polygon_contains(
                &found.regions[0].outline,
                inside
            ));
        }
    }
    assert!(ink >= 3, "the bar, the ring's pieces and their overlaps");
    // A key that names no region before or now finds nothing.
    let gone: crate::topo::RegionKey = "r{t1.g0.c7}".parse().unwrap();
    assert!(sketch.found(&gone).is_none());
}

/// The reported examples with real fonts, read from their files (the path
/// of a font file a text uses, which shapes the text as it is laid out
/// for installed fonts too): `MITCAD_TEXT_FONT_FILES` names them, separated
/// by `;` (for instance Roboto Black and Arial Black). Every piece of every
/// letter has the font's ink on one side and not on the other (by the
/// font's own contours, nonzero): no edge inside a letter, none missing.
#[test]
#[ignore = "reads the font files MITCAD_TEXT_FONT_FILES names"]
fn font_files_give_letters_without_inner_edges() {
    let Ok(files) = std::env::var("MITCAD_TEXT_FONT_FILES") else {
        return;
    };
    for path in files.split(';').filter(|p| !p.is_empty()) {
        let font = crate::fonts::FontData::read(std::path::Path::new(path), 0)
            .unwrap_or_else(|e| panic!("{path}: {e}"));
        for word in ["Test", "Roboto Black", "Arial Black", "ABRe"] {
            let glyphs = font.shape(word, false).glyphs;
            let text: SketchText = serde_json::from_value(serde_json::json!({
                "id": "t1", "text": word, "at": [0.0, 0.0], "height": 10.0
            }))
            .unwrap();
            let outline = text::layout(&text, &glyphs, &BTreeMap::new(), &BTreeMap::new())
                .unwrap_or_else(|e| panic!("{path} {word}: {e}"));
            let before = outline.before_merge().unwrap_or_else(|| outline.clone());
            let glyph = |c: &CurveId| match c {
                CurveId::Glyph { glyph, .. } => *glyph,
                _ => u32::MAX,
            };
            for contour in &outline.contours {
                let g = glyph(&contour.id);
                let own: Vec<Vec<P2>> = before
                    .contours
                    .iter()
                    .filter(|c| glyph(&c.id) == g)
                    .flat_map(|c| c.parts.iter().map(text::bezier))
                    .collect();
                let own: Vec<&[P2]> = own.iter().map(Vec::as_slice).collect();
                for part in &contour.parts {
                    let (left, right) = crate::text_overlap::sides(&own, &text::bezier(part), 1e-3);
                    assert!(
                        (left != 0) != (right != 0),
                        "{path} {word}: a piece of {} has ink on both sides or neither",
                        contour.id
                    );
                }
            }
            let all = regions(&outline);
            let letters = text::letter_contours(&outline);
            let ink = all
                .iter()
                .filter(|r| r.profile.key.segments().all(|s| letters.contains(&s.curve)))
                .count();
            eprintln!(
                "{path} ({}): {word}: {} contours ({} as the font gives them), {} regions, {ink} \
                 of them letters' ink",
                outline.family,
                outline.contours.len(),
                before.contours.len(),
                all.len()
            );
        }
    }
}
