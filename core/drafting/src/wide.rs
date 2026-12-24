// SPDX-License-Identifier: MIT
//! The area a polyline's width covers (mitcad#6196): what the renderer
//! fills and what a click finds.
//!
//! A segment covers its **band**: the strip along its line or arc, half its
//! width to each side, the width running evenly from its start width to its
//! end width, its ends cut square. Where two segments with a width meet,
//! their **joint** fills the corner's outer side: up to where the outer
//! sides meet (a miter), or straight across between their ends when that
//! point lies more than [`MITER`] half widths away or the sides meet
//! nowhere in front.
//!
//! The rings overlap (the bands on a corner's inner side, a polyline
//! crossing itself): together they are the area under the nonzero rule once
//! every ring runs the same way.

use mitcad_geom2d::bulge::{arc_center, is_arc, segment_direction, segment_point, sweep_of};
use mitcad_geom2d::geometry::{P2, add, cross, dist, perp, scale, sub};

use crate::entity::Polyline;

/// How far from its vertex a corner's miter may reach, in half widths; a
/// sharper corner (under about 29 degrees) is cut straight across.
const MITER: f64 = 4.0;

/// How closely an outline's bands follow an arc, over its outer radius.
const OUTLINE_TOLERANCE: f64 = 1e-4;

/// A segment of a polyline with half its width at its start and its end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Segment {
    from: P2,
    to: P2,
    bulge: f64,
    half: [f64; 2],
}

fn half_of(width: f64) -> f64 {
    if width.is_finite() && width > 0.0 {
        width / 2.0
    } else {
        0.0
    }
}

/// Whether a polyline has a width: its own or a segment's.
pub(crate) fn is_wide(p: &Polyline) -> bool {
    p.vertices.len() > 1
        && (half_of(p.width) > 0.0
            || p.vertices
                .iter()
                .any(|v| half_of(v.start_width) > 0.0 || half_of(v.end_width) > 0.0))
}

/// A polyline's segments with their widths: the polyline's one width, or
/// without one their own. Those without a length are left out.
pub(crate) fn segments(p: &Polyline) -> Vec<Segment> {
    let n = p.vertices.len();
    if n < 2 {
        return Vec::new();
    }
    let count = if p.closed { n } else { n - 1 };
    let whole = half_of(p.width);
    (0..count)
        .map(|i| {
            let (v, w) = (&p.vertices[i], &p.vertices[(i + 1) % n]);
            Segment {
                from: v.at,
                to: w.at,
                bulge: v.bulge,
                half: if whole > 0.0 {
                    [whole, whole]
                } else {
                    [half_of(v.start_width), half_of(v.end_width)]
                },
            }
        })
        .filter(|s| dist(s.from, s.to) > 0.0)
        .collect()
}

impl Segment {
    /// Its width where it is widest.
    pub(crate) fn widest(&self) -> f64 {
        2.0 * self.half[0].max(self.half[1])
    }

    /// Its arc's radius; infinite for a line.
    fn radius(&self) -> f64 {
        if is_arc(self.bulge) {
            arc_center(self.from, self.to, self.bulge).1
        } else {
            f64::INFINITY
        }
    }

    /// How many steps follow it within `tolerance` on its outer side: an
    /// even number for an arc, so that its middle is one of the points.
    fn steps(&self, tolerance: f64) -> usize {
        if !is_arc(self.bulge) {
            return 1;
        }
        let outer = self.radius() + self.widest() / 2.0;
        crate::render::segments(outer, sweep_of(self.bulge), tolerance).next_multiple_of(2)
    }

    /// The point at the fraction `s` along it, the unit direction across it
    /// (towards an arc's center) and half its width there.
    fn station(&self, s: f64) -> (P2, P2, f64) {
        let left = perp(segment_direction(self.from, self.to, self.bulge, s));
        let inward = if self.bulge < 0.0 {
            scale(left, -1.0)
        } else {
            left
        };
        (
            segment_point(self.from, self.to, self.bulge, s),
            inward,
            self.half[0] + (self.half[1] - self.half[0]) * s,
        )
    }

