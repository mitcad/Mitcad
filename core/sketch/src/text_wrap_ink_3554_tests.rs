// SPDX-License-Identifier: MIT
//! A text in a frame whose lines align by their outlines (`cap_height`
//! without `pen_align`, the `.f3d` import) as a `.f3d` file lays it out
//! (mitcad#3554):
//!
//! - it wraps by its outlines, a line kept whole while they overrun the
//!   frame by at most a twentieth of the em (the file keeps "8 mm",
//!   outlines 6.69 mm wide, on one line in a box 6.65 mm wide);
//! - its lines align with each other by their advances, and the block by
//!   the outlines of the lines that fit the frame: a line the wrap kept
//!   although it overruns the frame does not move it.
//!
//! Aligned by their pens (`pen_align`), lines wrap by their advances and
//! each aligns by them, as before.

use std::collections::BTreeMap;

use crate::geometry::{Curve2, P2};
use crate::kernel::{FontGlyphs, Glyph};
use crate::text;
use crate::topo::CurveId;
use crate::{EntityUid, SketchText};

/// A box glyph 1 em high from `left` to `right` (em).
fn square(left: f64, right: f64) -> Vec<Vec<[f64; 2]>> {
    vec![
        vec![[left, 0.0], [right, 0.0]],
        vec![[right, 0.0], [right, 1.0]],
        vec![[right, 1.0], [left, 1.0]],
        vec![[left, 1.0], [left, 0.0]],
    ]
}

/// Glyphs with an advance of 0.6 em: a box from 0.1 to 0.5 em for a B
/// (as much room on its left as on its right), from 0.1 to 0.4 em for
/// every other character (more room on its right) but the space and the
/// line break, which have no outline; capitals 1 em high.
fn glyphs(text: &str) -> FontGlyphs {
    FontGlyphs {
        family: "Box".into(),
        fallback: false,
        ascender: 1.25,
        descender: -0.25,
        cap_height: 1.0,
        line_spacing: 1.5,
        glyphs: text
            .chars()
            .map(|c| Glyph {
                advance: 0.6,
                contours: match c {
                    ' ' | '\n' => Vec::new(),
                    'B' => vec![square(0.1, 0.5)],
                    _ => vec![square(0.1, 0.4)],
                },
            })
            .collect(),
    }
}

/// The frame's corners: p1 at the origin, p2 along x at `width`, p3 along
/// y 20 mm up.
fn frame(width: f64) -> BTreeMap<EntityUid, P2> {
    BTreeMap::from([
        (EntityUid(1), [0.0, 0.0]),
        (EntityUid(2), [width, 0.0]),
        (EntityUid(3), [0.0, 20.0]),
    ])
}

/// `content` 2 mm high (the em: the capitals are 1 em high) in a frame,
/// wrapped, its height the capitals', aligned as `align`.
fn framed(content: &str, align: &str, pen_align: bool) -> SketchText {
    serde_json::from_value(serde_json::json!({
        "id": "t1", "text": content, "at": [0.0, 0.0], "height": 2.0,
        "frame": ["p1", "p2", "p3"], "align": align, "valign": "top", "wrap": true,
        "cap_height": true, "pen_align": pen_align
    }))
    .unwrap()
}

fn lines(text: &SketchText, width: f64) -> usize {
    text::layout(text, &glyphs(&text.text), &frame(width), &BTreeMap::new())
        .unwrap()
        .lines
}

/// The lowest x of each character's outline, by the character's index.
fn lows(text: &SketchText, width: f64) -> BTreeMap<u32, f64> {
    let outline = text::layout(text, &glyphs(&text.text), &frame(width), &BTreeMap::new()).unwrap();
    let mut out = BTreeMap::new();
    for c in &outline.contours {
        let CurveId::Glyph { glyph, .. } = c.id else {
            panic!("{:?}", c.id);
        };
        let low = c
            .parts
            .iter()
            .map(|p| match p {
                Curve2::Line { a, .. } => a[0],
                other => panic!("{other:?}"),
            })
            .fold(f64::INFINITY, f64::min);
        out.insert(glyph, low);
    }
    out
}

#[test]
fn a_line_whose_outlines_overrun_the_frame_a_little_stays_whole() {
    // "AA AA": five advances of 1.2 mm make 6 mm; the outlines run from
    // 0.2 mm to 5.6 mm, 5.4 mm wide. A twentieth of the 2 mm em is 0.1 mm.
    let text = framed("AA AA", "center", false);
    assert_eq!(lines(&text, 5.4), 1);
    assert_eq!(lines(&text, 5.35), 1);
    // A frame narrower by more still wraps the words.
    assert_eq!(lines(&text, 5.25), 2);
}

#[test]
fn a_text_aligned_by_its_pens_wraps_by_its_advances() {
    let text = framed("AA AA", "center", true);
    assert_eq!(lines(&text, 5.4), 2);
    assert_eq!(lines(&text, 6.0), 1);
}

#[test]
fn lines_centre_on_each_other_by_their_advances_and_the_block_by_its_outlines() {
    // "AAA" (outlines 0.2 to 3.2 mm from its pen, 3.6 mm of advances) over
    // "B" (0.2 to 1.0, 1.2) in a frame 10 mm wide: the pens centre on one
    // point, the block's outlines (-1.6 to 1.4 about it) centre in the
    // frame, so the point is at 5.1 mm.
    let found = lows(&framed("AAA\nB", "center", false), 10.0);
    assert!((found[&0] - 3.5).abs() < 1e-9, "{found:?}");
    // The B: its pen at 4.5, its outline from 4.7 (centred by its own
    // outline it would start at 4.6).
    assert!((found[&4] - 4.7).abs() < 1e-9, "{found:?}");
    // Left-aligned: the pens start at one point, the block's outlines at
    // the frame's left side.
    let found = lows(&framed("AAA\nB", "left", false), 10.0);
    assert!(
        found[&0].abs() < 1e-9 && found[&4].abs() < 1e-9,
        "{found:?}"
    );
}

#[test]
fn a_line_that_overruns_the_frame_does_not_move_the_block() {
    // Nine letters, outlines 10.2 mm wide, in a frame 10.15 mm wide (kept
    // on one line: one word), over a B. Only the B counts for the block:
    // its outline (0.8 mm) centres in the frame, from 4.675 mm, its pen at
    // 4.475; the long line's pens centre on the same point (5.075), from
    // -0.325, its outline from -0.125 (centred by its own outline it would
    // start at -0.025).
    let found = lows(&framed("AAAAAAAAA\nB", "center", false), 10.15);
    assert!((found[&10] - 4.675).abs() < 1e-9, "{found:?}");
    assert!((found[&0] + 0.125).abs() < 1e-9, "{found:?}");
}
