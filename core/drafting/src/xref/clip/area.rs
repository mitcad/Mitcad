// SPDX-License-Identifier: MIT
//! What a clipped reference shows, for picks and selection (mitcad#5314).
//!
//! A block reference is found by the area its block takes (its block's
//! box, placed): a clipped one by the part of that area its boundary
//! shows: within a rectangular or polygonal boundary, outside an inverted
//! one ([`ClipArea`]). The area is worked out where the reference is placed
//! ([`crate::Drafting::place`]), once per change of the reference, its
//! clip or its block, in the reference's own coordinates (its block's, less
//! the block's base point), so that it moves, turns and scales with the
//! reference with nothing worked out again, and kept with the entity
//! ([`crate::entity::Entity::clip_area`]) so that a pick needs no block
//! table. A pick, a window and a crossing test it per reference, each
//! copy of an array found by arithmetic: nothing walks the block's
//! entities. The reference's extent (the spatial index, Zoom Extents) is
//! the extent of what it shows.

use mitcad_geom2d::geometry::P2;
use serde::{Deserialize, Serialize};

use super::{Region, XClip, crossing, inside, lerp, sub};
use crate::entity::{Insert, is_default};
use crate::rect::{Rect, distance_to_segment, segment_touches_rect};
use crate::transform::Placement;

/// What a clipped reference shows of its block's box, in the reference's
/// own coordinates (the block's, less the block's base point).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClipArea {
    /// The block's box.
    pub block: Rect,
    /// The clip boundary, counter-clockwise.
    pub ring: Vec<P2>,
    /// Shows what lies outside the boundary.
    #[serde(default, skip_serializing_if = "is_default")]
    pub inverted: bool,
    /// The sides of what shows, as segments: the block's box where its
    /// inside shows, the boundary where it parts what shows from what does
    /// not. None when nothing shows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<[P2; 2]>,
}

impl ClipArea {
    /// What a reference clipped by `clip` shows of its block's box
    /// `block` (the block's coordinates) whose base point is `base`; None
    /// when the clip cuts nothing (off, or a boundary that encloses
    /// nothing: the reference shows whole).
    pub(crate) fn of(clip: &XClip, block: Rect, base: P2) -> Option<ClipArea> {
        let region = Region::of(clip, |p| sub(p, base))?;
        let block = Rect {
            min: sub(block.min, base),
            max: sub(block.max, base),
        };
        if !block.is_finite() {
            return None;
        }
        let edges = shown_edges(&region, &block);
        Some(ClipArea {
            block,
            ring: region.ring,
            inverted: region.inverted,
            edges,
        })
    }

    /// Whether nothing of the block shows.
    pub fn is_empty(&self) -> bool {
        self.edges.is_empty()
    }

    /// Whether a point of the reference's own coordinates shows.
    fn shows(&self, q: P2) -> bool {
        self.block.contains(q) && inside(&self.ring, q) != self.inverted
    }

    /// The extent of what the reference shows, all its copies; None when
    /// nothing shows.
    pub fn extent(&self, insert: &Insert) -> Option<Rect> {
        let first = Placement::of_insert(insert, [0.0, 0.0], 0, 0);
        let one = Rect::of_points(self.edges.iter().flatten().map(|p| first.apply(*p)))?;
        let last = [
            f64::from(insert.columns.max(1) - 1) * insert.column_spacing,
            f64::from(insert.rows.max(1) - 1) * insert.row_spacing,
        ];
        let (s, c) = insert.rotation.sin_cos();
        let mut out = one;
        for off in [[last[0], 0.0], [0.0, last[1]], last] {
            let by = [off[0] * c - off[1] * s, off[0] * s + off[1] * c];
            out = out.union(&Rect {
                min: [one.min[0] + by[0], one.min[1] + by[1]],
                max: [one.max[0] + by[0], one.max[1] + by[1]],
            });
        }
        Some(out).filter(Rect::is_finite)
    }

    /// The distance of a point of the space from what the reference shows
    /// (zero within it): the copy nearest to it first, then each copy that
    /// could be nearer.
    pub fn distance(&self, insert: &Insert, p: P2) -> f64 {
        let Some(frame) = Frame::of(self, insert) else {
            return f64::INFINITY;
        };
        let u = frame.unturned(p);
        let mut best = self.copy_distance(insert, frame.nearest(u), p);
        if best <= 0.0 {
            return 0.0;
        }
        for copy in frame.copies([u[0] - best, u[0] + best], [u[1] - best, u[1] + best]) {
            best = best.min(self.copy_distance(insert, copy, p));
            if best <= 0.0 {
                break;
            }
        }
        best
    }

