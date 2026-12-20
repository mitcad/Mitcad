// SPDX-License-Identifier: MIT
//! The layout of drafting texts (mitcad#4744): where a single-line text's
//! and a multiline text's letters go, as runs on baselines, and the box
//! they take. A text is laid out in its own frame (x along its baseline
//! from its anchor, y up), then placed by its anchor and rotation.
//!
//! The rules are the sheets' notes' (`lay_out_note` of
//! `mitcad-model-drawing`): the font's own widths ([`super::fonts`]),
//! the capitals' height as the text's height and lines a pitch apart; a
//! multiline text's pitch is DXF's 5/3 of its height times its line
//! spacing, its paragraphs wrapped at its width.

use mitcad_geom2d::geometry::P2;

use crate::entity::{MText, Text};
use crate::outline::turned_box;

use super::codes::{Format, parse_line};
use super::fonts::FontMetrics;

/// A multiline text's line pitch over its height (at line spacing 1).
pub const LINE_PITCH: f64 = 5.0 / 3.0;

/// How far a font's letters reach under the baseline, over the height of
/// its capitals (Helvetica's descender, 0.207 em over its cap height).
pub const DESCENT: f64 = 0.29;

/// What a text's style gives its letters besides the font: the width
/// factor and the oblique angle (radians) a multiline text takes from its
/// style, a single-line text from its own fields.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub width_factor: f64,
    pub oblique: f64,
}

impl Default for Look {
    fn default() -> Look {
        Look {
            width_factor: 1.0,
            oblique: 0.0,
        }
    }
}

/// One run of letters on a baseline, in the text's frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// The start of its baseline.
    pub at: P2,
    /// The height of its capitals.
    pub height: f64,
    /// Its width.
    pub width: f64,
    /// Its width factor (as laid out: a fitted text's own).
    pub width_factor: f64,
    /// Its letters' slant, radians.
    pub oblique: f64,
    pub text: String,
    /// What its formatting codes set.
    pub format: Format,
}

/// A laid-out text: its runs and box in its own frame, and where that
/// frame lies.
#[derive(Clone, Debug, PartialEq)]
pub struct Laid {
    /// The frame's origin: the text's anchor.
    pub origin: P2,
    /// The frame's x axis' direction, radians.
    pub rotation: f64,
    /// Mirrored along its baseline (a backwards text, flag 2).
    pub backwards: bool,
    /// Mirrored across its baseline (an upside down text, flag 4).
    pub upside_down: bool,
    pub runs: Vec<Run>,
    /// Lines drawn with the letters, in the frame: stacks' bars and
    /// slashes (mitcad#5222).
    pub bars: Vec<[P2; 2]>,
    /// A multiline text's columns' first lines: each one's paragraph and
    /// whether the line starts it (mitcad#5222); empty for a single-line
    /// text.
    pub column_starts: Vec<(usize, bool)>,
    /// The box's lower left corner and size, in the frame (before the
    /// mirroring).
    pub min: P2,
    pub size: [f64; 2],
}

impl Laid {
    /// A point of the frame (before the mirroring) in the drawing.
    pub fn place(&self, local: P2) -> P2 {
        let x = if self.backwards { -local[0] } else { local[0] };
        let y = if self.upside_down {
            -local[1]
        } else {
            local[1]
        };
        let (s, c) = self.rotation.sin_cos();
        [
            self.origin[0] + x * c - y * s,
            self.origin[1] + x * s + y * c,
        ]
    }

    /// The box grown by `border` on each side, its corners in the drawing
    /// (a multiline text's background mask, mitcad#5222).
    pub fn grown_corners(&self, border: f64) -> [P2; 4] {
        let border = if border.is_finite() {
            border.max(0.0)
        } else {
            0.0
        };
        let (x0, y0) = (self.min[0] - border, self.min[1] - border);
        let (x1, y1) = (
            self.min[0] + self.size[0] + border,
            self.min[1] + self.size[1] + border,
        );
        [
            self.place([x0, y0]),
            self.place([x1, y0]),
            self.place([x1, y1]),
            self.place([x0, y1]),
        ]
    }