    /// The points along its middle within `tolerance`, evenly spaced: at
    /// least its two ends.
    pub(crate) fn middle(&self, tolerance: f64) -> Vec<P2> {
        let n = self.steps(tolerance);
        (0..=n)
            .map(|i| self.station(i as f64 / n as f64).0)
            .collect()
    }

    /// The two ends of the line across it at the fraction `s`.
    pub(crate) fn across(&self, s: f64) -> [P2; 2] {
        let (at, inward, half) = self.station(s);
        [add(at, scale(inward, half)), add(at, scale(inward, -half))]
    }

    /// Adds the rings of its band between the fractions `from` and `to`:
    /// one, and for an arc wider than its radius reaches a second one on
    /// the far side of its center.
    pub(crate) fn band(&self, from: f64, to: f64, tolerance: f64, rings: &mut Vec<Vec<P2>>) {
        if self.widest() <= 0.0 || to <= from {
            return;
        }
        let radius = self.radius();
        let past_center = self.widest() / 2.0 > radius;
        let n = ((self.steps(tolerance) as f64 * (to - from)).ceil() as usize).max(1);
        let mut outer: Vec<P2> = Vec::with_capacity(2 * n + 2);
        let mut inner: Vec<P2> = Vec::with_capacity(n + 1);
        let mut beyond: Vec<P2> = Vec::new();
        for i in 0..=n {
            let (at, inward, half) = self.station(from + (to - from) * i as f64 / n as f64);
            outer.push(add(at, scale(inward, -half)));
            inner.push(add(at, scale(inward, half.min(radius))));
            if past_center {
                beyond.push(add(at, scale(inward, half.max(radius))));
            }
        }
        outer.extend(inner.into_iter().rev());
        rings.push(outer);
        if past_center {
            beyond.push(arc_center(self.from, self.to, self.bulge).0);
            rings.push(beyond);
        }
    }
}

/// The corners between the segments that meet, each with the places in
/// `segments` of the one it follows and the one it leads to.
pub(crate) fn joints(segments: &[Segment], closed: bool) -> Vec<(usize, usize, Vec<P2>)> {
    let n = segments.len();
    let count = if closed { n } else { n.saturating_sub(1) };
    (0..count)
        .filter_map(|i| {
            let j = (i + 1) % n;
            joint(&segments[i], &segments[j]).map(|ring| (i, j, ring))
        })
        .collect()
}

/// The outer side of the corner from `a` to `b`; None when one of them has
/// no width there or they go straight on.
fn joint(a: &Segment, b: &Segment) -> Option<Vec<P2>> {
    let (ha, hb) = (a.half[1], b.half[0]);
    if a.to != b.from || ha <= 0.0 || hb <= 0.0 {
        return None;
    }
    let at = b.from;
    let da = segment_direction(a.from, a.to, a.bulge, 1.0);
    let db = segment_direction(b.from, b.to, b.bulge, 0.0);
    let turn = cross(da, db);
    if !turn.is_finite() || turn.abs() < 1e-9 {
        return None;
    }
    // Turning left leaves the gap on the right.
    let side = if turn > 0.0 { -1.0 } else { 1.0 };
    let pa = add(at, scale(perp(da), side * ha));
    let pb = add(at, scale(perp(db), side * hb));
    // pa + t da = pb - u db.
    let gap = sub(pb, pa);
    let t = cross(gap, db) / turn;
    let u = cross(da, gap) / turn;
    let tip = add(pa, scale(da, t));
    if t >= 0.0 && u >= 0.0 && dist(at, tip) <= MITER * ha.max(hb) {
        Some(vec![at, pa, tip, pb])
    } else {
        Some(vec![at, pa, pb])
    }
}

/// The rings a polyline's width covers, for its outline: none without a
/// width.
pub(crate) fn outline_bands(p: &Polyline) -> Vec<Vec<P2>> {
    if !is_wide(p) {
        return Vec::new();
    }
    let segments = segments(p);
    let mut rings = Vec::new();
    for s in &segments {
        let outer = s.radius() + s.widest() / 2.0;
        s.band(0.0, 1.0, OUTLINE_TOLERANCE * outer, &mut rings);
    }
    rings.extend(joints(&segments, p.closed).into_iter().map(|(_, _, r)| r));
    rings
}
