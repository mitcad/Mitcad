// SPDX-License-Identifier: MIT
//! A multiline text's paragraphs laid out (mitcad#4744, mitcad#5222):
//! each paragraph's lines wrapped at its column's width less its indents,
//! its first line from its first-line indent (a hanging one for a list's
//! markers), its tabs to its tab stops (left, center, right, decimal; past
//! the last one, the left indent and then every [`TAB_SPACING`] heights),
//! its own line spacing and the space before and after it; its stacks as
//! two smaller parts over and under a bar, before and after a slash or
//! one over the other; and the lines flowing from column to column when
//! the text has columns ([`crate::text::frame::Columns`]): to the next one
//! where a line would pass the column's height, or at a column break.
//!
//! The rules of a line are the sheets' notes' ([`super::layout`]): the
//! capitals' height as a span's height, lines a pitch of 5/3 of the
//! tallest letters times the spacing apart (the text's own height, not
//! the letters', when the spacing is exactly).

use mitcad_geom2d::geometry::P2;

use super::codes::{
    Format, Paragraph, ParagraphAlign, Span, Stack, StackKind, TabKind, parse_mtext,
};
use super::fonts::FontMetrics;
use super::layout::{DESCENT, LINE_PITCH, Laid, Look, Run, measure};
use crate::entity::MText;
use crate::text::frame::{ColumnKind, SpacingStyle};

/// A stack's parts' height over its span's.
pub const STACK_SIZE: f64 = 0.7;

/// The space round a stack's bar, over its span's height.
const STACK_GAP: f64 = 0.08;

/// A diagonal fraction's slash's width, over its span's height.
const SLASH_WIDTH: f64 = 0.4;

/// The tab stops a paragraph has past its own: every this many heights
/// of the text.
pub const TAB_SPACING: f64 = 4.0;

const EPS: f64 = 1e-9;

/// A span's capitals' height in a text `h` tall.
fn span_height(format: &Format, h: f64) -> f64 {
    if format.height < 0.0 {
        -format.height
    } else {
        h * format.height
    }
}

/// A piece of a line before it is placed.
struct Piece {
    text: String,
    format: Format,
    height: f64,
    width: f64,
    /// The width of its trailing spaces, which a line's end does not
    /// take.
    trail: f64,
    width_factor: f64,
    stack: Option<Stack>,
}

impl Piece {
    fn shown(&self) -> f64 {
        self.width - self.trail
    }
}

fn piece_of(text: &str, span: &Span, h: f64, font: &dyn FontMetrics, look: &Look) -> Piece {
    let height = span_height(&span.format, h);
    let width_factor = span.format.width_factor.unwrap_or(look.width_factor);
    let width = measure(text, font, height, width_factor) * span.format.tracking;
    let trimmed = text.trim_end();
    let trail = if trimmed.len() < text.len() {
        measure(&text[trimmed.len()..], font, height, width_factor) * span.format.tracking
    } else {
        0.0
    };
    Piece {
        text: text.to_string(),
        format: span.format.clone(),
        height,
        width,
        trail,
        width_factor,
        stack: None,
    }
}

/// A stack's piece: as wide as its wider part (a diagonal fraction: its
/// two parts and the slash).
fn stack_piece(span: &Span, stack: &Stack, h: f64, font: &dyn FontMetrics, look: &Look) -> Piece {
    let height = span_height(&span.format, h);
    let width_factor = span.format.width_factor.unwrap_or(look.width_factor);
    let part = |t: &str| measure(t, font, height * STACK_SIZE, width_factor);
    let width = match stack.kind {
        StackKind::Diagonal => part(&stack.top) + part(&stack.bottom) + SLASH_WIDTH * height,
        StackKind::Bar | StackKind::Tolerance => part(&stack.top).max(part(&stack.bottom)),
    };
    Piece {
        text: span.text.clone(),
        format: span.format.clone(),
        height,
        width,
        trail: 0.0,
        width_factor,
        stack: Some(stack.clone()),
    }
}

