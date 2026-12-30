// SPDX-License-Identifier: MIT
//! A dimension's inspection outline (mitcad#7749): one rounded capsule
//! around its value, its tolerance and its own texts, turned as they read.
//!
//! [`ValueText::outline`] carries it through the layout: the text's width
//! and rise then take in the outline, so that a break of the dimension
//! line, a shoulder and the text gap keep clear of it, and
//! [`ValueText::write`] draws it once, after the texts. Where the text
//! would put it on an arrow or on an extension line, it slides to the
//! nearest place clear of them ([`clear_of`]); a dimension without an
//! outline is laid out as always.

use std::f64::consts::{FRAC_PI_2, PI};

use super::{
    AnnotationType, Frame, Group, Item, LINE_PITCH, P2, Pen, ValueText, ViewAnnotation, add2,
    arrows_outside, dot2, end_arrows, extension_lines, mid, mul2, parts_width, sub2, text_gap,
    upright_along,
};

/// The outline's clearance above and below the text, in letter heights.
const PAD: f64 = 0.35;

/// The least clearance of the text's corners from the outline's round
/// ends, in letter heights.
const CORNER: f64 = 0.1;

/// How far a shoulder, run on to its value wherever it goes, is taken to
/// run, mm: past any sheet.
const ENDLESS: f64 = 1e4;

/// How far into a clearance counts as touching it only, mm.
const TOUCHING: f64 = 1e-6;

/// An outline's size about its middle: half the straight sides' length
/// and the round ends' radius.
#[derive(Clone, Copy)]
struct Capsule {
    straight: f64,
    radius: f64,
}

/// The capsule around a text's box of these half extents, its letters `h`
/// high.
fn capsule([half_width, half_height]: P2, h: f64) -> Capsule {
    let radius = half_height + PAD * h;
    // How far the box may reach into a round end.
    let within = radius - CORNER * h;
    let reach = (within * within - half_height * half_height)
        .max(0.0)
        .sqrt();
    Capsule {
        straight: (half_width - reach).max(0.0),
        radius,
    }
}

/// An annotation's words with its inspection outline, if it has one.
pub(super) fn outlined_words(annotation: &ViewAnnotation, words: &ValueText) -> ValueText {
    ValueText {
        outline: annotation.outlined(),
        ..words.clone()
    }
}

impl ValueText {
    /// Whether it is written with an outline: it has one and writes
    /// something.
    pub(super) fn outlined(&self) -> bool {
        self.outline && !(self.main.is_empty() && self.after.is_empty() && self.upper.is_none())
    }

    /// Its texts' half width and half height at this height, the outline
    /// left out.
    fn text_half(&self, h: f64) -> P2 {
        let (low, high) = self.text_rise(h);
        [parts_width(&self.parts(h, 0.0)) / 2.0, (high - low) / 2.0]
    }

    /// How far its outline reaches beyond its texts at either end and
    /// above and below them; nothing without one.
    pub(super) fn margin(&self, h: f64) -> P2 {
        if !self.outlined() {
            return [0.0, 0.0];
        }
        let half = self.text_half(h);
        let Capsule { straight, radius } = capsule(half, h);
        [straight + radius - half[0], radius - half[1]]
    }

    /// Draws its outline about its box's middle `c`, along `angle`.
    pub(super) fn draw_outline(&self, group: &mut Group, c: P2, angle: f64, h: f64) {
        if !self.outlined() {
            return;
        }
        let along = [angle.cos(), angle.sin()];
        let up = [-angle.sin(), angle.cos()];
        let Capsule { straight, radius } = capsule(self.text_half(h), h);
        let at = |x: f64, y: f64| add2(c, add2(mul2(along, x), mul2(up, y)));
        if straight > 0.0 {
            for y in [-radius, radius] {
                group.line(Pen::Thin, at(-straight, y), at(straight, y));
            }
        }
        for (x, start) in [
            (straight, angle - FRAC_PI_2),
            (-straight, angle + FRAC_PI_2),
        ] {
            group.items.push(Item::Arc {
                pen: Pen::Thin,
                center: at(x, 0.0),
                radius,
                start,
                end: start + PI,
            });
        }
    }

    /// The middle and the half extents of its lines written beside `at`
    /// ([`ValueText::write_beside`]), its outline's too.
    pub(super) fn beside_box(&self, at: P2, side: f64, h: f64) -> (P2, P2) {
        let (half, lift) = self.half_box(h);
        let last = (self.lines().len().max(1) - 1) as f64 * h * LINE_PITCH;
        let c = [
            at[0] + side * (text_gap() + half[0]),
            at[1] - h / 2.0 - last + lift,
        ];
        (c, half)
    }
}

