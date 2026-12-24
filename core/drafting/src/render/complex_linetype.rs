// SPDX-License-Identifier: MIT
//! A complex line type's shapes and texts as the renderer draws them
//! (mitcad#4903): each element's strokes are made once for an entity's
//! dash scale, from the shape file's shape ([`ShapeFont::shape_outline`])
//! or the text in its text style's fonts ([`outline_text`]), and placed
//! where its pattern entry starts along the line.
//!
//! - A shape: its shape file's shape (the file the `STYLE` entry names,
//!   found in the font folders, [`FontLibrary::resolve`]) at the
//!   element's size times the dash scale; a shape file that is not found
//!   draws nothing (it has no stand-in).
//! - A text: in its text style's fonts ([`FontLibrary::style_fonts`]; an
//!   outline font, or none, by MitCad's own), its height the element's
//!   scale (times the style's own height when it has one) times the dash
//!   scale, with the style's width factor, slant and mirroring.
//! - Moved by its offset along and across the line, turned by its
//!   rotation from the line's direction, or from the X axis when the
//!   rotation is absolute.

use mitcad_geom2d::geometry::P2;

use crate::shx::{
    BigEncoding, FontLibrary, FontRole, ShapeFont, StyleFonts, TextShape, outline_text,
};
use crate::tables::{Linetype, LinetypeElement, LinetypeMark, Tables};

/// An element's strokes, ready to be placed along a line.
#[derive(Clone)]
pub(super) struct Mark {
    /// The pattern entry it is drawn at the start of.
    pub(super) dash: usize,
    /// In its own frame (x along its baseline), scaled, not yet turned.
    strokes: Vec<Vec<P2>>,
    /// Along and across the line, scaled.
    offset: P2,
    rotation: f64,
    absolute: bool,
}

impl Mark {
    /// The strokes placed at `at` on a line running in the direction
    /// `dir` (a unit vector).
    pub(super) fn placed(&self, at: P2, dir: P2) -> Vec<Vec<P2>> {
        let along = |v: P2| [v[0] * dir[0] - v[1] * dir[1], v[0] * dir[1] + v[1] * dir[0]];
        let (sin, cos) = self.rotation.sin_cos();
        let turned = |p: P2| [p[0] * cos - p[1] * sin, p[0] * sin + p[1] * cos];
        let shift = along(self.offset);
        let origin = [at[0] + shift[0], at[1] + shift[1]];
        self.strokes
            .iter()
            .map(|stroke| {
                stroke
                    .iter()
                    .map(|p| {
                        let q = turned(*p);
                        let q = if self.absolute { q } else { along(q) };
                        [origin[0] + q[0], origin[1] + q[1]]
                    })
                    .collect()
            })
            .collect()
    }
}

/// A line type's elements for a dash scale (the pattern's lengths times
/// `scale`); empty for a simple line type.
pub(super) fn marks(linetype: &Linetype, tables: &Tables, scale: f64) -> Vec<Mark> {
    linetype
        .elements
        .iter()
        .filter(|e| e.dash < linetype.pattern.len())
        .filter_map(|e| {
            let strokes = match &e.mark {
                LinetypeMark::Shape { code } => shape_strokes(e, *code, scale)?,
                LinetypeMark::Text { text } => text_strokes(e, text, tables, scale),
            };
            if strokes.is_empty() {
                return None;
            }
            Some(Mark {
                dash: e.dash,
                strokes,
                offset: [e.offset[0] * scale, e.offset[1] * scale],
                rotation: e.rotation,
                absolute: e.absolute,
            })
        })
        .collect()
}

/// A shape's strokes from its shape file; None when the file is not
/// found or has no such shape.
fn shape_strokes(e: &LinetypeElement, code: u32, scale: f64) -> Option<Vec<Vec<P2>>> {
    let font = FontLibrary::shared()
        .resolve(&e.font, FontRole::Shapes)?
        .font?;
    shape_of(&font, code, e.scale * scale)
}

fn shape_of(font: &ShapeFont, code: u32, size: f64) -> Option<Vec<Vec<P2>>> {
    if !(size.is_finite() && size > 0.0) {
        return None;
    }
    font.shape_outline(code, size, 0.0, [0.0, 0.0])
}

/// A text's strokes in its text style's fonts.
fn text_strokes(e: &LinetypeElement, text: &str, tables: &Tables, scale: f64) -> Vec<Vec<P2>> {
    let style = tables.text_styles.get(e.style);
    let (font, big_font) = match style {
        Some(s) => (s.font.as_str(), s.big_font.as_str()),
        None => (e.font.as_str(), ""),
    };
    let own_height = style.map_or(0.0, |s| s.height);
    let size = if own_height > 0.0 {
        own_height * e.scale
    } else {
        e.scale
    };
    let height = size * scale;
    if !(height.is_finite() && height > 0.0) {
        return Vec::new();
    }
    let fonts = FontLibrary::shared()
        .style_fonts(font, big_font, None)
        .unwrap_or_else(|| StyleFonts {
            main: FontLibrary::builtin(),
            big: None,
            encoding: BigEncoding::ShiftJis,
        });
    let mut shape = TextShape::new(height);
    if let Some(s) = style {
        if s.width_factor > 0.0 {
            shape.width_factor = s.width_factor;
        }
        shape.oblique = s.oblique;
        shape.backward = s.flags & 2 != 0;
        shape.upside_down = s.flags & 4 != 0;
    }
    outline_text(&fonts, text, &shape).strokes
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_PI_2;

    use super::Mark;

    fn near(a: [f64; 2], b: [f64; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
    }

    /// A stroke from (0, 0) to (1, 0) in the element's frame, 2 along and
    /// 1 across the line, turned 90°.
    fn mark(absolute: bool) -> Mark {
        Mark {
            dash: 0,
            strokes: vec![vec![[0.0, 0.0], [1.0, 0.0]]],
            offset: [2.0, 1.0],
            rotation: FRAC_PI_2,
            absolute,
        }
    }

    /// Relative to the line: the offset and the turn both go with it; on
    /// a line running up (+y) the stroke points back along -x. Absolute:
    /// the offset still goes with the line, the turn is from the X axis.
    #[test]
    fn marks_go_along_and_across_the_line() {
        let up = [0.0, 1.0];
        let placed = mark(false).placed([10.0, 0.0], up);
        assert!(near(placed[0][0], [9.0, 2.0]), "{placed:?}");
        assert!(near(placed[0][1], [8.0, 2.0]), "{placed:?}");
        let placed = mark(true).placed([10.0, 0.0], up);
        assert!(near(placed[0][0], [9.0, 2.0]), "{placed:?}");
        assert!(near(placed[0][1], [9.0, 3.0]), "{placed:?}");
        // Along +x, relative: the stroke stands up from the offset point.
        let placed = mark(false).placed([0.0, 0.0], [1.0, 0.0]);
        assert!(near(placed[0][0], [2.0, 1.0]), "{placed:?}");
        assert!(near(placed[0][1], [2.0, 2.0]), "{placed:?}");
    }
}