/// A piece on a line, at its x from the column's left side.
struct Placed {
    x: f64,
    piece: Piece,
}

/// A line of a paragraph.
struct Line {
    placed: Vec<Placed>,
    /// Its paragraph, by its index.
    paragraph: usize,
    /// It is its paragraph's first.
    first: bool,
}

impl Line {
    /// Where its letters end, from the column's left side (trailing
    /// spaces left out).
    fn end(&self, start: f64) -> f64 {
        self.placed
            .iter()
            .map(|p| p.x + p.piece.shown())
            .fold(start, f64::max)
    }

    /// Its tallest letters' height; `h` when it has none.
    fn tallest(&self, h: f64) -> f64 {
        let t = self
            .placed
            .iter()
            .map(|p| p.piece.height)
            .fold(0.0, f64::max);
        if t > 0.0 { t } else { h }
    }

    fn has_letters(&self) -> bool {
        self.placed.iter().any(|p| !p.piece.text.trim().is_empty())
    }
}

/// The tab stop after `pen`: the paragraph's next one, else its left
/// indent when the pen is before it (a hanging indent's), else the next
/// of every [`TAB_SPACING`] heights.
fn next_stop(pen: f64, p: &Paragraph, left: f64, h: f64) -> (f64, TabKind) {
    for t in &p.props.tabs {
        let at = t.at * h;
        if at > pen + EPS {
            return (at, t.kind);
        }
    }
    if pen + EPS < left {
        return (left, TabKind::Left);
    }
    let step = TAB_SPACING * h;
    ((((pen + EPS) / step).floor() + 1.0) * step, TabKind::Left)
}

/// Breaks a paragraph into lines.
struct Breaker<'a> {
    paragraph: &'a Paragraph,
    index: usize,
    h: f64,
    left: f64,
    /// Where its lines wrap (none at 0).
    limit: f64,
    font: &'a dyn FontMetrics,
    lines: Vec<Line>,
    pen: f64,
    /// A tab group after a center, right or decimal stop: its first
    /// piece, its stop and its kind.
    group: Option<(usize, f64, TabKind)>,
}

impl Breaker<'_> {
    /// Moves a center, right or decimal tab's pieces to their stop.
    fn close_group(&mut self) {
        let Some((start, stop, kind)) = self.group.take() else {
            return;
        };
        let Some(line) = self.lines.last_mut() else {
            return;
        };
        if start >= line.placed.len() {
            return;
        }
        let first = line.placed[start].x;
        let end = line.placed[start..]
            .iter()
            .map(|p| p.x + p.piece.shown())
            .fold(first, f64::max);
        let width = end - first;
        let anchor = match kind {
            TabKind::Left => 0.0,
            TabKind::Center => width / 2.0,
            TabKind::Right => width,
            TabKind::Decimal => {
                let mut at = None;
                for p in &line.placed[start..] {
                    if p.piece.stack.is_none()
                        && let Some(dot) = p.piece.text.find(['.', ','])
                    {
                        let before = measure(
                            &p.piece.text[..dot],
                            self.font,
                            p.piece.height,
                            p.piece.width_factor,
                        ) * p.piece.format.tracking;
                        at = Some(p.x + before - first);
                        break;
                    }
                }
                at.unwrap_or(width)
            }
        };
        // Never back over what lies before the tab.
        let before = line.placed[..start]
            .iter()
            .map(|p| p.x + p.piece.shown())
            .fold(0.0, f64::max);
        let shift = (stop - anchor - first).max(before - first).min(0.0);
        for p in &mut line.placed[start..] {
            p.x += shift;
        }
        self.pen += shift;
    }

    fn tab(&mut self) {
        self.close_group();
        let (stop, kind) = next_stop(self.pen, self.paragraph, self.left, self.h);
        self.pen = stop;
        if kind != TabKind::Left
            && let Some(line) = self.lines.last()
        {
            self.group = Some((line.placed.len(), stop, kind));
        }
    }

    fn place(&mut self, piece: Piece) {
        let full = self.lines.last().is_some_and(|l| !l.placed.is_empty());
        if self.limit > 0.0 && full && self.pen + piece.shown() > self.limit + EPS {
            self.close_group();
            self.lines.push(Line {
                placed: Vec::new(),
                paragraph: self.index,
                first: false,
            });
            self.pen = self.left;
            if piece.text.trim().is_empty() {
                return;
            }
        }
        let width = piece.width;
        let pen = self.pen;
        if let Some(line) = self.lines.last_mut() {
            // A word in the same format right after the one before joins
            // its run.
            match line.placed.last_mut() {
                Some(last)
                    if last.piece.stack.is_none()
                        && piece.stack.is_none()
                        && last.piece.format == piece.format
                        && (last.x + last.piece.width - pen).abs() < EPS =>
                {
                    last.piece.text.push_str(&piece.text);
                    last.piece.width += piece.width;
                    last.piece.trail = piece.trail;
                }
                _ => line.placed.push(Placed { x: pen, piece }),
            }
        }
        self.pen += width;
    }
}

