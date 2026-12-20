// SPDX-License-Identifier: MIT
//! An SVG drawing's box (`SvgDrawing::frame`) and its preview lines
//! (`preview_lines`), which Insert SVG's corner handles drag (mitcad#5709,
//! GitHub mitcad/Mitcad#1784): the box at a scale and a place is the box at
//! scale 1 at the origin scaled and moved, so that a corner dragged along
//! the diagonal and a typed Scale and Lower left agree; the preview lines
//! follow the drawing the same way.

use super::svg::{SvgDrawing, SvgOptions, preview_lines, read};

/// The test drawing of `core/model/data/svg/logo.svg`: 100 x 60 mm, a
/// viewBox unit 0.5 mm, a ring, a disc with a hole, a stroked line, a text.
const LOGO: &str = include_str!("../../model/data/svg/logo.svg");

fn logo(scale: f64, at: [f64; 2]) -> SvgDrawing {
    read(
        LOGO,
        &SvgOptions {
            scale,
            at,
            stroke_outline: false,
        },
    )
    .expect("the logo reads")
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
}

#[test]
fn the_box_is_the_viewport_at_the_place() {
    let drawing = logo(1.0, [0.0, 0.0]);
    assert_eq!(drawing.frame, [[0.0, 0.0], [100.0, 60.0]]);
    // At 0.5: 50 x 30 mm, its lower left where it is put.
    let half = logo(0.5, [10.0, -20.0]);
    assert!(near(half.frame[0], [10.0, -20.0]), "{:?}", half.frame);
    assert!(near(half.frame[1], [60.0, 10.0]), "{:?}", half.frame);
    assert!(near(half.size, [50.0, 30.0]), "{:?}", half.size);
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
            stroke_outline: false,
        },
    )
    .expect("reads");
    // x as drawn (times 2, moved by 1), y from the lower left at 2.
    assert!(near(drawing.frame[0], [11.0, 2.0]), "{:?}", drawing.frame);
    assert!(near(drawing.frame[1], [51.0, 62.0]), "{:?}", drawing.frame);
}
