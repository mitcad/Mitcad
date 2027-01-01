// SPDX-License-Identifier: MIT
//! An SVG drawing's box (`SvgDrawing::frame`) and its preview lines
//! (`preview_lines`), which Insert SVG's corner handles drag (mitcad#5709,
//! GitHub mitcad/Mitcad#1784): the box at a scale and a place is the box at
//! scale 1 at the origin scaled and moved, so that a corner dragged along
//! the diagonal and a typed Scale and Lower left agree; the preview lines
//! follow the drawing the same way, flipped and turned too (mitcad#8204).

use std::collections::BTreeMap;
use std::f64::consts::FRAC_PI_2;

use super::def::SketchDef;
use super::edit::SketchEdit;
use super::ids::FeatureUid;
use super::kernel::{FontGlyphs, Glyph};
use super::parameters::Parameters;
use super::svg::{SvgDrawing, SvgOptions, insert, preview_lines, read};
use super::text::glyph_frames;

/// The test drawing of `core/model/data/svg/logo.svg`: 100 x 60 mm, a
/// viewBox unit 0.5 mm, a ring, a disc with a hole, a stroked line, a text.
const LOGO: &str = include_str!("../../model/data/svg/logo.svg");

fn logo(scale: f64, at: [f64; 2]) -> SvgDrawing {
    read(
        LOGO,
        &SvgOptions {
            scale,
            at,
            ..SvgOptions::default()
        },
    )
    .expect("the logo reads")
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
}

#[test]
fn the_preview_scales_and_moves_with_the_box() {
    let (unit, all) = preview_lines(&logo(1.0, [0.0, 0.0]), 100_000);
    assert!(all);
    // Four subpaths of the ring and the disc, the line, the text's box.
    assert_eq!(unit.len(), 6, "{unit:?}");
    let (half, _) = preview_lines(&logo(0.5, [10.0, -20.0]), 100_000);
    assert_eq!(unit.len(), half.len());
    for (a, b) in unit.iter().zip(&half) {
        assert_eq!(a.len(), b.len());
        for (p, q) in a.iter().zip(b) {
            assert!(
                near([10.0 + 0.5 * p[0], -20.0 + 0.5 * p[1]], *q),
                "{p:?} {q:?}"
            );
        }
    }
    // Every point inside the box (the text's box about, inside too here).
    let drawing = logo(1.0, [0.0, 0.0]);
    let [lo, hi] = drawing.frame;
    for p in unit.iter().flatten() {
        assert!(p[0] >= lo[0] - 1e-9 && p[0] <= hi[0] + 1e-9, "{p:?}");
        assert!(p[1] >= lo[1] - 1e-9 && p[1] <= hi[1] + 1e-9, "{p:?}");
    }
    // Closed subpaths end where they start.
    let ring = &unit[0];
    assert!(near(ring[0], ring[ring.len() - 1]), "{ring:?}");
}

#[test]
fn the_preview_stops_at_its_budget() {
    let drawing = logo(1.0, [0.0, 0.0]);
    let (lines, all) = preview_lines(&drawing, 10);
    assert!(!all);
    assert!(lines.iter().map(Vec::len).sum::<usize>() <= 10);
}

#[test]
fn a_drawing_without_a_viewport_has_its_contents_box() {
    let text = r#"<svg xmlns="http://www.w3.org/2000/svg"><path d="M5 10 H25 V40 H5 Z"/></svg>"#;
    let drawing = read(
        text,
        &SvgOptions {
            scale: 2.0,
            at: [1.0, 2.0],
            ..SvgOptions::default()
        },
    )
    .expect("reads");
    // x as drawn (times 2, moved by 1), y from the lower left at 2.
    assert!(near(drawing.frame[0], [11.0, 2.0]), "{:?}", drawing.frame);
    assert!(near(drawing.frame[1], [51.0, 62.0]), "{:?}", drawing.frame);
    assert!(near(drawing.size, [40.0, 60.0]), "{:?}", drawing.size);
}

