// SPDX-License-Identifier: MIT
//! The renderer's texts, multileaders and tables (mitcad#4744).
//!
//! - A text is drawn as the text layout places it ([`crate::text`]) in
//!   its style's font: a run per line and format, with the style's font,
//!   slant and mirroring, and its underlines, overlines, strike-throughs
//!   and stacks' bars and slashes as lines. A multiline text's background
//!   mask is filled under it, over what was drawn before it (mitcad#5222). A run in a shape font (mitcad#4903) is
//!   drawn here as its strokes ([`crate::shx::outline_text`], lines of
//!   the pen), stretched to the width the layout gave it; the others are
//!   text runs the app paints in their font.
//! - A multiline text's layout is kept between views
//!   ([`crate::text::cache`], mitcad#5321): a view that asks again for it
//!   (a pan past the window it holds) does not lay it out again; and the
//!   runs of a text that lie wholly outside the view's window are left
//!   out of its tile, so that a long text's tile holds what the window
//!   shows of it.
//! - A multileader: its leader lines to the landing, a closed filled
//!   arrowhead at each line's start (an arrow block of its own is drawn as
//!   that arrow too), its dogleg, and its multiline text or its block.
//! - A leader: its lines and its dimension style's arrowhead.
//! - A table: the block a file brought with it (a reference of it at the
//!   table's corner, turned to its direction), else
//!   its cells' borders and texts by its table style's margins, text
//!   heights and alignments.

use std::collections::hash_map::DefaultHasher;
use std::hash::Hash;

use mitcad_geom2d::geometry::P2;

use super::{
    Affine, Inherit, MAX_DEPTH, Pen, PenGroup, Renderer, TileBuilder, color_index, dist, flat,
    own_rgb,
};
use crate::entity::{Leader, MText, Text};
use crate::handle::Handle;
use crate::kinds::{MLeader, MLeaderContent, TableEntity};
use crate::rect::Rect;
use crate::shx::{FontLibrary, StyleFonts, TextShape, fit_width_factor, outline_text};
use crate::styles::TableCellStyle;
use crate::tables::Tables;
use crate::text::cache::laid_mtext;
use crate::text::fonts::shape_metrics;
use crate::text::layout::{Laid, Run, lay_out_text};

/// An arrowhead's half width over its length (the closed filled arrow).
const ARROW_HALF_WIDTH: f64 = 1.0 / 6.0;

/// Where an underline, an overline and a strike-through lie, over the
/// height of the capitals.
const UNDERLINE: f64 = -0.2;
const OVERLINE: f64 = 1.2;
const STRIKE: f64 = 0.5;

/// A table cell's margin when its table has no style.
const CELL_MARGIN: f64 = 1.5;

/// The text, multileader and table styles' part of [`super::style_key`].
pub(super) fn style_key(tables: &Tables, h: &mut DefaultHasher) {
    for s in tables.text_styles.iter() {
        (s.handle, &s.font, &s.big_font, s.flags).hash(h);
        for v in [s.height, s.width_factor, s.oblique] {
            v.to_bits().hash(h);
        }
    }
    for s in tables.mleader_styles.iter() {
        (s.handle, s.arrow, s.text_style).hash(h);
        for v in [s.arrow_size, s.text_height, s.scale] {
            v.to_bits().hash(h);
        }
    }
    for s in tables.table_styles.iter() {
        (s.handle, s.no_title, s.no_header).hash(h);
        for v in [s.horizontal_margin, s.vertical_margin] {
            v.to_bits().hash(h);
        }
        for c in &s.cells {
            (c.text_style, c.alignment).hash(h);
            c.text_height.to_bits().hash(h);
        }
    }
}

/// What a block drawn for an entity (a multileader's, a table's) takes
/// from it.
fn child_of(pen: &Pen, layer: Handle) -> Inherit {
    Inherit {
        color: pen.color,
        weight: pen.weight,
        alpha: pen.alpha,
        linetype: pen.linetype,
        layer: Some(layer),
        locked: pen.faded,
        index: pen.index,
        style: pen.style,
    }
}

/// The map of a block placed at `at`, scaled and turned about its base
/// point.
fn placed(base: P2, at: P2, scale: [f64; 2], rotation: f64) -> Affine {
    let (s, c) = rotation.sin_cos();
    let [sx, sy] = scale;
    let (a, b, cc, d) = (c * sx, s * sx, -s * sy, c * sy);
    Affine {
        a,
        b,
        c: cc,
        d,
        e: at[0] - (a * base[0] + cc * base[1]),
        f: at[1] - (b * base[0] + d * base[1]),
    }
}

