// SPDX-License-Identifier: MIT
//! Edge break symbols on a drawing's views (ISO 13715, mitcad#3793): an
//! edge break symbol annotation ([`EdgeBreak`]) laid out on the sheet.
//!
//! As ISO 13715's basic indication (its Figure 9) draws it: the leader's
//! arrow on the edge or the corner, its line to the reference line, and on
//! the reference line the symbol: a short line just above it with an
//! upright line from its left end, so the corner opens to the upper right
//! whichever way the line runs. The type of the edge and its size stand in that corner (the
//! standard's area a1): the sign alone, one limit after its sign, or the
//! upper limit over the lower, each with its sign ([`EdgeBreak::texts`]).
//! The symbol reads from the bottom of the sheet whichever side of the
//! arrow it is on; the reference line runs away from the arrow.
//!
//! The drawing's standard does not change it: choosing the symbol puts
//! ISO 13715's notation on the sheet. Every part is a thin line, a filled
//! arrowhead or a text of the sheet ([`Item`](super::sheet::Item)), so the
//! PDF, SVG, DXF and DWG writers carry the symbol as drawn.

use mitcad_vec3::vec2::{norm as len2, sub as sub2};

use super::DecimalSeparator;
use super::P2;
use super::annotate::{EdgeBreak, unit2};
use super::compose::arrow;
use super::sheet::{Anchor, Group, Pen, text_width};

/// Where an edge break symbol's reference line starts from its arrow
/// (paper mm) when not moved.
pub const EDGE_BREAK_SHIFT: P2 = [10.0, 8.0];
/// How far the reference line runs on beyond the symbol at the leader's
/// end, per letter height.
pub const LEAD: f64 = 0.5;
/// How far above the reference line the symbol's own line runs (the
/// double line of the basic indication), per letter height.
pub const DOUBLE: f64 = 0.3;
/// Between the symbol's upright line and its texts, and after the texts,
/// per letter height.
pub const TEXT_GAP: f64 = 0.4;
/// The symbol's upright line, per letter height: with one text, and with
/// the upper and the lower limit.
pub const UPRIGHT: f64 = 2.0;
pub const UPRIGHT_PAIR: f64 = 3.3;
/// The texts' baselines above the symbol's line, per letter height: one
/// text's, and the lower limit's (the upper's a line pitch above it).
const BASELINE: f64 = 0.5;
const BASELINE_PAIR: f64 = 0.4;
const PITCH: f64 = 1.5;

/// An edge break symbol: the arrow at `tip` (sheet) on the edge or corner,
/// its line to `knee`, where the reference line starts and runs away from
/// the arrow (right when `knee` is not left of `tip`, else left);
/// the symbol on it and its texts `h` high in the symbol's corner, their
/// limits written with the drawing's decimal separator (mitcad#4149).
pub fn edge_break_symbol(
    g: &mut Group,
    tip: P2,
    knee: P2,
    edge: &EdgeBreak,
    separator: DecimalSeparator,
    h: f64,
) {
    if len2(sub2(knee, tip)) > 1e-6 {
        g.line(Pen::Thin, tip, knee);
        arrow(g, tip, unit2(sub2(tip, knee)));
    }
    let texts: Vec<String> = edge.texts().iter().map(|t| separator.write(t)).collect();
    let widest = texts.iter().map(|t| text_width(t, h)).fold(0.0, f64::max);
    let width = (2.0 * TEXT_GAP * h + widest).max(1.5 * h);
    let lead = LEAD * h;
    let [kx, ky] = knee;
    // The symbol's upright line on the left of its corner either way; the
    // reference line runs on beyond it at the leader's end.
    let (from, to, upright_x, symbol_to) = if knee[0] >= tip[0] {
        (kx, kx + lead + width, kx + lead, kx + lead + width)
    } else {
        (kx - lead - width, kx, kx - lead - width, kx - lead)
    };
    g.line(Pen::Thin, [from, ky], [to, ky]);
    let base = ky + DOUBLE * h;
    g.line(Pen::Thin, [upright_x, base], [symbol_to, base]);
    let pair = texts.len() > 1;
    let top = base + if pair { UPRIGHT_PAIR } else { UPRIGHT } * h;
    g.line(Pen::Thin, [upright_x, base], [upright_x, top]);
    let x = upright_x + TEXT_GAP * h;
    let lowest = base + if pair { BASELINE_PAIR } else { BASELINE } * h;
    // Top to bottom: the upper limit a pitch above the lower.
    let count = texts.len();
    for (i, text) in texts.iter().enumerate() {
        let above = (count - 1 - i) as f64 * PITCH * h;
        g.text([x, lowest + above], h, 0.0, Anchor::Start, text.as_str());
    }
}

#[cfg(test)]
#[path = "edge_break_tests.rs"]
mod tests;