/// Two pointed shapes, no two sides alike: lines and a Bézier curve; an arc
/// of a turned ellipse, stroked 2 mm wide; a whole turned ellipse; a turned
/// text that starts at its anchor. 80 x 40 mm.
const ASYMMETRIC: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="80mm" height="40mm" viewBox="0 0 80 40">
<path d="M5 35 L30 35 C40 30 20 10 5 20 Z"/>
<path d="M50 10 A12 6 30 0 1 70 20 L50 30 Z" stroke="black" stroke-width="2"/>
<ellipse cx="65" cy="32" rx="8" ry="3" transform="rotate(15 65 32)"/>
<text x="10" y="12" font-size="6" transform="rotate(-20 10 12)">AB</text></svg>"#;

/// The glyph frames of the drawing's text in a sketch it is inserted into,
/// its two letters of different widths.
fn letters(drawing: &SvgDrawing) -> Vec<[f64; 6]> {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    insert(&mut edit, drawing, true).expect("inserts");
    let glyph = |advance: f64| Glyph {
        advance,
        contours: Vec::new(),
    };
    let glyphs = FontGlyphs {
        family: "Box".into(),
        fallback: false,
        ascender: 0.9,
        descender: -0.2,
        cap_height: 0.7,
        line_spacing: 1.2,
        glyphs: vec![glyph(0.6), glyph(0.9)],
    };
    let none = (BTreeMap::new(), BTreeMap::new());
    glyph_frames(&edit.def.texts[0], &glyphs, &none.0, &none.1)
        .expect("laid out")
        .into_iter()
        .map(|(_, frame)| frame)
        .collect()
}

/// Flipped, then turned about the lower left corner, which stays at `at`
/// (mitcad#8204): every curve, the fills and the bands, and the letters of
/// the text go where the panel draws the drawing, `at + scale R F q`.
#[test]
fn flips_and_a_turn_keep_the_lower_left_corner_and_carry_everything() {
    let plain = read(ASYMMETRIC, &SvgOptions::default()).expect("reads");
    let (scale, at) = (0.5, [12.0, -7.0]);
    for (angle, flip_x, flip_y) in [
        (FRAC_PI_2, false, false),
        (0.7, false, false),
        (0.0, true, false),
        (0.0, false, true),
        (FRAC_PI_2, true, false),
        (0.7, false, true),
        (-2.6, true, true),
    ] {
        let what = format!("angle {angle}, flips {flip_x} {flip_y}");
        let options = SvgOptions {
            scale,
            at,
            angle,
            flip_x,
            flip_y,
            stroke_outline: true,
        };
        let placed = read(ASYMMETRIC, &options).expect("reads");
        let go = |q: [f64; 2]| {
            let u = if flip_x { -q[0] } else { q[0] };
            let v = if flip_y { -q[1] } else { q[1] };
            let (s, c) = angle.sin_cos();
            [
                at[0] + scale * (c * u - s * v),
                at[1] + scale * (s * u + c * v),
            ]
        };
        let shapes = |drawing: &SvgDrawing| {
            let mut drawing = drawing.clone();
            drawing.texts.clear();
            preview_lines(&drawing, 100_000).0
        };
        let (before, after) = (shapes(&plain), shapes(&placed));
        assert_eq!((before.len(), after.len()), (3, 3), "{what}");
        for (p, q) in before.iter().flatten().zip(after.iter().flatten()) {
            assert!(near(go(*p), *q), "{what}: {p:?} {q:?}");
        }
        for (a, b) in plain.shapes.iter().zip(&placed.shapes) {
            assert_eq!(a.stroke.map(|w| w * scale), b.stroke, "{what}");
            for i in 0..40 {
                for j in 0..20 {
                    let p = [2.0 * f64::from(i) + 0.37, 2.0 * f64::from(j) + 0.71];
                    assert_eq!(a.covers(p, true), b.covers(go(p), true), "{what}: {p:?}");
                }
            }
        }
        let (before, after) = (letters(&plain), letters(&placed));
        assert_eq!((before.len(), after.len()), (2, 2), "{what}");
        for (m, n) in before.iter().zip(&after) {
            // The glyph's origin and a step along each of its axes.
            for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)] {
                let on = |f: &[f64; 6]| [f[0] * x + f[1] * y + f[2], f[3] * x + f[4] * y + f[5]];
                assert!(near(go(on(m)), on(n)), "{what}: {m:?} {n:?}");
            }
        }
    }
}
