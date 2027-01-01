// SPDX-License-Identifier: MIT
//! Letters whose curves double back at a corner and cross again a hair from
//! it (mitcad#8065, GitHub mitcad/Mitcad#2132), as a font's h, r and u do
//! where the arch leaves the stem. The font's fill ends where the curves
//! cross; kept as the font draws them, the contour crossed itself and made
//! no profile face. The synthetic corners are a parabola and its mirror
//! image, sheared: they meet at the corner and again at a point known
//! exactly.

use std::collections::BTreeMap;

use crate::SketchText;
use crate::geometry::P2;
use crate::kernel::{FontGlyphs, Glyph};
use crate::regions::regions_and_layout;
use crate::text::{self, TextOutline};

/// Em units: the corner, the height of the curves from it, half the width
/// between their far ends and the shear.
const CORNER: P2 = [0.3, 0.3];
const RISE: f64 = 0.4;
const HALF: f64 = 0.1;
const SHEAR: f64 = 0.3;
/// The text's height (mm): an em.
const HEIGHT: f64 = 10.0;

/// One of the two curves from the corner, a cubic: with `side` 1 it ends on
/// the left, `rise` above the corner. They cross where they are `second`
/// above it.
fn from_corner(side: f64, second: f64, rise: f64) -> Vec<P2> {
    let tau = second / rise;
    let q = [
        [0.0, 0.0],
        [side * HALF * tau / 2.0, rise / 2.0],
        [side * HALF * (tau - 1.0), rise],
    ];
    let mix = |a: P2, b: P2, f: f64| [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
    [
        q[0],
        mix(q[0], q[1], 2.0 / 3.0),
        mix(q[1], q[2], 1.0 / 3.0),
        q[2],
    ]
    .iter()
    .map(|p| [CORNER[0] + p[0] + SHEAR * p[1], CORNER[1] + p[1]])
    .collect()
}

/// The area between the curves, `rise` high, beyond where they cross (em²).
fn between(second: f64, rise: f64) -> f64 {
    let tau = second.max(0.0) / rise;
    2.0 * HALF * rise * (1.0 / 3.0 - tau / 2.0 + tau.powi(3) / 6.0)
}

/// A block with the curves as a notch in its top (the crotch of an h), or
/// the area between them alone, a spike; counter-clockwise.
fn glyph(notch: bool, second: f64) -> Vec<Vec<P2>> {
    let left = from_corner(1.0, second, RISE);
    let right = from_corner(-1.0, second, RISE);
    let back = |c: &[P2]| -> Vec<P2> { c.iter().rev().copied().collect() };
    if !notch {
        return vec![right.clone(), vec![right[3], left[3]], back(&left)];
    }
    let top = CORNER[1] + RISE;
    vec![
        vec![[0.05, 0.0], [0.55, 0.0]],
        vec![[0.55, 0.0], [0.55, top]],
        vec![[0.55, top], right[3]],
        back(&right),
        left.clone(),
        vec![left[3], [0.05, top]],
        vec![[0.05, top], [0.05, 0.0]],
    ]
}

fn laid_out(contour: Vec<Vec<P2>>) -> TextOutline {
    let text: SketchText = serde_json::from_value(serde_json::json!({
        "id": "t1", "text": "h", "at": [0.0, 0.0], "height": HEIGHT
    }))
    .unwrap();
    let font = FontGlyphs {
        family: "Corners".into(),
        fallback: false,
        ascender: 0.75,
        descender: -0.25,
        cap_height: 0.0,
        line_spacing: 1.2,
        glyphs: vec![Glyph {
            advance: 0.7,
            contours: vec![contour],
        }],
    };
    text::layout(&text, &font, &BTreeMap::new(), &BTreeMap::new()).unwrap()
}

fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[test]
fn curves_that_cross_again_beside_a_corner_end_where_they_cross() {
    for notch in [true, false] {
        // From the reported font's distances (thousandths of an em) to one
        // whose crossings the curves' own intersection tells apart.
        for second in [3.1e-5, 1.08e-4, 1.35e-4, 1.58e-4, 1e-3] {
            let case = format!("notch {notch}, second crossing at {second}");
            let contour = glyph(notch, second);
            let count = contour.len();
            let outline = laid_out(contour);
            assert!(outline.unmerged.is_some(), "{case}: left as it was");
            // One contour of as many pieces, each going on where the one
            // before it ends.
            assert_eq!(outline.contours.len(), 1, "{case}");
            let parts = &outline.contours[0].parts;
            assert_eq!(parts.len(), count, "{case}: {parts:?}");
            let ends: Vec<(P2, P2)> = parts.iter().map(|p| p.ends().unwrap()).collect();
            for (k, end) in ends.iter().enumerate() {
                assert_eq!(end.1, ends[(k + 1) % count].0, "{case}: piece {k}");
            }
            // The corner is the crossing now, not where the font's curves
            // meet.
            let crossing = [
                HEIGHT * (CORNER[0] + SHEAR * second),
                HEIGHT * (CORNER[1] + second),
            ];
            let off = ends
                .iter()
                .map(|(start, _)| dist(*start, crossing))
                .fold(f64::INFINITY, f64::min);
            assert!(off < 1e-9, "{case}: the nearest joint is {off:e} mm off");
            let met = [HEIGHT * CORNER[0], HEIGHT * CORNER[1]];
            assert!(
                ends.iter().all(|(start, _)| dist(*start, met) > 1e-4),
                "{case}"
            );
            // The area the font fills.
            let regions = regions_and_layout(&outline.region_curves()).0;
            assert_eq!(regions.len(), 1, "{case}: {regions:?}");
            let block = 0.5 * (CORNER[1] + RISE);
            let filled = if notch {
                block - between(second, RISE)
            } else {
                between(second, RISE)
            };
            let area = regions[0].area.abs();
            assert!(
                (area - filled * HEIGHT * HEIGHT).abs() < 1e-8,
                "{case}: {area} mm2"
            );
        }
    }
}

/// The curves so flat that they leave the corner wide apart: the loop up to
/// where they cross is up to a third as wide as it is long, ink by the nonzero rule
/// (wound the other way), and smaller than a font's grid can draw. It was a
/// region of its own beside the letter's.
#[test]
fn a_speck_between_a_corner_and_the_crossing_beside_it_is_no_region() {
    let rise = 0.005;
    for second in [3.1e-5, 1.08e-4, 1.35e-4, 1.58e-4] {
        let left = from_corner(1.0, second, rise);
        let right = from_corner(-1.0, second, rise);
        let top = right[3][1] + 0.6;
        // A block standing on the spike's far ends.
        let contour = vec![
            right.clone(),
            vec![right[3], [right[3][0], top]],
            vec![[right[3][0], top], [left[3][0], top]],
            vec![[left[3][0], top], left[3]],
            left.iter().rev().copied().collect(),
        ];
        let outline = laid_out(contour);
        assert!(outline.unmerged.is_some(), "{second}: left as it was");
        assert_eq!(outline.contours.len(), 1, "{second}");
        assert_eq!(outline.contours[0].parts.len(), 5, "{second}");
        let regions = regions_and_layout(&outline.region_curves()).0;
        assert_eq!(regions.len(), 1, "{second}: {regions:?}");
        let filled = between(second, rise) + 0.6 * (right[3][0] - left[3][0]);
        let area = regions[0].area.abs();
        assert!(
            (area - filled * HEIGHT * HEIGHT).abs() < 1e-8,
            "{second}: {area} mm2"
        );
    }
}

/// A crotch as an h's: the paper below the corner, the curves up from it to
/// where they cross again, over and down to the feet. The loop hangs in the
/// paper right beside the letter's own edges, so only a point just outside it
/// tells what is there.
#[test]
fn a_speck_that_hangs_in_a_crotch_leaves_its_edges_whole() {
    let depth = 0.3;
    for (tau, bend) in [(0.01, 0.45), (0.02, 0.45), (0.02, 0.475), (0.03, 0.475)] {
        let case = format!("crossing at {tau}, bend {bend}");
        // x = side HALF (tau t - t^2), y = rise t - depth t^2.
        let rise = depth * tau / bend;
        let curve = |side: f64| -> Vec<P2> {
            let (q1, q2) = (
                [side * HALF * tau / 2.0, rise / 2.0],
                [side * HALF * (tau - 1.0), rise - depth],
            );
            let third = |i: usize| 2.0 * q1[i] / 3.0;
            [
                [0.0, 0.0],
                [third(0), third(1)],
                [third(0) + q2[0] / 3.0, third(1) + q2[1] / 3.0],
                q2,
            ]
            .iter()
            .map(|p| [CORNER[0] + p[0], CORNER[1] + p[1]])
            .collect()
        };
        let (left, right) = (curve(1.0), curve(-1.0));
        let (foot, top) = (left[3][1], 0.7);
        let contour = vec![
            left.iter().rev().copied().collect(),
            right.clone(),
            vec![right[3], [right[3][0], top]],
            vec![[right[3][0], top], [left[3][0], top]],
            vec![[left[3][0], top], left[3]],
        ];
        let outline = laid_out(contour);
        assert!(outline.unmerged.is_some(), "{case}: left as it was");
        assert_eq!(outline.contours.len(), 1, "{case}");
        assert_eq!(outline.contours[0].parts.len(), 5, "{case}");
        let regions = regions_and_layout(&outline.region_curves()).0;
        assert_eq!(regions.len(), 1, "{case}: {regions:?}");
        // The paper between the curves from the crossing to the feet.
        let to = |t: f64| {
            2.0 * depth * (t.powi(4) / 4.0 - tau * t.powi(3) / 3.0)
                - rise * (t.powi(3) / 3.0 - tau * t * t / 2.0)
        };
        let paper = 2.0 * HALF * (to(1.0) - to(tau));
        let filled = (right[3][0] - left[3][0]) * (top - foot) - paper;
        let area = regions[0].area.abs();
        assert!(
            (area - filled * HEIGHT * HEIGHT).abs() < 1e-8,
            "{case}: {area} mm2"
        );
    }
}

#[test]
fn a_corner_whose_curves_meet_once_stays_as_the_font_draws_it() {
    // Tangent to each other at the corner, and apart from it on.
    for second in [0.0, -1e-3] {
        for notch in [true, false] {
            let outline = laid_out(glyph(notch, second));
            assert_eq!(outline.unmerged, None, "notch {notch}, {second}");
        }
    }
}