    /// The box's corners in the drawing, counter-clockwise from the lower
    /// left one of an unmirrored text.
    pub fn corners(&self) -> Vec<P2> {
        let (x0, y0) = (self.min[0], self.min[1]);
        let (x1, y1) = (x0 + self.size[0], y0 + self.size[1]);
        if !self.backwards && !self.upside_down {
            return turned_box(
                self.origin,
                self.min,
                self.size[0],
                self.size[1],
                self.rotation,
            );
        }
        vec![
            self.place([x0, y0]),
            self.place([x1, y0]),
            self.place([x1, y1]),
            self.place([x0, y1]),
        ]
    }
}

/// How wide letters are in a font at this height and width factor.
pub fn measure(text: &str, font: &dyn FontMetrics, height: f64, width_factor: f64) -> f64 {
    text.chars().map(|c| font.advance(c)).sum::<f64>() * height * width_factor.abs()
}

/// A single-line text laid out by its alignment (DXF 72 and 73): left,
/// centered, right, aligned (its height scaled to fit between its two
/// points), middle or fit (its width factor stretched to them); baseline,
/// bottom, middle or top. None when it has no letters or no height.
pub fn lay_out_text(t: &Text, font: &dyn FontMetrics) -> Option<Laid> {
    let spans = parse_line(&t.text);
    let plain: String = spans.iter().map(|s| s.text.as_str()).collect();
    if plain.trim().is_empty() || !(t.height.is_finite() && t.height > 0.0) {
        return None;
    }
    let mut h = t.height;
    let mut factor = if t.width_factor.is_finite() && t.width_factor != 0.0 {
        t.width_factor.abs()
    } else {
        1.0
    };
    let natural = measure(&plain, font, h, factor);
    let mut rotation = t.rotation;
    let mut origin = t.at;
    let mut x = 0.0;
    let mut width = natural;
    let second = t.align_at.filter(|b| *b != t.at);
    match (t.halign, second) {
        // Aligned: the text's height scales with its width between the
        // two points; fit: only its width does.
        (3 | 5, Some(b)) if natural > 0.0 => {
            let span = (b[0] - t.at[0]).hypot(b[1] - t.at[1]);
            rotation = (b[1] - t.at[1]).atan2(b[0] - t.at[0]);
            if t.halign == 3 {
                h *= span / natural;
            } else {
                factor *= span / natural;
            }
            width = span;
        }
        (1 | 4, b) => {
            origin = b.unwrap_or(t.at);
            x = -width / 2.0;
        }
        (2, b) => {
            origin = b.unwrap_or(t.at);
            x = -width;
        }
        (_, Some(b)) if t.valign != 0 => origin = b,
        _ => {}
    }
    let y = match (t.halign, t.valign) {
        (4, _) | (_, 2) => -h / 2.0,
        (_, 3) => -h,
        (_, 1) => h * DESCENT,
        _ => 0.0,
    };
    let mut runs = Vec::new();
    let mut pen = x;
    for span in spans.into_iter().filter(|s| !s.text.is_empty()) {
        let w = measure(&span.text, font, h, factor);
        runs.push(Run {
            at: [pen, y],
            height: h,
            width: w,
            width_factor: factor,
            oblique: t.oblique,
            text: span.text,
            format: span.format,
        });
        pen += w;
    }
    Some(Laid {
        origin,
        rotation,
        backwards: t.flags & 2 != 0,
        upside_down: t.flags & 4 != 0,
        runs,
        bars: Vec::new(),
        column_starts: Vec::new(),
        min: [x, y],
        size: [width, h],
    })
}

/// A multiline text laid out: its paragraphs wrapped at its width (its
/// columns' width when it has columns; none at 0) less their indents,
/// with their tabs, lists, spacing and stacks (`paragraphs`,
/// mitcad#5222), a line pitch of 5/3 of the tallest letters times its line
/// spacing, each line placed across the width by its paragraph's
/// alignment or else by the attachment's column, the lines flowing from
/// column to column; the box placed on the insertion point by the
/// attachment (1 top left to 9 bottom right). None when it has no letters
/// or no height.
pub fn lay_out_mtext(m: &MText, font: &dyn FontMetrics, look: &Look) -> Option<Laid> {
    super::paragraphs::lay_out(m, font, look)
}
