// SPDX-License-Identifier: MIT
//! Runs of lines and arcs walked by length: the points, tangents and
//! pieces the entries, tabs, leads, adaptive clearing and the rest
//! clean-up cut along, and the distances the gouge checks measure.

use std::f64::consts::{FRAC_PI_2, TAU};

use cavalier_contours::core::math::{Vector2, is_left, is_left_or_equal};
use cavalier_contours::polyline::{
    PlineOrientation, PlineSource, PlineVertex, Polyline, seg_fast_approx_bounding_box,
};
use cavalier_contours::shape_algorithms::Shape;
use cavalier_contours::static_aabb2d_index::{StaticAABB2DIndex, StaticAABB2DIndexBuilder};

use crate::geom::{Contour, Region, Segment};
use crate::toolpath::{PathBuilder, arc_sweep};

pub(crate) fn dist2(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

pub(crate) fn lerp(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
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
pub(crate) fn seg_point(s: &Segment, len: f64, t: f64) -> [f64; 2] {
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

/// The least distance between the straight piece `way` and a segment: 0
/// where they cross, else at an end of one of them, or where the way passes
/// an arc's center nearest.
fn line_distance(way: &Segment, s: &Segment) -> f64 {
    let (a, b) = (way.start, way.end);
    let d = [b[0] - a[0], b[1] - a[1]];
    let ends = seg_distance(s, a)
        .min(seg_distance(s, b))
        .min(seg_distance(way, s.start))
        .min(seg_distance(way, s.end));
    // The way's places (0 to 1 along it) that may be nearer than its ends.
    let mut inner = [f64::NAN; 3];
    match s.arc {
        None => {
            let e = [s.end[0] - s.start[0], s.end[1] - s.start[1]];
            let across = d[0] * e[1] - d[1] * e[0];
            let to = [s.start[0] - a[0], s.start[1] - a[1]];
            let (t, u) = (
                (to[0] * e[1] - to[1] * e[0]) / across,
                (to[0] * d[1] - to[1] * d[0]) / across,
            );
            if (0.0..=1.0).contains(&u) {
                inner[0] = t;
            }
        }
        Some((c, _)) => {
            let long = d[0] * d[0] + d[1] * d[1];
            let foot = ((c[0] - a[0]) * d[0] + (c[1] - a[1]) * d[1]) / long;
            let off = dist2(lerp(a, b, foot), c);
            let half = ((dist2(s.start, c).powi(2) - off * off) / long).sqrt();
            inner = [foot, foot - half, foot + half];
        }
    }
    inner
        .into_iter()
        .filter(|t| (0.0..=1.0).contains(t))
        .map(|t| seg_distance(s, lerp(a, b, t)))
        .fold(ends, f64::min)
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

/// How far along a segment of length `len` its point `q` lies.
fn seg_along(s: &Segment, len: f64, q: [f64; 2]) -> f64 {
    match s.arc {
        None => dist2(s.start, q).min(len),
        Some(_) if dist2(s.start, q) <= 1e-9 => 0.0,
        Some(_) if dist2(s.end, q) <= 1e-9 => len,
        Some((c, ccw)) => {
            let a0 = (s.start[1] - c[1]).atan2(s.start[0] - c[0]);
            let a = (q[1] - c[1]).atan2(q[0] - c[0]);
            let turned = if ccw { a - a0 } else { a0 - a }.rem_euclid(TAU);
            (turned * dist2(s.start, c)).min(len)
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

/// A region's outlines made ready to be asked about many points: the same
/// answers as [`inside_region`] and [`region_distance`], without making the
/// outlines again for each.
pub(crate) struct Edges {
    area: Area,
    closed: bool,
    near: Near,
}

/// The squares of a grid over many boxes, each with the boxes that reach
/// into it: which ones to look at near a point, without going through all
/// of them (a 3D level's outline has thousands of pieces).
struct Squares {
    lo: [f64; 2],
    side: f64,
    nx: usize,
    ny: usize,
    /// Where each square's boxes begin in `which`, and the end.
    from: Vec<u32>,
    which: Vec<u32>,
}

impl Squares {
    /// Fewer boxes than this are as quick to go through.
    const FEW: usize = 48;
    const SLACK: f64 = 1e-6;

    /// None for few boxes, or where most of them reach over most squares.
    fn of(boxes: &[[f64; 4]]) -> Option<Squares> {
        let n = boxes.len();
        if n < Squares::FEW {
            return None;
        }
        let mut b = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for q in boxes {
            b = [
                b[0].min(q[0]),
                b[1].min(q[1]),
                b[2].max(q[2]),
                b[3].max(q[3]),
            ];
        }
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        if !(w.is_finite() && h.is_finite() && w.max(h) > 1e-3) {
            return None;
        }
        let across = (2.0 * (n as f64).sqrt()).clamp(16.0, 128.0);
        let side = w.max(h) / across;
        let lo = [b[0] - 2.0 * Squares::SLACK, b[1] - 2.0 * Squares::SLACK];
        let nx = (w / side) as usize + 2;
        let ny = (h / side) as usize + 2;
        let mut of = Squares {
            lo,
            side,
            nx,
            ny,
            from: vec![0; nx * ny + 1],
            which: Vec::new(),
        };
        let spans: Vec<[usize; 4]> = boxes.iter().map(|q| of.span(q, Squares::SLACK)).collect();
        let total: usize = spans
            .iter()
            .map(|s| (s[1] + 1 - s[0]) * (s[3] + 1 - s[2]))
            .sum();
        if total > 32 * n + 4 * nx * ny {
            return None;
        }
        for s in &spans {
            for j in s[2]..=s[3] {
                for i in s[0]..=s[1] {
                    of.from[j * nx + i + 1] += 1;
                }
            }
        }
        for k in 0..nx * ny {
            of.from[k + 1] += of.from[k];
        }
        let mut next = of.from.clone();
        of.which = vec![0; total];
        for (n, s) in spans.iter().enumerate() {
            for j in s[2]..=s[3] {
                for i in s[0]..=s[1] {
                    let at = &mut next[j * nx + i];
                    of.which[*at as usize] = n as u32;
                    *at += 1;
                }
            }
        }
        Some(of)
    }

    /// The columns and rows (`[i0, i1, j0, j1]`, both ends included) a box
    /// grown by `by` reaches into.
    fn span(&self, b: &[f64; 4], by: f64) -> [usize; 4] {
        let at = |v: f64, a: usize, n: usize| {
            (((v - self.lo[a]) / self.side).floor().max(0.0) as usize).min(n - 1)
        };
        [
            at(b[0] - by, 0, self.nx),
            at(b[2] + by, 0, self.nx),
            at(b[1] - by, 1, self.ny),
            at(b[3] + by, 1, self.ny),
        ]
    }

    /// The squares the straight way from `a` to `b` comes within `by` of, as
    /// a column and its first and last row: of a long way aslant those along
    /// it, not all of the box round it.
    fn along(
        &self,
        a: [f64; 2],
        b: [f64; 2],
        by: f64,
    ) -> impl Iterator<Item = (usize, usize, usize)> {
        let d = [b[0] - a[0], b[1] - a[1]];
        let [i0, i1, ..] = self.span(&[a[0].min(b[0]), a[1], a[0].max(b[0]), a[1]], by);
        (i0..=i1).map(move |i| {
            // The way's stretch that comes that near to the column.
            let left = self.lo[0] + i as f64 * self.side;
            let (y0, y1) = if d[0] == 0.0 {
                (a[1], b[1])
            } else {
                let at = |x: f64| a[1] + ((x - a[0]) / d[0]).clamp(0.0, 1.0) * d[1];
                (at(left - by), at(left + self.side + by))
            };
            let [.., j0, j1] = self.span(&[left, y0.min(y1), left, y0.max(y1)], by);
            (i, j0, j1)
        })
    }

    /// The square `p` lies in, if in any.
    fn square(&self, p: [f64; 2]) -> Option<(usize, usize)> {
        let i = ((p[0] - self.lo[0]) / self.side).floor();
        let j = ((p[1] - self.lo[1]) / self.side).floor();
        (i >= 0.0 && j >= 0.0 && i < self.nx as f64 && j < self.ny as f64)
            .then_some((i as usize, j as usize))
    }

    fn boxes(&self, i: usize, j: usize) -> &[u32] {
        let n = j * self.nx + i;
        &self.which[self.from[n] as usize..self.from[n + 1] as usize]
    }
}

/// Outlines' segments, each with the box round it (of an arc: round its
/// whole circle).
pub(crate) struct Near {
    segs: Vec<(Segment, [f64; 4])>,
    squares: Option<Squares>,
}

/// The box round a segment (of an arc: round its whole circle).
fn seg_box(s: &Segment) -> [f64; 4] {
    match s.arc {
        None => [
            s.start[0].min(s.end[0]),
            s.start[1].min(s.end[1]),
            s.start[0].max(s.end[0]),
            s.start[1].max(s.end[1]),
        ],
        Some((c, _)) => {
            let r = dist2(s.start, c).max(dist2(s.end, c));
            [c[0] - r, c[1] - r, c[0] + r, c[1] + r]
        }
    }
}

impl Near {
    pub(crate) fn of<'a>(contours: impl IntoIterator<Item = &'a Contour>) -> Near {
        let segs: Vec<(Segment, [f64; 4])> = contours
            .into_iter()
            .flat_map(|c| c.segments())
            .map(|s| (s, seg_box(&s)))
            .collect();
        let boxes: Vec<[f64; 4]> = segs.iter().map(|s| s.1).collect();
        Near {
            segs,
            squares: Squares::of(&boxes),
        }
    }

    /// The least the distance from `p` to what lies in box `b` can be.
    fn least(b: &[f64; 4], p: [f64; 2]) -> f64 {
        let dx = (b[0] - p[0]).max(p[0] - b[2]).max(0.0);
        let dy = (b[1] - p[1]).max(p[1] - b[3]).max(0.0);
        dx.hypot(dy) - 1e-9
    }

    /// The distance from `p` to the nearest segment.
    pub(crate) fn distance(&self, p: [f64; 2]) -> f64 {
        let nearer = |d: f64, (s, b): &(Segment, [f64; 4])| {
            if Near::least(b, p) > d {
                d
            } else {
                d.min(seg_distance(s, p))
            }
        };
        let Some((sq, (ci, cj))) = self.squares.as_ref().and_then(|q| Some((q, q.square(p)?)))
        else {
            return self.segs.iter().fold(f64::INFINITY, nearer);
        };
        // Ring by ring of squares out from the point's own, until all that
        // is farther out is farther than the nearest found.
        let mut d = f64::INFINITY;
        for k in 0..sq.nx.max(sq.ny) {
            let (i0, i1) = (ci.saturating_sub(k), (ci + k).min(sq.nx - 1));
            let (j0, j1) = (cj.saturating_sub(k), (cj + k).min(sq.ny - 1));
            for j in j0..=j1 {
                let whole = j + k == cj || j == cj + k;
                let mut look = |i: usize| {
                    for &n in sq.boxes(i, j) {
                        d = nearer(d, &self.segs[n as usize]);
                    }
                };
                if whole {
                    (i0..=i1).for_each(&mut look);
                } else {
                    if ci >= k {
                        look(ci - k);
                    }
                    if k > 0 && ci + k < sq.nx {
                        look(ci + k);
                    }
                }
            }
            // How far the ring's outside is (no square beyond the grid's).
            let edge = |at: f64, c: usize, n: usize, lo: f64| {
                let low = if c > k {
                    at - (lo + (c - k) as f64 * sq.side)
                } else {
                    f64::INFINITY
                };
                let high = if c + k + 1 < n {
                    lo + (c + k + 1) as f64 * sq.side - at
                } else {
                    f64::INFINITY
                };
                low.min(high)
            };
            let out = edge(p[0], ci, sq.nx, sq.lo[0]).min(edge(p[1], cj, sq.ny, sq.lo[1]));
            if out - 1e-6 > d {
                break;
            }
        }
        d
    }

    /// Whether every segment is at least `need` from `p`.
    pub(crate) fn all_from(&self, p: [f64; 2], need: f64) -> bool {
        let far =
            |(s, b): &(Segment, [f64; 4])| Near::least(b, p) > need || seg_distance(s, p) >= need;
        let Some(sq) = &self.squares else {
            return self.segs.iter().all(far);
        };
        let by = need.max(0.0) + 1e-6;
        let [i0, i1, j0, j1] = sq.span(&[p[0], p[1], p[0], p[1]], by);
        (j0..=j1)
            .all(|j| (i0..=i1).all(|i| sq.boxes(i, j).iter().all(|&n| far(&self.segs[n as usize]))))
    }

    /// Whether every segment is at least `need` from the straight way from
    /// `a` to `b`, all along it.
    fn all_from_way(&self, a: [f64; 2], b: [f64; 2], need: f64) -> bool {
        let way = Segment {
            start: a,
            end: b,
            arc: None,
        };
        let w = seg_box(&way);
        let far = |(s, q): &(Segment, [f64; 4])| {
            let dx = (q[0] - w[2]).max(w[0] - q[2]).max(0.0);
            let dy = (q[1] - w[3]).max(w[1] - q[3]).max(0.0);
            dx.hypot(dy) - 1e-9 > need || line_distance(&way, s) >= need
        };
        let Some(sq) = &self.squares else {
            return self.segs.iter().all(far);
        };
        sq.along(a, b, need.max(0.0) + 1e-6).all(|(i, j0, j1)| {
            (j0..=j1).all(|j| sq.boxes(i, j).iter().all(|&n| far(&self.segs[n as usize])))
        })
    }
}

impl Edges {
    pub(crate) fn of(region: &Region) -> Edges {
        Edges {
            area: Area {
                outers: vec![Winding::new(region.outer.to_pline())],
                holes: region
                    .islands
                    .iter()
                    .filter(|i| i.closed)
                    .map(|i| Winding::new(i.to_pline()))
                    .collect(),
                sides: Default::default(),
            },
            closed: region.outer.closed,
            near: Near::of(std::iter::once(&region.outer).chain(&region.islands)),
        }
    }

    pub(crate) fn inside(&self, p: [f64; 2]) -> bool {
        self.closed && self.area.contains(p)
    }

    pub(crate) fn distance(&self, p: [f64; 2]) -> f64 {
        self.near.distance(p)
    }

    /// Whether `p` is inside and at least `need` from every outline.
    pub(crate) fn clear(&self, p: [f64; 2], need: f64) -> bool {
        self.near.all_from(p, need) && self.inside(p)
    }

    /// Whether the straight way from `a` to `b` is inside and at least
    /// `need` from every outline, all along it. (Never across one, however
    /// little is asked for: only its ends are looked at for being inside.)
    pub(crate) fn way_clear(&self, a: [f64; 2], b: [f64; 2], need: f64) -> bool {
        self.near.all_from_way(a, b, need.max(1e-9)) && self.inside(a) && self.inside(b)
    }
}

/// An area bounded by polylines: inside more of the outer ones than of the
/// holes, so that an outer one inside a hole counts (a pocket closed in by
/// islands whose rings meet, inside the hole their rings make, mitcad#5918).
/// Containment by winding numbers ([`Winding`]), without converting the
/// outlines again for every point.
pub(crate) struct Area {
    outers: Vec<Winding>,
    holes: Vec<Winding>,
    /// Made when first asked: the outlines' pieces in squares, and of the
    /// squares no piece reaches into whether they lie inside (1 no, 2 yes,
    /// 0 not known yet).
    sides: std::sync::OnceLock<Option<(Squares, Vec<std::sync::atomic::AtomicU8>)>>,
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
            sides: Default::default(),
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
            sides: Default::default(),
        }
    }

    pub(crate) fn contains(&self, p: [f64; 2]) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        let sides = self.sides.get_or_init(|| {
            let all = || self.outers.iter().chain(&self.holes);
            if all().map(|o| o.pline.vertex_count()).sum::<usize>() < Squares::FEW {
                return None;
            }
            let boxes: Vec<[f64; 4]> = all()
                .flat_map(|o| Contour::from_pline(&o.pline).segments())
                .map(|s| seg_box(&s))
                .collect();
            let squares = Squares::of(&boxes)?;
            let known = (0..squares.nx * squares.ny)
                .map(|_| Default::default())
                .collect();
            Some((squares, known))
        });
        // No outline goes through the square: all of it lies on one side.
        if let Some((sq, known)) = sides
            && let Some((i, j)) = sq.square(p)
            && sq.boxes(i, j).is_empty()
        {
            let side = &known[j * sq.nx + i];
            return match side.load(Relaxed) {
                0 => {
                    let inside = self.winds_round(p);
                    side.store(if inside { 2 } else { 1 }, Relaxed);
                    inside
                }
                s => s == 2,
            };
        }
        self.winds_round(p)
    }

    /// [`Area::contains`] at the center of each of `nx` by `ny` cells of
    /// `h`, the first one's corner at `lo`, row by row: between two places
    /// where the outlines cross a row all of its cells are on one side.
    pub(crate) fn cells(&self, lo: [f64; 2], h: f64, nx: usize, ny: usize) -> Vec<bool> {
        let mut crossings: Vec<Vec<f64>> = vec![Vec::new(); ny];
        for s in self
            .outers
            .iter()
            .chain(&self.holes)
            .flat_map(|o| Contour::from_pline(&o.pline).segments())
        {
            let b = seg_box(&s);
            let row = |y: f64| (y - lo[1]) / h - 0.5;
            let j1 = row(b[3] + 1e-9).floor();
            if j1 < 0.0 {
                continue;
            }
            let j0 = row(b[1] - 1e-9).ceil().max(0.0) as usize;
            let rows = crossings.iter_mut().enumerate();
            for (j, at) in rows.take(j1 as usize + 1).skip(j0) {
                let y = lo[1] + (j as f64 + 0.5) * h;
                match s.arc {
                    // (All of its circle: a place too many does no harm.)
                    Some((c, _)) => {
                        for r in [dist2(s.start, c), dist2(s.end, c)] {
                            let w = (r * r - (y - c[1]).powi(2)).max(0.0).sqrt();
                            at.extend([c[0] - w, c[0] + w]);
                        }
                    }
                    None if (s.end[1] - s.start[1]).abs() < 1e-6 => {
                        at.extend([s.start[0], s.end[0]]);
                    }
                    None => {
                        let t = (y - s.start[1]) / (s.end[1] - s.start[1]);
                        at.push(s.start[0] + t.clamp(0.0, 1.0) * (s.end[0] - s.start[0]));
                    }
                }
            }
        }
        let mut out = vec![false; nx * ny];
        for (j, (cells, mut at)) in out.chunks_mut(nx.max(1)).zip(crossings).enumerate() {
            let center = |i: usize| [lo[0] + (i as f64 + 0.5) * h, lo[1] + (j as f64 + 0.5) * h];
            at.sort_by(f64::total_cmp);
            // Before the first crossing the row is outside.
            let mut from = 0usize;
            let mut inside = false;
            for (k, &x) in at.iter().enumerate() {
                // The cells by the crossing one by one, the stretch from
                // there to the next as its first cell.
                let near = (x - lo[0]) / h - 0.5;
                let (a, b) = ((near - 1e-3).ceil(), (near + 1e-3).floor() + 1.0);
                let a = (a.max(0.0) as usize).clamp(from, nx);
                let b = (b.max(0.0) as usize).clamp(a, nx);
                cells[from..a].fill(inside);
                for (i, cell) in cells.iter_mut().enumerate().take(b).skip(a) {
                    *cell = self.contains(center(i));
                }
                from = b;
                let next = at
                    .get(k + 1)
                    .map_or(f64::INFINITY, |x| (x - lo[0]) / h - 0.5);
                inside = from < nx && (from as f64) < next && self.contains(center(from));
            }
            cells[from..].fill(false);
        }
        out
    }

    fn winds_round(&self, p: [f64; 2]) -> bool {
        let round = |loops: &[Winding]| loops.iter().filter(|l| l.number(p) != 0).count();
        round(&self.outers) > round(&self.holes)
    }

    /// The nearest point of the area's edge to `p`: how far, the point and
    /// the edge's unit normal there, into the area.
    pub(crate) fn nearest_edge(&self, p: [f64; 2]) -> Option<(f64, [f64; 2], [f64; 2])> {
        let v = Vector2::new(p[0], p[1]);
        let mut best: Option<(f64, [f64; 2], [f64; 2])> = None;
        for (pl, hole) in self
            .outers
            .iter()
            .map(|o| (&o.pline, false))
            .chain(self.holes.iter().map(|h| (&h.pline, true)))
        {
            let Some(c) = pl.closest_point(v, 1e-9) else {
                continue;
            };
            if best.is_some_and(|b| b.0 <= c.distance) {
                continue;
            }
            let i = c.seg_start_index;
            let t = cavalier_contours::polyline::seg_tangent_vector(
                pl.at(i),
                pl.at(pl.next_wrapping_index(i)),
                c.seg_point,
            );
            let l = (t.x * t.x + t.y * t.y).sqrt();
            if l < 1e-12 {
                continue;
            }
            // The area lies on the left of a counter-clockwise outer
            // outline and outside a hole.
            let left = (pl.orientation() == PlineOrientation::CounterClockwise) != hole;
            let k = if left { 1.0 / l } else { -1.0 / l };
            let q = [c.seg_point.x, c.seg_point.y];
            best = Some((c.distance, q, [-t.y * k, t.x * k]));
        }
        best
    }

    /// Whether `p` is in it or no more than about `off` beside it.
    pub(crate) fn almost(&self, p: [f64; 2], off: f64) -> bool {
        self.contains(p)
            || [[off, 0.0], [-off, 0.0], [0.0, off], [0.0, -off]]
                .iter()
                .any(|d| self.contains([p[0] + d[0], p[1] + d[1]]))
    }

    /// Its outlines as points, their arcs in short pieces.
    pub(crate) fn polygons(&self) -> Vec<Vec<[f64; 2]>> {
        self.outers
            .iter()
            .chain(&self.holes)
            .map(|o| super::zlevel::polygon(&Contour::from_pline(&o.pline), 1e-3))
            .collect()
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
    #[cfg(test)]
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

    /// The place of the path nearest `p`: how far along it, and the point
    /// there (the first of places as near; from the center of an arc, as a
    /// corner is of the tool center's way round it, the arc's middle).
    pub(crate) fn nearest(&self, p: [f64; 2]) -> Option<(f64, [f64; 2])> {
        let mut best: Option<(f64, f64, [f64; 2])> = None;
        let mut acc = 0.0;
        for (s, &l) in self.segs.iter().zip(&self.lens) {
            let (away, t, q) = match s.arc {
                // As near all along it: its middle, before its neighbours'
                // ends, as far from its center.
                Some((c, _)) if dist2(p, c) <= 1e-6 => {
                    (dist2(s.start, c) - 2e-6, l / 2.0, seg_point(s, l, l / 2.0))
                }
                _ => {
                    let (q, _) = seg_nearest(s, p);
                    (dist2(p, q), seg_along(s, l, q), q)
                }
            };
            if best.is_none_or(|(b, ..)| away < b) {
                best = Some((away, acc + t, q));
            }
            acc += l;
        }
        best.map(|(_, t, q)| (t, q))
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

    /// An area's cells a row at a time are those whose centers it contains:
    /// lines aslant and along the rows, arcs, holes, and an outline through
    /// centers.
    #[test]
    fn the_cells_of_an_area_are_those_it_contains() {
        let blob = |c: [f64; 2], r: f64, waves: f64| {
            let n = 60;
            Contour::polygon(
                &(0..n)
                    .map(|k| {
                        let t = TAU * f64::from(k) / f64::from(n);
                        let r = r * (1.0 + 0.2 * (waves * t).sin());
                        [c[0] + r * t.cos(), c[1] + r * t.sin()]
                    })
                    .collect::<Vec<_>>(),
            )
        };
        let regions = [
            Region::new(Contour::rectangle([1.0, 1.0], [19.0, 13.0]), vec![]),
            Region::new(
                Contour::circle([10.0, 8.0], 7.3),
                vec![
                    Contour::circle([9.0, 8.5], 2.0),
                    blob([13.0, 6.0], 1.1, 3.0),
                ],
            ),
            Region::new(
                blob([10.0, 8.0], 6.5, 5.0),
                vec![Contour::rectangle([8.0, 6.0], [11.0, 9.0])],
            ),
        ];
        for region in &regions {
            let area = Area::of_region(region);
            for (lo, h) in [([0.0, 0.0], 0.25), ([-1.3, 2.1], 0.17), ([3.0, -2.0], 0.4)] {
                let (nx, ny) = (90, 80);
                let cells = area.cells(lo, h, nx, ny);
                assert_eq!(cells.len(), nx * ny);
                for (n, &c) in cells.iter().enumerate() {
                    let p = [
                        lo[0] + ((n % nx) as f64 + 0.5) * h,
                        lo[1] + ((n / nx) as f64 + 0.5) * h,
                    ];
                    assert_eq!(c, area.contains(p), "{p:?}");
                }
            }
        }
    }

    /// A straight way is clear where every place along it is: past lines,
    /// arcs and corners, from the inside and the outside of them.
    #[test]
    fn a_way_is_clear_where_all_of_it_is() {
        let region = Region::new(
            Contour::circle([10.0, 8.0], 7.3),
            vec![
                Contour::circle([7.0, 8.5], 2.0),
                Contour::polygon(&[[11.0, 5.0], [14.0, 6.0], [12.0, 10.0]]),
            ],
        );
        let edges = Edges::of(&region);
        let at = |k: u32, turns: f64| {
            let r = 7.6 * (f64::from(k) * 0.618).fract().sqrt();
            let a = TAU * (f64::from(k) * turns).fract();
            [10.0 + r * a.cos(), 8.0 + r * a.sin()]
        };
        let mut clear = 0;
        for k in 0..4000 {
            let (a, b) = (at(k, 0.7549), at(k + 7, 0.5698));
            let need = [0.015, 0.4][k as usize % 2];
            let room = (0..=2000)
                .map(|i| lerp(a, b, f64::from(i) / 2000.0))
                .map(|p| {
                    if edges.inside(p) {
                        edges.distance(p)
                    } else {
                        -1.0
                    }
                })
                .fold(f64::INFINITY, f64::min);
            // (The places are up to 0.008 mm apart.)
            if (room - need).abs() > 0.005 {
                assert_eq!(
                    edges.way_clear(a, b, need),
                    room > need,
                    "{a:?} {b:?} {room}"
                );
                clear += usize::from(room > need);
            }
        }
        assert!((400..3000).contains(&clear), "{clear}");
        // Along a wall, hardly farther from it than asked.
        let flat = Edges::of(&Region::new(
            Contour::rectangle([0.0, 0.0], [60.0, 40.0]),
            vec![],
        ));
        assert!(flat.way_clear([5.0, 0.02], [50.0, 0.02], 0.015));
        assert!(!flat.way_clear([5.0, 0.02], [50.0, 0.01], 0.015));
        // Across a thin wall, both ends in the open: not with no room asked
        // for either.
        let wall = Edges::of(&Region::new(
            Contour::rectangle([0.0, 0.0], [60.0, 40.0]),
            vec![Contour::rectangle([20.0, 10.0], [20.1, 30.0])],
        ));
        assert!(!wall.way_clear([5.0, 20.0], [50.0, 21.0], -5e-7));
        assert!(wall.way_clear([5.0, 5.0], [50.0, 6.0], -5e-7));
    }

    #[test]
    fn an_outline_of_many_pieces_answers_as_going_through_all_of_them() {
        // A wavy ring of 400 short lines round an island of 90, and arcs.
        let ring = |n: usize, r: f64, wave: f64| {
            Contour::polygon(
                &(0..n)
                    .map(|k| {
                        let a = TAU * k as f64 / n as f64;
                        let r = r + wave * (7.0 * a).sin();
                        [3.0 + r * a.cos(), -2.0 + 0.7 * r * a.sin()]
                    })
                    .collect::<Vec<_>>(),
            )
        };
        let region = Region::new(
            ring(400, 50.0, 6.0),
            vec![ring(90, 12.0, 2.0), Contour::circle([32.0, 0.0], 5.0)],
        );
        let edges = Edges::of(&region);
        assert!(edges.near.squares.is_some());
        let all = Near {
            segs: Near::of(std::iter::once(&region.outer).chain(&region.islands)).segs,
            squares: None,
        };
        for j in 0..90 {
            for i in 0..130 {
                let p = [-62.0 + i as f64 * 0.997, -44.0 + j as f64 * 0.983];
                let d = all.distance(p);
                assert_eq!(edges.distance(p), d, "{p:?}");
                assert_eq!(edges.inside(p), edges.area.winds_round(p), "{p:?}");
                for need in [0.0, 1.0, d, d + 1e-9, 8.0] {
                    assert_eq!(
                        edges.near.all_from(p, need),
                        all.all_from(p, need),
                        "{p:?} {need}"
                    );
                }
            }
        }
        // Ways across it: long and short ones, some straight up or level,
        // some no longer than a place.
        let at = |k: u32, turns: f64| {
            [
                -62.0 + 124.0 * (f64::from(k) * 0.618).fract(),
                -44.0 + 84.0 * (f64::from(k) * turns).fract(),
            ]
        };
        let mut clear = 0;
        for k in 0..2000 {
            let (a, far) = (at(k, 0.7549), at(k + 7, 0.5698));
            let b = match k % 8 {
                0 => [a[0], far[1]],
                1 => [far[0], a[1]],
                2 => a,
                3..5 => lerp(a, far, 0.1),
                _ => far,
            };
            let need = [0.0, 0.015, 1.0, 8.0][(k / 8) as usize % 4];
            let is = all.all_from_way(a, b, need);
            assert_eq!(
                edges.near.all_from_way(a, b, need),
                is,
                "{a:?} {b:?} {need}"
            );
            clear += usize::from(is);
        }
        assert!((100..1900).contains(&clear), "{clear}");
        // One from corner to corner looks along itself, not at every square.
        let sq = edges.near.squares.as_ref().unwrap();
        let looked: usize = sq
            .along([-60.0, -44.0], [66.0, 40.0], 0.015)
            .map(|(_, j0, j1)| j1 + 1 - j0)
            .sum();
        assert!(looked <= 3 * sq.nx + sq.ny, "{looked} squares");
        assert!(3 * (3 * sq.nx + sq.ny) < sq.nx * sq.ny);
    }

    #[test]
    fn the_nearest_place_is_found_along_lines_and_arcs() {
        let near = |a: Option<(f64, [f64; 2])>, t: f64, q: [f64; 2]| {
            let (at, p) = a.unwrap();
            assert!((at - t).abs() < 1e-9 && dist2(p, q) < 1e-9, "{at} {p:?}");
        };
        let r = Path::of(&Contour::rectangle([0.0, 0.0], [40.0, 20.0]));
        near(r.nearest([12.0, -5.0]), 12.0, [12.0, 0.0]);
        near(r.nearest([45.0, 7.0]), 47.0, [40.0, 7.0]);
        // Both ways round a circle.
        let c = Contour::circle([0.0, 0.0], 10.0);
        near(
            Path::of(&c).nearest([0.0, 15.0]),
            TAU * 10.0 / 4.0,
            [0.0, 10.0],
        );
        let back = Path::of(&c).reversed();
        near(
            back.nearest([0.0, 15.0]),
            TAU * 10.0 * 3.0 / 4.0,
            [0.0, 10.0],
        );
        assert!(Path::default().nearest([0.0, 0.0]).is_none());
        // From an arc's center: its middle, not an end of its neighbours.
        let mut corner = Path::default();
        corner.line([-10.0, -3.0], [0.0, -3.0]);
        corner.arc([0.0, -3.0], [3.0, 0.0], [0.0, 0.0], true);
        corner.line([3.0, 0.0], [3.0, 10.0]);
        let h = 3.0 * std::f64::consts::FRAC_1_SQRT_2;
        near(corner.nearest([0.0, 0.0]), 10.0 + 3.0 * TAU / 8.0, [h, -h]);
    }
}
