// SPDX-License-Identifier: MIT
//! Runs of lines and arcs walked by length: the points, tangents and
//! pieces the entries, tabs, leads, adaptive clearing and the rest
//! clean-up cut along, and the distances the gouge checks measure.

use std::f64::consts::{FRAC_PI_2, TAU};

use cavalier_contours::core::math::{Vector2, is_left, is_left_or_equal};
use cavalier_contours::polyline::{
    PlineSource, PlineVertex, Polyline, seg_fast_approx_bounding_box,
};
use cavalier_contours::shape_algorithms::Shape;
use cavalier_contours::static_aabb2d_index::{StaticAABB2DIndex, StaticAABB2DIndexBuilder};

use crate::geom::{Contour, Region, Segment};
use crate::toolpath::{PathBuilder, arc_sweep};

pub(crate) fn dist2(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn lerp(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// The length of a segment of an outline (an arc of at most a half
/// circle, or a line).
pub(crate) fn seg_length(s: &Segment) -> f64 {
    match s.arc {
        None => dist2(s.start, s.end),
        Some((c, ccw)) => dist2(s.start, c) * arc_sweep(s.start, s.end, c, ccw).abs(),
    }
}

fn reversed_seg(s: &Segment) -> Segment {
    Segment {
        start: s.end,
        end: s.start,
        arc: s.arc.map(|(c, ccw)| (c, !ccw)),
    }
}

/// The point `t` along a segment of length `len`.
fn seg_point(s: &Segment, len: f64, t: f64) -> [f64; 2] {
    if t <= 0.0 {
        return s.start;
    }
    if t >= len {
        return s.end;
    }
    match s.arc {
        None => lerp(s.start, s.end, t / len),
        Some((c, ccw)) => {
            let r = dist2(s.start, c);
            if r <= 0.0 {
                return s.start;
            }
            let a0 = (s.start[1] - c[1]).atan2(s.start[0] - c[0]);
            let a = if ccw { a0 + t / r } else { a0 - t / r };
            [c[0] + r * a.cos(), c[1] + r * a.sin()]
        }
    }
}

/// The unit tangent `t` along a segment, in its direction.
fn seg_tangent(s: &Segment, len: f64, t: f64) -> [f64; 2] {
    match s.arc {
        None => {
            if len <= 0.0 {
                return [1.0, 0.0];
            }
            [(s.end[0] - s.start[0]) / len, (s.end[1] - s.start[1]) / len]
        }
        Some((c, ccw)) => {
            let p = seg_point(s, len, t);
            let r = dist2(p, c);
            if r <= 0.0 {
                return [1.0, 0.0];
            }
            let u = [(p[0] - c[0]) / r, (p[1] - c[1]) / r];
            if ccw { [-u[1], u[0]] } else { [u[1], -u[0]] }
        }
    }
}

/// The distance from `p` to a segment.
pub(crate) fn seg_distance(s: &Segment, p: [f64; 2]) -> f64 {
    match s.arc {
        None => {
            let d = [s.end[0] - s.start[0], s.end[1] - s.start[1]];
            let len2 = d[0] * d[0] + d[1] * d[1];
            let t = if len2 > 0.0 {
                (((p[0] - s.start[0]) * d[0] + (p[1] - s.start[1]) * d[1]) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            dist2(p, lerp(s.start, s.end, t))
        }
        Some((c, ccw)) => {
            let r = dist2(s.start, c);
            let dp = dist2(p, c);
            if dp <= 1e-12 {
                return r;
            }
            let total = arc_sweep(s.start, s.end, c, ccw).abs();
            let a0 = (s.start[1] - c[1]).atan2(s.start[0] - c[0]);
            let ap = (p[1] - c[1]).atan2(p[0] - c[0]);
            let along = if ccw { ap - a0 } else { a0 - ap }.rem_euclid(TAU);
            if along <= total + 1e-12 {
                (dp - r).abs()
            } else {
                dist2(p, s.start).min(dist2(p, s.end))
            }
        }
    }
}

/// The distance from `p` to the nearest of the outlines.
pub(crate) fn distance_to(contours: &[Contour], p: [f64; 2]) -> f64 {
    contours
        .iter()
        .flat_map(|c| c.segments())
        .map(|s| seg_distance(&s, p))
        .fold(f64::INFINITY, f64::min)
}

/// The point of a segment nearest `p`, with the segment's unit direction
/// there (at an end of an arc, the direction at that end).
fn seg_nearest(s: &Segment, p: [f64; 2]) -> ([f64; 2], [f64; 2]) {
    let len = seg_length(s);
    match s.arc {
        None => {
            let d = [s.end[0] - s.start[0], s.end[1] - s.start[1]];
            let len2 = d[0] * d[0] + d[1] * d[1];
            let t = if len2 > 0.0 {
                (((p[0] - s.start[0]) * d[0] + (p[1] - s.start[1]) * d[1]) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (lerp(s.start, s.end, t), seg_tangent(s, len, 0.0))
        }
        Some((c, ccw)) => {
            let r = dist2(s.start, c);
            let dp = dist2(p, c);
            let total = arc_sweep(s.start, s.end, c, ccw).abs();
            let a0 = (s.start[1] - c[1]).atan2(s.start[0] - c[0]);
            let ap = (p[1] - c[1]).atan2(p[0] - c[0]);
            let along = if ccw { ap - a0 } else { a0 - ap }.rem_euclid(TAU);
            if dp > 1e-12 && r > 0.0 && along <= total + 1e-12 {
                let u = [(p[0] - c[0]) / dp, (p[1] - c[1]) / dp];
                let q = [c[0] + r * u[0], c[1] + r * u[1]];
                (q, if ccw { [-u[1], u[0]] } else { [u[1], -u[0]] })
            } else if dist2(p, s.start) <= dist2(p, s.end) {
                (s.start, seg_tangent(s, len, 0.0))
            } else {
                (s.end, seg_tangent(s, len, len))
            }
        }
    }
}

/// The distance from `p` to an outline and which side of it `p` lies on,
/// by the outline's direction at its nearest point: the cross product of
/// that direction and the way to `p`, positive on the left of the
/// outline's run, negative on its right, zero on it or straight on beyond
/// an open end. `None` for an outline without segments.
pub(crate) fn side_of(c: &Contour, p: [f64; 2]) -> Option<(f64, f64)> {
    let mut best: Option<(f64, f64)> = None;
    for s in c.segments() {
        let (q, t) = seg_nearest(&s, p);
        let dist = dist2(p, q);
        let cross = t[0] * (p[1] - q[1]) - t[1] * (p[0] - q[0]);
        match best {
            Some((b, _)) if b <= dist => {}
            _ => best = Some((dist, cross)),
        }
    }
    best
}

/// The distance from `p` to the nearest outline of a region.
pub(crate) fn region_distance(region: &Region, p: [f64; 2]) -> f64 {
    distance_to(std::slice::from_ref(&region.outer), p).min(distance_to(&region.islands, p))
}

/// Whether `p` is inside a region's outer outline and outside its islands.
pub(crate) fn inside_region(region: &Region, p: [f64; 2]) -> bool {
    region.outer.contains(p) && !region.islands.iter().any(|i| i.contains(p))
}

/// An area bounded by polylines: inside more of the outer ones than of the
/// holes, so that an outer one inside a hole counts (a pocket closed in by
/// islands whose rings meet, inside the hole their rings make, mitcad#5918).
/// Containment by winding numbers ([`Winding`]), without converting the
/// outlines again for every point.
pub(crate) struct Area {
    outers: Vec<Winding>,
    holes: Vec<Winding>,
}

impl Area {
    pub(crate) fn of_shape(s: &Shape<f64>) -> Area {
        Area {
            outers: s
                .ccw_plines
                .iter()
                .filter(|p| p.polyline.vertex_count() > 1)
                .map(|p| Winding::new(p.polyline.clone()))
                .collect(),
            holes: s
                .cw_plines
                .iter()
                .filter(|p| p.polyline.vertex_count() > 1)
                .map(|p| Winding::new(p.polyline.clone()))
                .collect(),
        }
    }

    pub(crate) fn of_region(r: &Region) -> Area {
        Area {
            outers: vec![Winding::new(r.outer.to_pline())],
            holes: r
                .islands
                .iter()
                .map(|i| Winding::new(i.to_pline()))
                .collect(),
        }
    }

    pub(crate) fn contains(&self, p: [f64; 2]) -> bool {
        let round = |loops: &[Winding]| loops.iter().filter(|l| l.number(p) != 0).count();
        round(&self.outers) > round(&self.holes)
    }

    /// The corners of the box round the outer outlines.
    pub(crate) fn bounds(&self) -> Option<([f64; 2], [f64; 2])> {
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        for o in &self.outers {
            if let Some(e) = o.pline.extents() {
                min = [min[0].min(e.min_x), min[1].min(e.min_y)];
                max = [max[0].max(e.max_x), max[1].max(e.max_y)];
            }
        }
        min[0].is_finite().then_some((min, max))
    }
}

/// The most bands a [`Winding`] sorts its pieces into.
const MAX_BANDS: usize = 4096;

/// A closed polyline's winding number round a point, as
/// [`PlineSource::winding_number`] gives it, but with the polyline's
/// pieces sorted into bands across `y` (mitcad#5987): only the pieces whose
/// height reaches the point's can add to it, so a point is tried against
/// those of its band, not against every piece. Adaptive clearing asks it
/// for every node of grids of a million nodes or more; round islands drawn
/// in thousands of arcs made each node cost thousands of pieces.
pub(crate) struct Winding {
    pline: Polyline<f64>,
    /// The lowest and highest any piece reaches (with a hair of slack).
    y0: f64,
    y1: f64,
    /// The height of a band; 0 with one band.
    band: f64,
    bands: usize,
    /// Each band's pieces: `pieces[starts[k]..starts[k + 1]]`.
    starts: Vec<u32>,
    pieces: Vec<u32>,
}

impl Winding {
    pub(crate) fn new(pline: Polyline<f64>) -> Winding {
        let n = if pline.is_closed() && pline.vertex_count() >= 2 {
            pline.segment_count()
        } else {
            0
        };
        // Each piece's reach in y (an arc's by its chord and sagitta, never
        // less than the arc's own), with a hair of slack for rounding: a
        // piece adds to the winding number only where the point's height
        // is within it.
        let ranges: Vec<(f64, f64)> = (0..n)
            .map(|i| {
                let b = seg_fast_approx_bounding_box(
                    pline.at(i),
                    pline.at(pline.next_wrapping_index(i)),
                );
                let slack = 1e-9 * (1.0 + b.min_y.abs().max(b.max_y.abs()));
                (b.min_y - slack, b.max_y + slack)
            })
            .collect();
        let y0 = ranges.iter().map(|r| r.0).fold(f64::INFINITY, f64::min);
        let y1 = ranges.iter().map(|r| r.1).fold(f64::NEG_INFINITY, f64::max);
        let mut w = Winding {
            pline,
            y0,
            y1,
            band: 0.0,
            bands: 1,
            starts: Vec::new(),
            pieces: Vec::new(),
        };
        // As many bands as half the pieces, fewer where long pieces would
        // stand in too many of them.
        let mut bands = (n / 2).clamp(1, MAX_BANDS);
        while bands > 1 {
            let band = (y1 - y0) / bands as f64;
            if band.is_nan() || band <= 0.0 || band.is_infinite() {
                bands = 1;
                break;
            }
            w.band = band;
            w.bands = bands;
            let total: usize = ranges
                .iter()
                .map(|r| w.band_of(r.1) - w.band_of(r.0) + 1)
                .sum();
            if total <= 8 * n {
                break;
            }
            bands /= 2;
        }
        if bands == 1 {
            w.band = 0.0;
            w.bands = 1;
        }
        let mut counts = vec![0u32; w.bands + 1];
        for r in &ranges {
            for c in &mut counts[w.band_of(r.0) + 1..=w.band_of(r.1) + 1] {
                *c += 1;
            }
        }
        let mut sum = 0;
        for c in &mut counts {
            sum += *c;
            *c = sum;
        }
        let mut next = counts.clone();
        let mut pieces = vec![0u32; sum as usize];
        for (i, r) in ranges.iter().enumerate() {
            for slot in &mut next[w.band_of(r.0)..=w.band_of(r.1)] {
                pieces[*slot as usize] = i as u32;
                *slot += 1;
            }
        }
        w.starts = counts;
        w.pieces = pieces;
        w
    }

    /// The band of the height `y` (the bands' ends clamped to the first
    /// and the last); the same rounding for the pieces and the points.
    fn band_of(&self, y: f64) -> usize {
        if self.bands <= 1 {
            return 0;
        }
        let k = ((y - self.y0) / self.band).floor();
        if k <= 0.0 {
            0
        } else {
            (k as usize).min(self.bands - 1)
        }
    }

    /// The winding number of the polyline round `p` (0 for an open one).
    pub(crate) fn number(&self, p: [f64; 2]) -> i32 {
        if self.pieces.is_empty() || !(self.y0..=self.y1).contains(&p[1]) {
            return 0;
        }
        let k = self.band_of(p[1]);
        let v = Vector2::new(p[0], p[1]);
        self.pieces[self.starts[k] as usize..self.starts[k + 1] as usize]
            .iter()
            .map(|&i| {
                let i = i as usize;
                piece_winding(
                    self.pline.at(i),
                    self.pline.at(self.pline.next_wrapping_index(i)),
                    v,
                )
            })
            .sum()
    }
}

/// What the piece from `v1` to `v2` adds to the winding number round
/// `point`: the rule [`PlineSource::winding_number`] of cavalier_contours
/// (MIT or Apache-2.0) sums over every piece, piece by piece, so that
/// [`Winding`] gives the same number from the pieces of one band.
fn piece_winding(v1: PlineVertex<f64>, v2: PlineVertex<f64>, point: Vector2<f64>) -> i32 {
    if v1.bulge_is_zero() {
        if v1.y <= point.y {
            if v2.y > point.y && is_left(v1.pos(), v2.pos(), point) {
                return 1;
            }
        } else if v2.y <= point.y && !is_left(v1.pos(), v2.pos(), point) {
            return -1;
        }
        return 0;
    }
    let is_ccw = v1.bulge_is_pos();
    let point_is_left = if is_ccw {
        is_left(v1.pos(), v2.pos(), point)
    } else {
        is_left_or_equal(v1.pos(), v2.pos(), point)
    };
    let point_inside_circle = || {
        let dx = v2.x - v1.x;
        let dy = v2.y - v1.y;
        let b = v1.bulge;
        let b2 = b * b;
        let offset = 1.0 - b2;
        let scale = 2.0 * b;
        let x = scale * (2.0 * point.x - v1.x - v2.x) + dy * offset;
        let y = scale * (2.0 * point.y - v1.y - v2.y) - dx * offset;
        let r = 1.0 + b2;
        x * x + y * y < (dx * dx + dy * dy) * r * r
    };
    if v1.y <= point.y {
        if v2.y > point.y {
            // Up across the chord.
            if is_ccw {
                if point_is_left || point_inside_circle() {
                    return 1;
                }
            } else if point_is_left && !point_inside_circle() {
                return 1;
            }
        } else if is_ccw
            && !point_is_left
            && v2.x < point.x
            && point.x < v1.x
            && point_inside_circle()
        {
            // The chord below, the point in the arc's sector.
            return 1;
        } else if !is_ccw
            && point_is_left
            && v1.x < point.x
            && point.x < v2.x
            && point_inside_circle()
        {
            return -1;
        }
    } else if v2.y <= point.y {
        // Down across the chord.
        if is_ccw {
            if !point_is_left && !point_inside_circle() {
                return -1;
            }
        } else if !point_is_left || point_inside_circle() {
            return -1;
        }
    } else if is_ccw && !point_is_left && v1.x < point.x && point.x < v2.x && point_inside_circle()
    {
        // The chord above, the point in the arc's sector.
        return 1;
    } else if !is_ccw && point_is_left && v2.x < point.x && point.x < v1.x && point_inside_circle()
    {
        return -1;
    }
    0
}

/// The box round a segment: a line's ends, an arc's ends and the points
/// of its circle farthest along each axis that it passes, with a hair of
/// slack for rounding.
pub(crate) fn seg_bounds(s: &Segment) -> ([f64; 2], [f64; 2]) {
    let mut lo = [s.start[0].min(s.end[0]), s.start[1].min(s.end[1])];
    let mut hi = [s.start[0].max(s.end[0]), s.start[1].max(s.end[1])];
    if let Some((c, ccw)) = s.arc {
        let r = dist2(s.start, c);
        let total = arc_sweep(s.start, s.end, c, ccw).abs();
        let a0 = (s.start[1] - c[1]).atan2(s.start[0] - c[0]);
        for (k, q) in [
            [c[0] + r, c[1]],
            [c[0], c[1] + r],
            [c[0] - r, c[1]],
            [c[0], c[1] - r],
        ]
        .into_iter()
        .enumerate()
        {
            let a = k as f64 * FRAC_PI_2;
            let along = if ccw { a - a0 } else { a0 - a }.rem_euclid(TAU);
            if along <= total + 1e-9 {
                lo = [lo[0].min(q[0]), lo[1].min(q[1])];
                hi = [hi[0].max(q[0]), hi[1].max(q[1])];
            }
        }
    }
    let slack = 1e-9
        * (1.0
            + lo[0]
                .abs()
                .max(lo[1].abs())
                .max(hi[0].abs())
                .max(hi[1].abs()));
    (
        [lo[0] - slack, lo[1] - slack],
        [hi[0] + slack, hi[1] + slack],
    )
}

/// A region's outlines indexed for the questions asked of them point by
/// point (mitcad#5987): whether a point is inside the region
/// ([`inside_region`]) and how far it is from the outlines
/// ([`region_distance`]), the same answers in time that grows with the
/// pieces near the point rather than with all of them.
pub(crate) struct RegionIndex {
    outer: Winding,
    islands: Vec<Winding>,
    walls: Outlines,
}

impl RegionIndex {
    pub(crate) fn of(region: &Region) -> RegionIndex {
        RegionIndex {
            outer: Winding::new(region.outer.to_pline()),
            islands: region
                .islands
                .iter()
                .map(|i| Winding::new(i.to_pline()))
                .collect(),
            walls: Outlines::of(std::iter::once(&region.outer).chain(region.islands.iter())),
        }
    }

    /// Whether `p` is inside the outer outline and outside the islands
    /// ([`inside_region`]).
    pub(crate) fn inside(&self, p: [f64; 2]) -> bool {
        self.outer.number(p) != 0 && !self.islands.iter().any(|i| i.number(p) != 0)
    }

    /// The distance from `p` to the nearest outline ([`region_distance`]).
    pub(crate) fn distance(&self, p: [f64; 2]) -> f64 {
        self.walls.distance(p)
    }

    /// Whether `p` is at least `need` from every outline
    /// (`region_distance(p) >= need`).
    pub(crate) fn at_least(&self, p: [f64; 2], need: f64) -> bool {
        self.walls.at_least(p, need)
    }
}

/// Outlines' segments indexed by their boxes ([`seg_bounds`]) for the
/// distance from a point (mitcad#5987): the same as [`distance_to`] gives,
/// from the segments near the point.
pub(crate) struct Outlines {
    segments: Vec<Segment>,
    index: Option<StaticAABB2DIndex<f64>>,
    /// The box round every segment.
    lo: [f64; 2],
    hi: [f64; 2],
}

impl Outlines {
    pub(crate) fn of<'a>(contours: impl IntoIterator<Item = &'a Contour>) -> Outlines {
        let segments: Vec<Segment> = contours.into_iter().flat_map(|c| c.segments()).collect();
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        let mut builder = StaticAABB2DIndexBuilder::new(segments.len());
        for s in &segments {
            let (a, b) = seg_bounds(s);
            builder.add(a[0], a[1], b[0], b[1]);
            lo = [lo[0].min(a[0]), lo[1].min(a[1])];
            hi = [hi[0].max(b[0]), hi[1].max(b[1])];
        }
        Outlines {
            index: builder.build().ok(),
            segments,
            lo,
            hi,
        }
    }

    /// The least distance from `p` to the segments whose boxes come
    /// within `reach` of it (all of them without an index).
    fn least_within(&self, p: [f64; 2], reach: f64) -> f64 {
        let near = |i: usize| seg_distance(&self.segments[i], p);
        match &self.index {
            Some(index) => index
                .query(p[0] - reach, p[1] - reach, p[0] + reach, p[1] + reach)
                .into_iter()
                .map(near)
                .fold(f64::INFINITY, f64::min),
            None => (0..self.segments.len())
                .map(near)
                .fold(f64::INFINITY, f64::min),
        }
    }

    /// The distance from `p` to the nearest outline ([`distance_to`]):
    /// looked for in a box round `p` that grows until a segment within it
    /// is found or it holds them all.
    pub(crate) fn distance(&self, p: [f64; 2]) -> f64 {
        if self.segments.is_empty() {
            return f64::INFINITY;
        }
        let all = (p[0] - self.lo[0])
            .abs()
            .max((p[0] - self.hi[0]).abs())
            .max((p[1] - self.lo[1]).abs())
            .max((p[1] - self.hi[1]).abs());
        let mut reach = ((self.hi[0] - self.lo[0]).max(self.hi[1] - self.lo[1]) / 64.0).max(1e-3);
        loop {
            let now = reach.min(all);
            let found = self.least_within(p, now);
            if found <= now || now >= all {
                return found;
            }
            reach *= 4.0;
        }
    }

    /// Whether `p` is at least `need` from every outline
    /// (`distance_to(p) >= need`).
    pub(crate) fn at_least(&self, p: [f64; 2], need: f64) -> bool {
        if need.is_nan() {
            return false;
        }
        if self.segments.is_empty() {
            return true;
        }
        let near = |i: usize| seg_distance(&self.segments[i], p) < need;
        match &self.index {
            Some(index) if need.is_finite() && need > 0.0 => !index
                .query(p[0] - need, p[1] - need, p[0] + need, p[1] + need)
                .into_iter()
                .any(near),
            _ => !(0..self.segments.len()).any(near),
        }
    }
}

/// A run of lines and arcs with the length of each.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Path {
    pub segs: Vec<Segment>,
    pub lens: Vec<f64>,
}

impl Path {
    /// The segments of an outline (closed ones round to the start again).
    pub(crate) fn of(c: &Contour) -> Path {
        let mut p = Path::default();
        for s in c.segments() {
            p.push(s, seg_length(&s));
        }
        p
    }

    /// Straight lines through the points.
    pub(crate) fn polyline(points: &[[f64; 2]]) -> Path {
        let mut p = Path::default();
        for w in points.windows(2) {
            p.line(w[0], w[1]);
        }
        p
    }

    pub(crate) fn line(&mut self, a: [f64; 2], b: [f64; 2]) {
        self.push(
            Segment {
                start: a,
                end: b,
                arc: None,
            },
            dist2(a, b),
        );
    }

    /// An arc from `a` to `b` about `c` (no more than a whole turn less a
    /// hair).
    pub(crate) fn arc(&mut self, a: [f64; 2], b: [f64; 2], c: [f64; 2], ccw: bool) {
        let s = Segment {
            start: a,
            end: b,
            arc: Some((c, ccw)),
        };
        self.push(s, seg_length(&s));
    }

    /// Adds a segment, leaving out ones too short to matter.
    pub(crate) fn push(&mut self, s: Segment, len: f64) {
        if len > 1e-9 {
            self.segs.push(s);
            self.lens.push(len);
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.segs.is_empty()
    }

    pub(crate) fn length(&self) -> f64 {
        self.lens.iter().sum()
    }

    pub(crate) fn start(&self) -> Option<[f64; 2]> {
        self.segs.first().map(|s| s.start)
    }

    pub(crate) fn end(&self) -> Option<[f64; 2]> {
        self.segs.last().map(|s| s.end)
    }

    /// The segment at `t` along the path and `t` within it.
    fn locate(&self, t: f64) -> Option<(usize, f64)> {
        let mut acc = 0.0;
        for (i, &l) in self.lens.iter().enumerate() {
            if t <= acc + l || i + 1 == self.lens.len() {
                return Some((i, (t - acc).clamp(0.0, l)));
            }
            acc += l;
        }
        None
    }

    pub(crate) fn point_at(&self, t: f64) -> Option<[f64; 2]> {
        self.locate(t)
            .map(|(i, u)| seg_point(&self.segs[i], self.lens[i], u))
    }

    /// The unit tangent at `t` along the path, in its direction.
    pub(crate) fn tangent_at(&self, t: f64) -> [f64; 2] {
        match self.locate(t) {
            Some((i, u)) => seg_tangent(&self.segs[i], self.lens[i], u),
            None => [1.0, 0.0],
        }
    }

    /// The piece from `t0` to `t1` along the path.
    pub(crate) fn slice(&self, t0: f64, t1: f64) -> Path {
        let mut out = Path::default();
        let mut acc = 0.0;
        for (s, &l) in self.segs.iter().zip(&self.lens) {
            let a = (t0 - acc).max(0.0);
            let b = (t1 - acc).min(l);
            if b - a > 1e-9 {
                if a <= 0.0 && b >= l {
                    out.push(*s, l);
                } else {
                    let piece = Segment {
                        start: seg_point(s, l, a),
                        end: seg_point(s, l, b),
                        arc: s.arc,
                    };
                    out.push(piece, b - a);
                }
            }
            acc += l;
            if acc >= t1 {
                break;
            }
        }
        out
    }

    pub(crate) fn reversed(&self) -> Path {
        Path {
            segs: self.segs.iter().rev().map(reversed_seg).collect(),
            lens: self.lens.iter().rev().copied().collect(),
        }
    }

    /// This path followed by `other`.
    pub(crate) fn joined(&self, other: &Path) -> Path {
        let mut p = self.clone();
        p.segs.extend_from_slice(&other.segs);
        p.lens.extend_from_slice(&other.lens);
        p
    }

    /// Points along the path no farther apart than `step`, its start and
    /// end included.
    pub(crate) fn samples(&self, step: f64) -> Vec<[f64; 2]> {
        let total = self.length();
        let Some(start) = self.start() else {
            return Vec::new();
        };
        let n = ((total / step.max(1e-6)).ceil() as usize).clamp(1, 100_000);
        let mut out = vec![start];
        for i in 1..=n {
            if let Some(p) = self.point_at(total * i as f64 / n as f64) {
                out.push(p);
            }
        }
        out
    }

    /// Cuts along the path from its start (where the tool is), Z going
    /// from `z0` to `z1` in proportion to the length. An arc too short to
    /// write as one (its end the same as its start to the program's
    /// digits) is cut as a line ([`PathBuilder::segment`]).
    pub(crate) fn cut(&self, b: &mut PathBuilder, z0: f64, z1: f64, feed: f64) {
        let total = self.length();
        let mut acc = 0.0;
        let n = self.segs.len();
        for (i, (s, &l)) in self.segs.iter().zip(&self.lens).enumerate() {
            acc += l;
            let z = if i + 1 == n || total <= 0.0 {
                z1
            } else {
                z0 + (z1 - z0) * acc / total
            };
            b.segment(s, [s.end[0], s.end[1], z], feed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slice_of_a_circle_keeps_its_arcs_and_length() {
        let c = Contour::circle([0.0, 0.0], 10.0);
        let p = Path::of(&c);
        assert!((p.length() - TAU * 10.0).abs() < 1e-9);
        let quarter = p.slice(0.0, TAU * 10.0 / 4.0);
        assert_eq!(quarter.segs.len(), 1);
        let end = quarter.end().unwrap();
        assert!(end[0].abs() < 1e-9 && (end[1] - 10.0).abs() < 1e-9);
        let t = p.tangent_at(0.0);
        assert!(t[0].abs() < 1e-12 && (t[1] - 1.0).abs() < 1e-12);
        let back = quarter.reversed();
        assert_eq!(back.start(), quarter.end());
        assert!((back.length() - quarter.length()).abs() < 1e-12);
    }

    #[test]
    fn distances_to_lines_and_arcs() {
        let c = Contour::circle([0.0, 0.0], 10.0);
        assert!((distance_to(std::slice::from_ref(&c), [3.0, 4.0]) - 5.0).abs() < 1e-12);
        let r = Contour::rectangle([0.0, 0.0], [10.0, 10.0]);
        assert!((distance_to(std::slice::from_ref(&r), [15.0, 5.0]) - 5.0).abs() < 1e-12);
        assert!((distance_to(std::slice::from_ref(&r), [13.0, 14.0]) - 5.0).abs() < 1e-12);
        let half = Segment {
            start: [10.0, 0.0],
            end: [-10.0, 0.0],
            arc: Some(([0.0, 0.0], true)),
        };
        // Below the upper half circle its ends are nearest.
        assert!((seg_distance(&half, [0.0, -10.0]) - 200f64.sqrt()).abs() < 1e-12);
    }

    /// The winding numbers by bands, the region's inside and its distances
    /// by the index (mitcad#5987) give what the whole outlines give: on a
    /// circle of arcs either way round, a circle of straight pieces and a
    /// rectangle round both, at points across the region, on the arcs'
    /// ends and a hair off them.
    #[test]
    fn indexed_windings_and_distances_are_the_outlines_own() {
        use crate::geom::Vertex;
        let arcs = |center: [f64; 2], r: f64, n: usize| {
            let sweep = TAU / n as f64;
            let bulge = (sweep / 4.0).tan();
            Contour::closed(
                (0..n)
                    .map(|k| {
                        let a = sweep * k as f64;
                        Vertex::new(center[0] + r * a.cos(), center[1] + r * a.sin(), bulge)
                    })
                    .collect(),
            )
        };
        let polygon = |center: [f64; 2], r: f64, n: usize| {
            let points: Vec<[f64; 2]> = (0..n)
                .map(|k| {
                    let a = TAU * k as f64 / n as f64;
                    [center[0] + r * a.cos(), center[1] + r * a.sin()]
                })
                .collect();
            Contour::polygon(&points)
        };
        let round = arcs([0.0, 0.0], 5.0, 600);
        let flat = polygon([11.0, 0.0], 4.0, 500);
        let outer = Contour::rectangle([-12.0, -8.0], [20.0, 8.0]);
        let mut points: Vec<[f64; 2]> = Vec::new();
        for i in 0..118 {
            for j in 0..63 {
                points.push([-13.0 + 0.29 * i as f64, -9.0 + 0.29 * j as f64]);
            }
        }
        for c in [&round, &flat] {
            for v in &c.vertices {
                for lift in [0.0, 1e-7, -1e-7] {
                    points.push([v.x, v.y + lift]);
                }
            }
        }
        for c in [&round, &round.reversed(), &flat, &outer] {
            let pline = c.to_pline();
            let banded = Winding::new(pline.clone());
            for &p in &points {
                assert_eq!(
                    banded.number(p),
                    pline.winding_number(Vector2::new(p[0], p[1])),
                    "at {p:?}"
                );
            }
        }
        let region = Region::new(outer, vec![round, flat]);
        let index = RegionIndex::of(&region);
        for &p in &points {
            assert_eq!(index.inside(p), inside_region(&region, p), "at {p:?}");
            let d = region_distance(&region, p);
            assert_eq!(index.distance(p), d, "at {p:?}");
            for need in [0.5, 1.0, 3.0] {
                assert_eq!(index.at_least(p, need), d >= need, "{need} at {p:?}");
            }
        }
    }
}