/// The closed filled arrowhead with its tip at `tip`, pointing away from
/// `from`, `size` long; None when the two points meet.
pub(crate) fn arrowhead(tip: P2, from: P2, size: f64) -> Option<[P2; 3]> {
    let (dx, dy) = (from[0] - tip[0], from[1] - tip[1]);
    let len = dx.hypot(dy);
    if !(len > 0.0 && size > 0.0 && size.is_finite()) {
        return None;
    }
    let (ux, uy) = (dx / len, dy / len);
    let base = [tip[0] + ux * size, tip[1] + uy * size];
    let w = size * ARROW_HALF_WIDTH;
    Some([
        tip,
        [base[0] - uy * w, base[1] + ux * w],
        [base[0] + uy * w, base[1] - ux * w],
    ])
}

impl Renderer<'_> {
    /// A laid-out text's runs and lines into a group, in `font` (its shape
    /// fonts `shapes` when it is a shape font) where a run sets none of its
    /// own.
    fn laid_into(
        &self,
        laid: &Laid,
        font: &str,
        shapes: Option<&StyleFonts>,
        map: &Affine,
        group: &mut PenGroup,
    ) {
        let along = [laid.rotation.cos(), laid.rotation.sin()];
        let mirror = u8::from(laid.backwards) * 2 + u8::from(laid.upside_down) * 4;
        for run in &laid.runs {
            // Wholly outside the window: not in the tile (mitcad#5321).
            if self.run_outside(laid, run, map) {
                continue;
            }
            let f = &run.format;
            // A run's own font (`\f`) when it is a shape font, else the
            // style's shape fonts unless the run names an outline font.
            let own = f.font.as_deref().map(|name| {
                shape_metrics(FontLibrary::shared(), name, "", self.text_encoding)
                    .map(|m| m.fonts().clone())
            });
            let run_shapes = match &own {
                Some(own) => own.as_ref(),
                None => shapes,
            };
            if let Some(fonts) = run_shapes {
                self.shape_run_into(laid, run, fonts, map, group);
            } else {
                let at = laid.place(run.at);
                let Some(mut shown) = self.run(map, at, along, run.height, run.width, &run.text)
                else {
                    continue;
                };
                shown.font = f.font.clone().unwrap_or_else(|| font.to_string());
                shown.oblique = run.oblique;
                shown.mirror = mirror;
                shown.bold = f.bold;
                shown.italic = f.italic;
                group.texts.push(shown);
            }
            for (on, y) in [
                (f.underline, UNDERLINE),
                (f.overline, OVERLINE),
                (f.strike, STRIKE),
            ] {
                if on {
                    let y = run.at[1] + y * run.height;
                    let a = map.apply(laid.place([run.at[0], y]));
                    let b = map.apply(laid.place([run.at[0] + run.width, y]));
                    group.lines.push(flat(&[a, b]));
                }
            }
        }
        // Stacks' bars and slashes (mitcad#5222).
        for [a, b] in &laid.bars {
            let a = map.apply(laid.place(*a));
            let b = map.apply(laid.place(*b));
            group.lines.push(flat(&[a, b]));
        }
    }

    /// A multiline text with a background mask (mitcad#5222): its box,
    /// grown by the mask's border, filled with the mask's color (a fill of
    /// that pen) or the view's background (a wipeout), in groups after
    /// everything drawn before it, then the text over it; what is drawn
    /// after it goes over both.
    pub(super) fn masked_mtext(&self, m: &MText, map: &Affine, pen: &Pen, out: &mut TileBuilder) {
        let style = self.tables.text_style_in(m.style, self.text_encoding);
        let Some(laid) = laid_mtext(m, &style.metrics, &style.look) else {
            return;
        };
        let mask = m.mask.as_deref().copied().unwrap_or_default();
        let ring: Vec<P2> = laid
            .grown_corners(mask.border(m.height))
            .iter()
            .map(|p| map.apply(*p))
            .collect();
        out.seal();
        let group = match mask.color {
            Some(color) => {
                let fill = Pen {
                    color: own_rgb(color).or(pen.color),
                    index: color_index(color),
                    ..*pen
                };
                self.group_of(&fill, out).fills.push(vec![flat(&ring)]);
                self.group_of(pen, out)
            }
            None => {
                let group = self.group_of(pen, out);
                group.wipeouts.push(flat(&ring));
                group
            }
        };
        self.laid_into(&laid, &style.font, style.shapes.as_ref(), map, group);
        out.seal();
    }

    /// A run in a shape font: its strokes as lines of the pen, its width
    /// factor stretched to the width the layout gave it, slanted, then
    /// placed and mirrored as the text is. Left out when its letters are
    /// smaller than a pixel.
    fn shape_run_into(
        &self,
        laid: &Laid,
        run: &Run,
        fonts: &StyleFonts,
        map: &Affine,
        group: &mut PenGroup,
    ) {
        if run.text.trim().is_empty() || !(run.height.is_finite() && run.height > 0.0) {
            return;
        }
        let bottom = map.apply(laid.place(run.at));
        let top = map.apply(laid.place([run.at[0], run.at[1] + run.height]));
        if dist(bottom, top) < self.pixel {
            return;
        }
        let mut shape = TextShape::new(run.height);
        shape.width_factor = if run.width_factor.is_finite() && run.width_factor != 0.0 {
            run.width_factor.abs()
        } else {
            1.0
        };
        shape.oblique = run.oblique;
        if run.width > 0.0 {
            shape.width_factor = fit_width_factor(fonts, &run.text, &shape, run.width);
        }
        let outline = outline_text(fonts, &run.text, &shape);
        for stroke in &outline.strokes {
            let points: Vec<P2> = stroke
                .iter()
                .map(|p| map.apply(laid.place([run.at[0] + p[0], run.at[1] + p[1]])))
                .collect();
            match points.as_slice() {
                [] => {}
                [dot] => group.dots.extend_from_slice(dot),
                _ => group.lines.push(flat(&points)),
            }
        }
    }

    /// A single-line text, in its style's font.
    pub(super) fn text_into(&self, t: &Text, map: &Affine, group: &mut PenGroup) {
        let style = self.tables.text_style_in(t.style, self.text_encoding);
        if let Some(laid) = lay_out_text(t, &*style.metrics) {
            self.laid_into(&laid, &style.font, style.shapes.as_ref(), map, group);
        }
    }

    /// A multiline text, in its style's font, width factor and slant.
    pub(super) fn mtext_into(&self, m: &MText, map: &Affine, group: &mut PenGroup) {
        let style = self.tables.text_style_in(m.style, self.text_encoding);
        if let Some(laid) = laid_mtext(m, &style.metrics, &style.look) {
            self.laid_into(&laid, &style.font, style.shapes.as_ref(), map, group);
        }
    }

    /// Whether a run of a laid-out text lies wholly outside the view's
    /// window (mitcad#5321): its box, grown by its height and its slant on
    /// each side (letters under the baseline, over the capitals, stacks'
    /// parts and slanted letters), placed as the text is and mapped by
    /// `map`, does not meet the window. A run with no size of its own is
    /// never outside.
    fn run_outside(&self, laid: &Laid, run: &Run, map: &Affine) -> bool {
        let (h, w) = (run.height, run.width);
        if !(h.is_finite() && h > 0.0 && w.is_finite()) {
            return false;
        }
        let slant = if run.oblique.is_finite() {
            run.oblique.tan().abs().min(20.0)
        } else {
            0.0
        };
        let grow = h * (1.0 + slant);
        let (x0, x1) = (run.at[0].min(run.at[0] + w), run.at[0].max(run.at[0] + w));
        let (y0, y1) = (run.at[1], run.at[1] + h);
        let corners = [
            [x0 - grow, y0 - grow],
            [x1 + grow, y0 - grow],
            [x1 + grow, y1 + grow],
            [x0 - grow, y1 + grow],
        ];
        let Some(around) = Rect::of_points(corners.iter().map(|p| map.apply(laid.place(*p))))
        else {
            return false;
        };
        let window = &self.spec.window;
        let finite = [window.min, window.max, around.min, around.max]
            .iter()
            .all(|p| p[0].is_finite() && p[1].is_finite());
        finite && !around.intersects(window)
    }

    /// A leader: its lines and, unless it has none, the arrowhead of its
    /// dimension style's size at its first vertex (a spline leader is
    /// drawn through its vertices too).
    pub(super) fn leader_into(&self, l: &Leader, map: &Affine, group: &mut PenGroup) {
        if l.vertices.len() < 2 {
            return;
        }
        let mapped: Vec<P2> = l.vertices.iter().map(|p| map.apply(*p)).collect();
        group.lines.push(flat(&mapped));
        if !l.arrow {
            return;
        }
        let size = self.tables.dim_styles.get(l.style).map_or(2.5, |s| {
            let scale = if s.scale > 0.0 { s.scale } else { 1.0 };
            s.arrow_size * scale
        });
        if let Some(tip) = arrowhead(l.vertices[0], l.vertices[1], size) {
            let ring: Vec<P2> = tip.iter().map(|p| map.apply(*p)).collect();
            group.fills.push(vec![flat(&ring)]);
        }
    }

    /// A multileader: its block, then its lines, arrowheads, doglegs and
    /// text.
    pub(super) fn mleader(
        &self,
        m: &MLeader,
        map: &Affine,
        pen: &Pen,
        layer: Handle,
        depth: usize,
        out: &mut TileBuilder,
    ) {
        if let MLeaderContent::Block {
            block,
            at,
            scale,
            rotation,
        } = &m.content
            && let Some(def) = self.tables.blocks.get(*block)
            && depth < MAX_DEPTH
        {
            let child = child_of(pen, layer);
            let place = placed(def.base, *at, *scale, *rotation).then(map);
            self.block(def, &place, &child, depth + 1, out);
        }
        let group = self.group_of(pen, out);
        // The context data's sizes are the drawn ones (its scale is in
        // them already).
        let size = m.arrow_size;
        for branch in &m.leaders {
            if m.leader_type != 0 {
                for line in &branch.lines {
                    let mut points = line.clone();
                    if points.last() != Some(&branch.landing) {
                        points.push(branch.landing);
                    }
                    if points.len() < 2 {
                        continue;
                    }
                    let mapped: Vec<P2> = points.iter().map(|p| map.apply(*p)).collect();
                    group.lines.push(flat(&mapped));
                    if let Some(tip) = arrowhead(points[0], points[1], size) {
                        let ring: Vec<P2> = tip.iter().map(|p| map.apply(*p)).collect();
                        group.fills.push(vec![flat(&ring)]);
                    }
                }
            }
            let length = branch.direction[0].hypot(branch.direction[1]);
            if m.dogleg && branch.dogleg_length > 0.0 && length > 0.0 {
                let k = branch.dogleg_length / length;
                let end = [
                    branch.landing[0] + branch.direction[0] * k,
                    branch.landing[1] + branch.direction[1] * k,
                ];
                group
                    .lines
                    .push(flat(&[map.apply(branch.landing), map.apply(end)]));
            }
        }
        if let MLeaderContent::Text {
            text,
            at,
            height,
            style,
            width,
            attachment,
            rotation,
        } = &m.content
        {
            let mtext = MText {
                at: *at,
                height: *height,
                width: *width,
                attachment: *attachment,
                rotation: *rotation,
                style: *style,
                text: text.clone(),
                line_spacing: 1.0,
                ..Default::default()
            };
            self.mtext_into(&mtext, map, group);
        }
    }

    /// A table: the block a file brought, else its cells.
    pub(super) fn table(
        &self,
        t: &TableEntity,
        map: &Affine,
        pen: &Pen,
        layer: Handle,
        depth: usize,
        out: &mut TileBuilder,
    ) {
        if let Some(block) = t.block
            && let Some(def) = self.tables.blocks.get(block)
            && depth < MAX_DEPTH
        {
            // A table is a reference of its block: at its corner, turned
            // to its direction.
            let child = child_of(pen, layer);
            let turn = t.direction[1].atan2(t.direction[0]);
            let place = placed(def.base, t.at, [1.0, 1.0], turn).then(map);
            self.block(def, &place, &child, depth + 1, out);
            return;
        }
        let group = self.group_of(pen, out);
        for cell in table_cells(t, self.tables) {
            let ring: Vec<P2> = cell
                .corners
                .iter()
                .chain(cell.corners.first())
                .map(|p| map.apply(*p))
                .collect();
            group.lines.push(flat(&ring));
            if let Some(mtext) = cell.text {
                self.mtext_into(&mtext, map, group);
            }
        }
    }
}