/// A paragraph's lines, wrapped at `wrap` (none at 0).
fn paragraph_lines(
    p: &Paragraph,
    index: usize,
    h: f64,
    wrap: f64,
    font: &dyn FontMetrics,
    look: &Look,
) -> Vec<Line> {
    let left = p.props.left * h;
    let right = p.props.right * h;
    let first = (left + p.props.first * h).max(0.0);
    let limit = if wrap > 0.0 {
        (wrap - right).max(left + h)
    } else {
        0.0
    };
    let mut b = Breaker {
        paragraph: p,
        index,
        h,
        left,
        limit,
        font,
        lines: vec![Line {
            placed: Vec::new(),
            paragraph: index,
            first: true,
        }],
        pen: first,
        group: None,
    };
    for span in &p.spans {
        if let Some(stack) = &span.stack {
            b.place(stack_piece(span, stack, h, font, look));
            continue;
        }
        for (k, part) in span.text.split('\t').enumerate() {
            if k > 0 {
                b.tab();
            }
            for word in part.split_inclusive(' ') {
                b.place(piece_of(word, span, h, font, look));
            }
        }
    }
    b.close_group();
    b.lines
}

/// Where a line starts across its column: its paragraph's first-line or
/// left indent.
fn line_start(p: &Paragraph, line: &Line, h: f64) -> f64 {
    if line.first {
        ((p.props.left + p.props.first) * h).max(0.0)
    } else {
        p.props.left * h
    }
}

/// A stack's parts as runs and its bar or slash as a line, the stack's
/// piece at `x` on the baseline `y`.
fn stack_into(
    piece: &Piece,
    stack: &Stack,
    [x, y]: P2,
    font: &dyn FontMetrics,
    look: &Look,
    runs: &mut Vec<Run>,
    bars: &mut Vec<[P2; 2]>,
) {
    let big = piece.height;
    let small = big * STACK_SIZE;
    let gap = STACK_GAP * big;
    let oblique = piece.format.oblique.unwrap_or(look.oblique);
    let part_width = |t: &str| measure(t, font, small, piece.width_factor);
    let (top, bottom) = (part_width(&stack.top), part_width(&stack.bottom));
    let mut part = |text: &str, at: P2| {
        if !text.trim().is_empty() {
            runs.push(Run {
                at,
                height: small,
                width: part_width(text),
                width_factor: piece.width_factor,
                oblique,
                text: text.to_string(),
                format: piece.format.clone(),
            });
        }
    };
    match stack.kind {
        StackKind::Bar | StackKind::Tolerance => {
            // The bar's height: on the baseline (\A0), centered on the
            // capitals (\A1, the default) or at their top (\A2).
            let middle = match piece.format.valign.unwrap_or(1) {
                0 => y + small + gap,
                2 => y + big - small - gap,
                _ => y + big / 2.0,
            };
            let (top_x, bottom_x) = if stack.kind == StackKind::Bar {
                (
                    x + (piece.width - top) / 2.0,
                    x + (piece.width - bottom) / 2.0,
                )
            } else {
                (x, x)
            };
            part(&stack.top, [top_x, middle + gap]);
            part(&stack.bottom, [bottom_x, middle - gap - small]);
            if stack.kind == StackKind::Bar {
                bars.push([[x, middle], [x + piece.width, middle]]);
            }
        }
        StackKind::Diagonal => {
            part(&stack.top, [x, y + big - small]);
            let slash = SLASH_WIDTH * big;
            part(&stack.bottom, [x + top + slash, y]);
            bars.push([
                [x + top + slash * 0.1, y - DESCENT * small],
                [x + top + slash * 0.9, y + big],
            ]);
        }
    }
}