    /// Whether what the reference shows touches a rectangle of the space
    /// (crossing selection): a side of it in or across the rectangle, or
    /// the rectangle within it.
    pub fn touches(&self, insert: &Insert, r: &Rect) -> bool {
        let Some(frame) = Frame::of(self, insert) else {
            return false;
        };
        let corners = r.corners().map(|p| frame.unturned(p));
        let xs = corners.map(|p| p[0]);
        let ys = corners.map(|p| p[1]);
        let span = |v: [f64; 4]| {
            [
                v.iter().copied().fold(f64::INFINITY, f64::min),
                v.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            ]
        };
        frame.copies(span(xs), span(ys)).any(|(col, row)| {
            let m = Placement::of_insert(insert, [0.0, 0.0], col, row);
            self.edges
                .iter()
                .any(|[a, b]| segment_touches_rect(m.apply(*a), m.apply(*b), r))
                || m.inverse()
                    .is_some_and(|back| self.shows(back.apply(r.center())))
        })
    }

    /// The distance of `p` from what one copy shows.
    fn copy_distance(&self, insert: &Insert, (col, row): (u32, u32), p: P2) -> f64 {
        let m = Placement::of_insert(insert, [0.0, 0.0], col, row);
        if m.inverse().is_some_and(|back| self.shows(back.apply(p))) {
            return 0.0;
        }
        self.edges
            .iter()
            .map(|[a, b]| distance_to_segment(p, m.apply(*a), m.apply(*b)))
            .fold(f64::INFINITY, f64::min)
    }
}

/// The sides of what a region shows of a box (both in one frame).
fn shown_edges(region: &Region, block: &Rect) -> Vec<[P2; 2]> {
    let mut out: Vec<[P2; 2]> = Vec::new();
    if block.width() <= 0.0 || block.height() <= 0.0 {
        // A block of a straight line or a point: what of it shows.
        if block.min == block.max {
            if region.shows(block.min) {
                out.push([block.min, block.min]);
            }
        } else {
            for piece in region.cut_polyline(&[block.min, block.max]) {
                out.extend(piece.windows(2).map(|w| [w[0], w[1]]));
            }
        }
        return out;
    }
    let shows = |p: P2| block.contains(p) && region.shows(p);
    // A step to each side of a side, small beside the shapes and still
    // seen beside their coordinates.
    let far = block
        .corners()
        .iter()
        .chain(region.ring.iter())
        .flat_map(|p| [p[0].abs(), p[1].abs()])
        .fold(0.0, f64::max);
    let step = (1e-7 * block.size().max(region.bounds.size())).max(1e-12 * far);
    let corners = [
        block.min,
        [block.max[0], block.min[1]],
        block.max,
        [block.min[0], block.max[1]],
    ];
    let ring = &region.ring;
    let n = ring.len();
    // The box's sides (counter-clockwise, its inside on the left) where
    // its inside shows.
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        let cuts = (0..n).filter_map(|k| crossing(a, b, ring[k], ring[(k + 1) % n]));
        for (p, q) in pieces(a, b, cuts) {
            if let Some((left, _)) = sides(p, q, step)
                && shows(left)
            {
                out.push([p, q]);
            }
        }
    }
    // The boundary where one side of it shows and the other does not.
    for k in 0..n {
        let (a, b) = (ring[k], ring[(k + 1) % n]);
        let cuts = (0..4).filter_map(|i| crossing(a, b, corners[i], corners[(i + 1) % 4]));
        for (p, q) in pieces(a, b, cuts) {
            if let Some((left, right)) = sides(p, q, step)
                && shows(left) != shows(right)
            {
                out.push([p, q]);
            }
        }
    }
    out
}

/// A segment cut at these parameters along it.
fn pieces(a: P2, b: P2, cuts: impl Iterator<Item = f64>) -> Vec<(P2, P2)> {
    let mut ts: Vec<f64> = std::iter::once(0.0)
        .chain(cuts)
        .chain(std::iter::once(1.0))
        .collect();
    ts.sort_by(f64::total_cmp);
    ts.dedup();
    ts.windows(2)
        .filter(|w| w[1] > w[0])
        .map(|w| (lerp(a, b, w[0]), lerp(a, b, w[1])))
        .collect()
}