/// A table cell as drawn: its corners (top left, top right, bottom right,
/// bottom left) and its text as a multiline text.
pub(crate) struct DrawnCell {
    /// Its index in the table's cells, row by row.
    pub index: usize,
    pub corners: [P2; 4],
    pub text: Option<MText>,
}

/// The cell style of a table's row: its title row's, its header row's or
/// its data rows', as its table style has them (data, header, title in
/// DXF's order).
fn row_style(tables: &Tables, t: &TableEntity, row: usize) -> Option<TableCellStyle> {
    let style = tables.table_styles.get(t.style)?;
    let title = usize::from(!style.no_title);
    let kind = if row < title {
        2
    } else if row < title + usize::from(!style.no_header) {
        1
    } else {
        0
    };
    style
        .cells
        .get(kind)
        .or_else(|| style.cells.first())
        .cloned()
}

/// A table's cells as drawn: each cell that is not merged into another,
/// over the columns and rows it spans, its text placed in it by its row's
/// cell style (alignment, height, text style) inside the table style's
/// margins.
pub(crate) fn table_cells(t: &TableEntity, tables: &Tables) -> Vec<DrawnCell> {
    let (rows, cols) = (t.row_heights.len(), t.column_widths.len());
    if rows == 0 || cols == 0 {
        return Vec::new();
    }
    let len = t.direction[0].hypot(t.direction[1]);
    let along = if len > 0.0 {
        [t.direction[0] / len, t.direction[1] / len]
    } else {
        [1.0, 0.0]
    };
    // The rows go down from the top left corner.
    let down = [along[1], -along[0]];
    let point = |x: f64, y: f64| -> P2 {
        [
            t.at[0] + along[0] * x + down[0] * y,
            t.at[1] + along[1] * x + down[1] * y,
        ]
    };
    let sums = |v: &[f64]| -> Vec<f64> {
        let mut out = vec![0.0];
        let mut total = 0.0;
        for x in v {
            total += x.max(0.0);
            out.push(total);
        }
        out
    };
    let xs = sums(&t.column_widths);
    let ys = sums(&t.row_heights);
    let style = tables.table_styles.get(t.style);
    let margin = |m: Option<f64>| {
        m.filter(|m| m.is_finite() && *m >= 0.0)
            .unwrap_or(CELL_MARGIN)
    };
    let hm = margin(style.map(|s| s.horizontal_margin));
    let vm = margin(style.map(|s| s.vertical_margin));
    let mut cells = Vec::new();
    for r in 0..rows {
        let cell_style = row_style(tables, t, r);
        for c in 0..cols {
            let cell = t.cells.get(r * cols + c);
            if cell.is_some_and(|cell| cell.merged) {
                continue;
            }
            let span = cell.map_or([1, 1], |cell| cell.span);
            let c1 = (c + span[0].max(1) as usize).min(cols);
            let r1 = (r + span[1].max(1) as usize).min(rows);
            let (x0, x1, y0, y1) = (xs[c], xs[c1], ys[r], ys[r1]);
            let corners = [point(x0, y0), point(x1, y0), point(x1, y1), point(x0, y1)];
            let text = cell
                .filter(|cell| cell.kind == 1 && !cell.text.trim().is_empty())
                .map(|cell| {
                    let attachment = cell_style.as_ref().map_or(1, |s| s.alignment.clamp(1, 9));
                    let height = cell_style
                        .as_ref()
                        .map(|s| s.text_height)
                        .filter(|h| h.is_finite() && *h > 0.0)
                        .unwrap_or((y1 - y0) / 3.0);
                    let column = (attachment - 1) % 3;
                    let row = (attachment - 1) / 3;
                    let x = match column {
                        0 => x0 + hm,
                        1 => (x0 + x1) / 2.0,
                        _ => x1 - hm,
                    };
                    let y = match row {
                        0 => y0 + vm,
                        1 => (y0 + y1) / 2.0,
                        _ => y1 - vm,
                    };
                    MText {
                        at: point(x, y),
                        height,
                        width: (x1 - x0 - 2.0 * hm).max(0.0),
                        attachment,
                        rotation: along[1].atan2(along[0]) + cell.rotation,
                        style: cell_style
                            .as_ref()
                            .map_or(tables.current_text_style, |s| s.text_style),
                        text: cell.text.clone(),
                        line_spacing: 1.0,
                        ..Default::default()
                    }
                });
            cells.push(DrawnCell {
                index: r * cols + c,
                corners,
                text,
            });
        }
    }
    cells
}

#[cfg(test)]
#[path = "annotation_tests.rs"]
mod tests;

// A multiline text's mask and stacks drawn (mitcad#5222).
#[cfg(test)]
#[path = "mask_tests.rs"]
mod mask_tests;

// A long multiline text panned: laid out once per change, its tile cut
// to the window (mitcad#5321).
#[cfg(test)]
#[path = "text_pan_tests.rs"]
mod text_pan_tests;