/// A multiline text laid out: its paragraphs wrapped at its width (its
/// columns' width when it has columns; none at 0) less their indents,
/// a line pitch of 5/3 of the tallest letters times the line spacing (of
/// the text's height when exactly), the space before and after
/// paragraphs, each line placed across its column by its paragraph's
/// alignment or else by the attachment's column; the lines flowing into
/// the next column where they would pass the column's height; the box
/// placed on the insertion point by the attachment (1 top left to 9
/// bottom right). None when it has no letters or no height.
pub(super) fn lay_out(m: &MText, font: &dyn FontMetrics, look: &Look) -> Option<Laid> {
    if !(m.height.is_finite() && m.height > 0.0) {
        return None;
    }
    let h = m.height;
    let spacing = if m.line_spacing.is_finite() && m.line_spacing != 0.0 {
        m.line_spacing.abs()
    } else {
        1.0
    };
    let columns = m.columns.as_deref();
    let wrap = match columns {
        Some(c) if c.width.is_finite() && c.width > 0.0 => c.width,
        _ if m.width.is_finite() => m.width.max(0.0),
        _ => 0.0,
    };
    let attachment = m.attachment.clamp(1, 9) - 1;
    let column = attachment % 3;
    let paragraphs = parse_mtext(&m.text);
    let mut lines: Vec<Line> = Vec::new();
    for (i, p) in paragraphs.iter().enumerate() {
        lines.append(&mut paragraph_lines(p, i, h, wrap, font, look));
    }
    if !lines.iter().any(Line::has_letters) {
        return None;
    }
    // The lines' depths below the box's top, column by column.
    let most = columns.map_or(1, |c| c.most());
    let count = columns.map_or(1, |c| c.count());
    let static_split = match columns {
        Some(c) if c.kind == ColumnKind::Static && c.height_of(0, m.defined_height) <= 0.0 => {
            Some(lines.len().div_ceil(count.max(1)))
        }
        _ => None,
    };
    let mut place: Vec<(usize, f64)> = Vec::with_capacity(lines.len());
    let mut col = 0;
    let mut depth = 0.0;
    let mut in_column = 0;
    let mut bottoms = vec![0.0_f64];
    let mut previous: Option<usize> = None;
    let mut starts = vec![(lines[0].paragraph, lines[0].first)];
    for line in &lines {
        let p = &paragraphs[line.paragraph];
        let (style, factor) = p.props.spacing.unwrap_or((m.spacing_style, spacing));
        let tallest = line.tallest(h);
        let first_drop = match style {
            SpacingStyle::Exactly => h,
            SpacingStyle::AtLeast => tallest,
        };
        let pitch = match style {
            SpacingStyle::Exactly => h * LINE_PITCH * factor,
            SpacingStyle::AtLeast => tallest * LINE_PITCH * factor,
        };
        let between = match previous {
            Some(q) if line.first => (paragraphs[q].props.after + p.props.before) * h,
            _ => 0.0,
        };
        let limit = columns.map_or(0.0, |c| c.height_of(col, m.defined_height));
        let breaks = line.first && p.column_break;
        let full = match static_split {
            Some(n) => in_column >= n,
            None => limit > 0.0 && depth + pitch + between + DESCENT * tallest > limit + EPS,
        };
        if in_column > 0 && (breaks || full) && col + 1 < most {
            col += 1;
            depth = 0.0;
            in_column = 0;
            bottoms.push(0.0);
            starts.push((line.paragraph, line.first));
        }
        depth += if in_column == 0 {
            first_drop
        } else {
            pitch + between
        };
        in_column += 1;
        place.push((col, depth));
        if let Some(b) = bottoms.last_mut() {
            *b = depth;
        }
        previous = Some(line.paragraph);
    }
    let used = match columns {
        Some(c) if c.kind == ColumnKind::Static => count.max(col + 1),
        _ => col + 1,
    };
    // Where each line's letters end across its column, and the columns'
    // width.
    let ends: Vec<f64> = lines
        .iter()
        .map(|l| l.end(line_start(&paragraphs[l.paragraph], l, h)))
        .collect();
    let column_width = if wrap > 0.0 {
        wrap
    } else {
        lines
            .iter()
            .zip(&ends)
            .map(|(l, end)| end + paragraphs[l.paragraph].props.right * h)
            .fold(0.0, f64::max)
    };
    let gutter = columns.map_or(0.0, |c| c.gutter.max(0.0));
    let reversed = columns.is_some_and(|c| c.reversed);
    let width = column_width * used as f64 + gutter * (used.saturating_sub(1)) as f64;
    let mut height = bottoms.iter().copied().fold(0.0, f64::max);
    if columns.is_some() && m.defined_height.is_finite() && m.defined_height > height {
        height = m.defined_height;
    }
    // The runs and bars from the box's top left corner.
    let mut runs = Vec::new();
    let mut bars = Vec::new();
    for ((line, end), (col, depth)) in lines.iter().zip(&ends).zip(&place) {
        let p = &paragraphs[line.paragraph];
        let right = p.props.right * h;
        let across = match p.align {
            Some(ParagraphAlign::Left) => 0,
            Some(ParagraphAlign::Center) => 1,
            Some(ParagraphAlign::Right) => 2,
            None => column,
        };
        let room = column_width - right - end;
        let shift = match across {
            0 => 0.0,
            1 => room / 2.0,
            _ => room,
        };
        let slot = if reversed { used - 1 - col } else { *col };
        let x0 = slot as f64 * (column_width + gutter) + shift;
        let y = -depth;
        for placed in &line.placed {
            let piece = &placed.piece;
            let x = x0 + placed.x;
            if let Some(stack) = &piece.stack {
                stack_into(piece, stack, [x, y], font, look, &mut runs, &mut bars);
            } else if !piece.text.trim().is_empty() {
                runs.push(Run {
                    at: [x, y],
                    height: piece.height,
                    width: piece.shown(),
                    width_factor: piece.width_factor,
                    oblique: piece.format.oblique.unwrap_or(look.oblique),
                    text: piece.text.trim_end().to_string(),
                    format: piece.format.clone(),
                });
            }
        }
    }
    let x = -width * f64::from(column) / 2.0;
    let y = match attachment / 3 {
        0 => -height,
        1 => -height / 2.0,
        _ => 0.0,
    };
    for run in &mut runs {
        run.at = [run.at[0] + x, run.at[1] + y + height];
    }
    for bar in &mut bars {
        for p in bar.iter_mut() {
            *p = [p[0] + x, p[1] + y + height];
        }
    }
    Some(Laid {
        origin: m.at,
        rotation: m.rotation,
        backwards: false,
        upside_down: false,
        runs,
        bars,
        column_starts: starts,
        min: [x, y],
        size: [width, height],
    })
}