/// The lines a group's lines, arcs and arrowheads run along.
pub(super) fn strokes(group: &Group) -> Vec<[P2; 2]> {
    let mut out = Vec::new();
    for item in &group.items {
        match item {
            Item::Line { a, b, .. } => out.push([*a, *b]),
            Item::Arc {
                center,
                radius,
                start,
                end,
                ..
            } => {
                let steps = ((end - start).abs() / 0.05).ceil().max(1.0) as usize;
                let at = |i: usize| {
                    let a = start + (end - start) * i as f64 / steps as f64;
                    add2(*center, mul2([a.cos(), a.sin()], *radius))
                };
                out.extend((0..steps).map(|i| [at(i), at(i + 1)]));
            }
            Item::Fill { points } => {
                for (i, p) in points.iter().enumerate() {
                    out.push([*p, points[(i + 1) % points.len()]]);
                }
            }
            _ => {}
        }
    }
    out
}

/// The endless line from `p` along `d`.
pub(super) fn endless_from(p: P2, d: P2) -> [P2; 2] {
    [p, add2(p, mul2(d, ENDLESS))]
}

/// How far (from, to) a box about the origin, `half` its half extents, may
/// not move along `way` for the line from `p` to `q`: None where it never
/// meets it.
fn blocked(way: P2, half: P2, p: P2, q: P2) -> Option<(f64, f64)> {
    let d = sub2(q, p);
    let across = [-d[1], d[0]];
    let level = dot2(across, p);
    let reach = across[0].abs() * half[0] + across[1].abs() * half[1];
    // The middles from which the box meets the line, between each pair of
    // the box's and the line's sides: `rate · t` within `lo` and `hi`.
    let mut slabs = vec![
        (way[0], p[0].min(q[0]) - half[0], p[0].max(q[0]) + half[0]),
        (way[1], p[1].min(q[1]) - half[1], p[1].max(q[1]) + half[1]),
    ];
    let length = dot2(d, d).sqrt();
    if length > TOUCHING {
        slabs.push((
            dot2(across, way) / length,
            (level - reach) / length,
            (level + reach) / length,
        ));
    }
    let (mut from, mut to) = (f64::NEG_INFINITY, f64::INFINITY);
    for (rate, lo, hi) in slabs {
        let (lo, hi) = (lo + TOUCHING, hi - TOUCHING);
        if rate.abs() < 1e-12 {
            if lo >= 0.0 || hi <= 0.0 {
                return None;
            }
        } else {
            let (s, t) = (lo / rate, hi / rate);
            from = from.max(s.min(t));
            to = to.min(s.max(t));
        }
    }
    (from < to).then_some((from, to))
}

/// The place nearest `c` along one of the unit `ways` where an outlined
/// text's box about it (`half` its half extents, along the unit `along` it
/// reads) keeps the text gap from every one of `lines`: `c` itself where
/// it already does.
pub(super) fn clear_of(c: P2, along: P2, half: P2, ways: &[P2], lines: &[[P2; 2]]) -> P2 {
    let up = [-along[1], along[0]];
    let own = |v: P2| [dot2(v, along), dot2(v, up)];
    let half = [half[0] + text_gap(), half[1] + text_gap()];
    let mut best: Option<(f64, P2)> = None;
    for way in ways {
        let mut taken: Vec<(f64, f64)> = lines
            .iter()
            .filter_map(|[p, q]| blocked(own(*way), half, own(sub2(*p, c)), own(sub2(*q, c))))
            .collect();
        taken.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut t = 0.0;
        for (from, to) in taken {
            if from < t && t < to {
                t = to;
            }
        }
        if best.is_none_or(|(least, _)| t < least - TOUCHING) {
            best = Some((t, *way));
        }
    }
    best.map_or(c, |(t, way)| add2(c, mul2(way, t)))
}

/// A dimension line's ends as [`super::dimension_line`] takes them: where
/// its extension lines start, its feet and the way it runs from the first
/// to the second (unit).
#[derive(Clone, Copy)]
pub(super) struct LineEnds {
    pub a: P2,
    pub b: P2,
    pub fa: P2,
    pub fb: P2,
    pub towards: P2,
}