/// The points `step` to the left and to the right of a segment's middle;
/// None for a segment without length.
fn sides(p: P2, q: P2, step: f64) -> Option<(P2, P2)> {
    let d = sub(q, p);
    let len = d[0].hypot(d[1]);
    if len.is_nan() || len <= 0.0 {
        return None;
    }
    let m = lerp(p, q, 0.5);
    let n = [-d[1] / len * step, d[0] / len * step];
    Some(([m[0] + n[0], m[1] + n[1]], [m[0] - n[0], m[1] - n[1]]))
}

/// A reference's copies seen unturned: in the frame of its rotation about
/// its insertion point, where its copy in column `c` and row `r` lies at
/// `(c · column spacing, r · row spacing)` and what each shows within the
/// same box.
struct Frame {
    at: P2,
    sin: f64,
    cos: f64,
    /// The box of what the first copy shows, unturned.
    x: [f64; 2],
    y: [f64; 2],
    spacing: [f64; 2],
    counts: [u32; 2],
}

impl Frame {
    fn of(area: &ClipArea, insert: &Insert) -> Option<Frame> {
        let local = Rect::of_points(area.edges.iter().flatten().copied())?;
        let scaled = |lo: f64, hi: f64, s: f64| {
            let (a, b) = (lo * s, hi * s);
            [a.min(b), a.max(b)]
        };
        let (sin, cos) = insert.rotation.sin_cos();
        let frame = Frame {
            at: insert.at,
            sin,
            cos,
            x: scaled(local.min[0], local.max[0], insert.scale[0]),
            y: scaled(local.min[1], local.max[1], insert.scale[1]),
            spacing: [insert.column_spacing, insert.row_spacing],
            counts: [insert.columns.max(1), insert.rows.max(1)],
        };
        [frame.x, frame.y, frame.spacing, frame.at]
            .iter()
            .flatten()
            .all(|v| v.is_finite())
            .then_some(frame)
    }

    /// A point of the space in this frame.
    fn unturned(&self, p: P2) -> P2 {
        let d = sub(p, self.at);
        [
            self.cos * d[0] + self.sin * d[1],
            -self.sin * d[0] + self.cos * d[1],
        ]
    }

    /// The copy whose box is nearest to the point `u` of this frame.
    fn nearest(&self, u: P2) -> (u32, u32) {
        let index = |v: f64, bounds: [f64; 2], axis: usize| {
            let spacing = self.spacing[axis];
            let last = self.counts[axis] - 1;
            if spacing == 0.0 || last == 0 {
                return 0;
            }
            let k = ((v - (bounds[0] + bounds[1]) / 2.0) / spacing).round();
            k.clamp(0.0, f64::from(last)) as u32
        };
        (index(u[0], self.x, 0), index(u[1], self.y, 1))
    }

    /// The copies whose boxes meet the box `xs` by `ys` of this frame.
    fn copies(&self, xs: [f64; 2], ys: [f64; 2]) -> impl Iterator<Item = (u32, u32)> {
        let columns = self.range(xs[0] - self.x[1], xs[1] - self.x[0], 0);
        let rows = self.range(ys[0] - self.y[1], ys[1] - self.y[0], 1);
        columns.flat_map(move |c| rows.clone().map(move |r| (c, r)))
    }

    /// The indices `k` along an axis with `k · spacing` within `lo..hi`;
    /// of copies in one place (no spacing), the first only.
    fn range(&self, lo: f64, hi: f64, axis: usize) -> std::ops::Range<u32> {
        let spacing = self.spacing[axis];
        let last = self.counts[axis] - 1;
        if lo.is_nan() || hi.is_nan() || lo > hi {
            return 0..0;
        }
        if spacing == 0.0 || last == 0 {
            return if lo <= 0.0 && 0.0 <= hi { 0..1 } else { 0..0 };
        }
        let (a, b) = if spacing > 0.0 {
            (lo / spacing, hi / spacing)
        } else {
            (hi / spacing, lo / spacing)
        };
        let from = a.ceil().max(0.0);
        let to = b.floor().min(f64::from(last));
        if from > to {
            0..0
        } else {
            // `to` is at most `last`, one less than the count.
            (from as u32)..(to as u32 + 1)
        }
    }
}

#[cfg(test)]
mod tests;