impl LineEnds {
    /// Its extension lines, and its arrows on each of the `sides` given
    /// (outside: true), as they are drawn.
    fn drawn(
        &self,
        annotation: &ViewAnnotation,
        frame: &Frame<'_>,
        sides: &[bool],
    ) -> Vec<[P2; 2]> {
        let Self {
            a,
            b,
            fa,
            fb,
            towards,
        } = *self;
        let mut g = Group::new("dimension");
        extension_lines(&mut g, a, b, fa, fb, annotation.hidden_end(), frame);
        for outside in sides {
            end_arrows(&mut g, fa, fb, towards, *outside, annotation.hidden_end());
        }
        strokes(&g)
    }

    /// The ways along the line an outlined value whose box's middle is put
    /// at `c` may slide: either, but a side-on radius's (its foot on the
    /// axis first) only towards its rim. Past the axis it would lie on the
    /// other half, and its next drag would turn the radius there
    /// (mitcad#5481); one put past the axis goes either way.
    fn slides(&self, annotation: &ViewAnnotation, c: P2) -> Vec<P2> {
        let rimward = dot2(sub2(c, self.fa), self.towards) >= 0.0;
        if annotation.kind == AnnotationType::Radius && rimward {
            return vec![self.towards];
        }
        let along = upright_along(self.towards);
        vec![along, mul2(along, -1.0)]
    }

    /// The text offset an outlined value along the line (ISO) is drawn at:
    /// its own (`offset`), or the nearest along the line, or away from it
    /// on the side its picks are not on, where the outline is clear of the
    /// line, its arrows and its extension lines.
    pub(super) fn clear_offset(
        &self,
        annotation: &ViewAnnotation,
        words: &ValueText,
        frame: &Frame<'_>,
        offset: P2,
    ) -> P2 {
        let h = frame.text;
        let along = upright_along(self.towards);
        let up = [-along[1], along[0]];
        let (half, _) = words.half_box(h);
        // The middle of the box from the line's middle: its foot the text
        // gap off the line, or its top where it was put below the line.
        let across = text_gap() + offset[1] + half[1];
        let side = if across < 0.0 { -1.0 } else { 1.0 };
        let level = side * across.abs().max(text_gap() + half[1]);
        let middle = mid(self.fa, self.fb);
        let c = add2(middle, add2(mul2(along, offset[0]), mul2(up, level)));
        let outside = annotation.outside_arrows(arrows_outside(self.fa, self.fb, None));
        let lines = self.drawn(annotation, frame, &[outside]);
        let mut ways = self.slides(annotation, c);
        // Away from the line only past the extension lines' ends, not
        // onto what is measured.
        let away = mul2(up, side);
        let picks = dot2(sub2(self.a, self.fa), away).max(dot2(sub2(self.b, self.fb), away));
        if picks <= TOUCHING {
            ways.push(away);
        }
        let to = sub2(clear_of(c, along, half, &ways, &lines), middle);
        [dot2(to, along), offset[1] + dot2(to, up) - across]
    }

    /// Where an outlined value written level in the line (ASME) has its
    /// box's middle: `c`, or the nearest place along the line where the
    /// outline is clear of the arrows, on the side they are then drawn on,
    /// and of the extension lines.
    pub(super) fn clear_level(
        &self,
        annotation: &ViewAnnotation,
        words: &ValueText,
        frame: &Frame<'_>,
        c: P2,
    ) -> P2 {
        let (half, _) = words.half_box(frame.text);
        let along = upright_along(self.towards);
        let ways = self.slides(annotation, c);
        let slid = |sides: &[bool]| {
            let lines = self.drawn(annotation, frame, sides);
            clear_of(c, [1.0, 0.0], half, &ways, &lines)
        };
        let far = |to: P2| dot2(sub2(to, c), along).abs();
        [false, true]
            .into_iter()
            .filter_map(|outside| {
                let to = slid(&[outside]);
                let auto = arrows_outside(self.fa, self.fb, Some((to, half)));
                (annotation.outside_arrows(auto) == outside).then_some(to)
            })
            .min_by(|p, q| far(*p).total_cmp(&far(*q)))
            // Clear of the arrows on either side.
            .unwrap_or_else(|| slid(&[false, true]))
    }

    /// How much farther out (the unit `out`) an outlined value on an elbow
    /// (ASME), its box's middle at `c`, goes to be clear of the arrows and
    /// the extension lines.
    pub(super) fn elbow_beyond(
        &self,
        annotation: &ViewAnnotation,
        frame: &Frame<'_>,
        (c, half): (P2, P2),
        out: P2,
    ) -> f64 {
        let outside = annotation.outside_arrows(true);
        let lines = self.drawn(annotation, frame, &[outside]);
        dot2(sub2(clear_of(c, [1.0, 0.0], half, &[out], &lines), c), out)
    }
}

#[cfg(test)]
#[path = "annotate_outline_tests.rs"]
mod tests;
