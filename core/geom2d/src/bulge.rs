// SPDX-License-Identifier: MIT
//! Polylines of lines and arcs given by bulges, with a width at each end of
//! each segment (mitcad#4742): DXF's lightweight polyline as plain
//! geometry, for the 2D drafting's modify commands and anything else that
//! keeps a chain of lines and arcs as vertices.
//!
//! A segment runs from its vertex to the next with that vertex's bulge: the
//! tangent of a quarter of the arc's included angle, positive
//! counter-clockwise, 0 for a line. A place on a path is a parameter `u`
//! from 0 to the number of segments: segment `i` covers `i..=i + 1`, its
//! fraction `u - i` measured along the segment (for an arc, along its
//! angle). Pieces of a path, its offset, a fillet or a chamfer at a vertex
//! and an end moved along its segment's line or circle keep each segment's
//! widths, interpolated where a segment is cut.

use crate::fillet::{Leg, fillet_at, is_corner};
use crate::geometry::{
    Curve2, P2, add, angle_after, cross, dist, dot, lerp, norm, perp, scale, sub, unit,
};
use crate::intersect::intersections;
use crate::offset::{Made, compute_sharp};

/// The signed included angle of a bulge's arc (counter-clockwise
/// positive).
pub fn sweep_of(bulge: f64) -> f64 {
    4.0 * bulge.atan()
}

/// The bulge of an arc of this signed included angle.
pub fn bulge_of(sweep: f64) -> f64 {
    (sweep / 4.0).tan()
}

/// Whether a bulge makes an arc rather than a line.
pub fn is_arc(bulge: f64) -> bool {
    bulge.is_finite() && bulge.abs() >= 1e-12
}

/// The center and radius of the arc from `p` to `q` with an arc's bulge.
pub fn arc_center(p: P2, q: P2, bulge: f64) -> (P2, f64) {
    let d = sub(q, p);
    let mid = scale(add(p, q), 0.5);
    let center = add(mid, scale(perp(d), (1.0 - bulge * bulge) / (4.0 * bulge)));
    (center, dist(center, p))
}

fn angle_from(center: P2, p: P2) -> f64 {
    (p[1] - center[1]).atan2(p[0] - center[0])
}

/// The arc (or line, without bulge) of a segment from `p` to `q`: an arc
/// counter-clockwise from `p` to `q` for a positive bulge, from `q` to `p`
/// for a negative one.
pub fn segment(p: P2, q: P2, bulge: f64) -> Curve2 {
    if !is_arc(bulge) || norm(sub(q, p)) <= 0.0 {
        return Curve2::Line { a: p, b: q };
    }
    let (center, radius) = arc_center(p, q, bulge);
    let (from, to) = if bulge > 0.0 { (p, q) } else { (q, p) };
    let start = angle_from(center, from);
    Curve2::Arc {
        center,
        radius,
        start,
        end: angle_after(start, angle_from(center, to)),
    }
}

/// The point at the fraction `s` along the segment from `p` to `q`.
pub fn segment_point(p: P2, q: P2, bulge: f64, s: f64) -> P2 {
    if !is_arc(bulge) || p == q {
        return lerp(p, q, s);
    }
    let (c, r) = arc_center(p, q, bulge);
    let a = angle_from(c, p) + s * sweep_of(bulge);
    [c[0] + r * a.cos(), c[1] + r * a.sin()]
}

/// The unit direction of travel at the fraction `s` along the segment.
pub fn segment_direction(p: P2, q: P2, bulge: f64, s: f64) -> P2 {
    if !is_arc(bulge) || p == q {
        return unit(sub(q, p));
    }
    let (c, _) = arc_center(p, q, bulge);
    let radial = unit(sub(segment_point(p, q, bulge, s), c));
    if bulge > 0.0 {
        perp(radial)
    } else {
        scale(perp(radial), -1.0)
    }
}

/// The fraction along a segment of a parameter of its [`segment`] curve.
fn fraction(curve: &Curve2, bulge: f64, t: f64) -> f64 {
    match curve {
        Curve2::Arc { start, end, .. } if end > start => {
            let f = ((t - start) / (end - start)).clamp(0.0, 1.0);
            if bulge > 0.0 { f } else { 1.0 - f }
        }
        _ => t.clamp(0.0, 1.0),
    }
}

/// A curve leaving `from` along the segment to `to` with this bulge (in
/// that direction), as [`fillet_at`] takes it.
fn leg(from: P2, to: P2, bulge: f64) -> Leg {
    if !is_arc(bulge) {
        return Leg::Line {
            dir: unit(sub(to, from)),
            len: dist(from, to),
        };
    }
    let (center, radius) = arc_center(from, to, bulge);
    Leg::Arc {
        center,
        radius,
        ccw: bulge > 0.0,
        sweep: sweep_of(bulge).abs(),
    }
}

/// A vertex: where its segment starts, its bulge and its segment's width
/// at the start and the end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BulgeVertex {
    pub at: P2,
    pub bulge: f64,
    pub widths: [f64; 2],
}

impl BulgeVertex {
    /// A vertex of a line without width.
    pub fn at(at: P2) -> BulgeVertex {
        BulgeVertex {
            at,
            bulge: 0.0,
            widths: [0.0; 2],
        }
    }
}

/// A chain of lines and arcs by its vertices, open or closed (its last
/// vertex then has a segment back to the first).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BulgePath {
    pub vertices: Vec<BulgeVertex>,
    pub closed: bool,
}

impl BulgePath {
    pub fn new(vertices: Vec<BulgeVertex>, closed: bool) -> BulgePath {
        BulgePath { vertices, closed }
    }

    /// How many segments it has.
    pub fn segments(&self) -> usize {
        match self.vertices.len() {
            0 | 1 => 0,
            n if self.closed => n,
            n => n - 1,
        }
    }

    /// The parameter range: 0 to the number of segments.
    pub fn domain(&self) -> (f64, f64) {
        (0.0, self.segments() as f64)
    }

    /// Where segment `i` starts and ends.
    pub fn segment_ends(&self, i: usize) -> (P2, P2) {
        let n = self.vertices.len();
        (self.vertices[i].at, self.vertices[(i + 1) % n].at)
    }

    /// Segment `i` as a curve ([`segment`]).
    pub fn curve(&self, i: usize) -> Curve2 {
        let (p, q) = self.segment_ends(i);
        segment(p, q, self.vertices[i].bulge)
    }

    /// Every segment as a curve, in order.
    pub fn curves(&self) -> Vec<Curve2> {
        (0..self.segments()).map(|i| self.curve(i)).collect()
    }

    /// The segment and the fraction along it of a parameter; a closed
    /// path's parameter past its end wraps round.
    fn locate(&self, u: f64) -> (usize, f64) {
        let n = self.segments();
        if n == 0 {
            return (0, 0.0);
        }
        let end = n as f64;
        let u = if self.closed && !(0.0..=end).contains(&u) {
            u.rem_euclid(end)
        } else {
            u.clamp(0.0, end)
        };
        let i = (u.floor() as usize).min(n - 1);
        (i, (u - i as f64).clamp(0.0, 1.0))
    }

    /// The point at a parameter.
    pub fn point(&self, u: f64) -> P2 {
        if self.segments() == 0 {
            return self.vertices.first().map_or([0.0, 0.0], |v| v.at);
        }
        let (i, s) = self.locate(u);
        let (p, q) = self.segment_ends(i);
        segment_point(p, q, self.vertices[i].bulge, s)
    }

    /// The unit direction of travel at a parameter.
    pub fn direction(&self, u: f64) -> P2 {
        if self.segments() == 0 {
            return [1.0, 0.0];
        }
        let (i, s) = self.locate(u);
        let (p, q) = self.segment_ends(i);
        segment_direction(p, q, self.vertices[i].bulge, s)
    }

    /// The width at a parameter, its segment's widths interpolated.
    pub fn width_at(&self, u: f64) -> f64 {
        if self.segments() == 0 {
            return 0.0;
        }
        let (i, s) = self.locate(u);
        let w = self.vertices[i].widths;
        w[0] + (w[1] - w[0]) * s
    }

    /// Segment `i`'s length.
    pub fn segment_length(&self, i: usize) -> f64 {
        let (p, q) = self.segment_ends(i);
        let bulge = self.vertices[i].bulge;
        if !is_arc(bulge) || p == q {
            return dist(p, q);
        }
        let (_, r) = arc_center(p, q, bulge);
        r * sweep_of(bulge).abs()
    }

    /// Its length.
    pub fn length(&self) -> f64 {
        (0..self.segments()).map(|i| self.segment_length(i)).sum()
    }

    /// The parameter of the point nearest to `p` and its distance.
    pub fn closest(&self, p: P2) -> (f64, f64) {
        let mut best = (0.0, f64::INFINITY);
        for i in 0..self.segments() {
            let curve = self.curve(i);
            let (t, d) = curve.closest(p);
            if d < best.1 {
                best = (i as f64 + fraction(&curve, self.vertices[i].bulge, t), d);
            }
        }
        best
    }

    /// Where it meets a curve within `tol`: each point with its parameter
    /// here, in the order of the parameters.
    pub fn hits(&self, other: &Curve2, tol: f64) -> Vec<(f64, P2)> {
        let mut out = Vec::new();
        for i in 0..self.segments() {
            let curve = self.curve(i);
            for hit in intersections(&curve, other, tol) {
                out.push((
                    i as f64 + fraction(&curve, self.vertices[i].bulge, hit.ta),
                    hit.point,
                ));
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }

    /// Segment `i` from the fraction `sa` to `sb` as the vertex starting
    /// it.
    fn sub_vertex(&self, i: usize, sa: f64, sb: f64) -> BulgeVertex {
        let v = self.vertices[i];
        let (p, q) = self.segment_ends(i);
        let w = |s: f64| v.widths[0] + (v.widths[1] - v.widths[0]) * s;
        BulgeVertex {
            at: segment_point(p, q, v.bulge, sa),
            bulge: if is_arc(v.bulge) {
                bulge_of(sweep_of(v.bulge) * (sb - sa))
            } else {
                0.0
            },
            widths: [w(sa), w(sb)],
        }
    }

    /// The open piece from the parameter `u0` to `u1` (`u0 < u1`; a closed
    /// path's `u1` may pass its end and wrap round), each segment's widths
    /// interpolated where it is cut.
    pub fn piece(&self, u0: f64, u1: f64) -> BulgePath {
        let n = self.segments();
        if n == 0 || u1 <= u0 || !u0.is_finite() || !u1.is_finite() {
            return BulgePath::default();
        }
        let mut vertices = Vec::new();
        let mut a = u0;
        while a < u1 {
            let k = a.floor();
            let b = (k + 1.0).min(u1);
            if b - a > 1e-12 {
                let i = (k as i64).rem_euclid(n as i64) as usize;
                vertices.push(self.sub_vertex(i, a - k, b - k));
            }
            a = b;
        }
        vertices.push(BulgeVertex::at(self.point(u1)));
        BulgePath {
            vertices,
            closed: false,
        }
    }

    /// The same path the other way round.
    pub fn reversed(&self) -> BulgePath {
        let n = self.vertices.len();
        if n < 2 {
            return self.clone();
        }
        let segments = self.segments();
        let vertices = (0..n)
            .map(|j| {
                let old = if self.closed { (n - j) % n } else { n - 1 - j };
                let mut v = BulgeVertex::at(self.vertices[old].at);
                if j < segments {
                    // The new segment j is this old one the other way.
                    let seg = if self.closed {
                        (2 * n - 1 - j) % n
                    } else {
                        n - 2 - j
                    };
                    let s = self.vertices[seg];
                    v.bulge = -s.bulge;
                    v.widths = [s.widths[1], s.widths[0]];
                }
                v
            })
            .collect();
        BulgePath {
            vertices,
            closed: self.closed,
        }
    }

    /// The largest coordinate's size, for tolerances.
    fn size(&self) -> f64 {
        self.vertices
            .iter()
            .map(|v| v.at[0].abs().max(v.at[1].abs()))
            .fold(1.0, f64::max)
    }

    /// Removes the segments without length (their start vertex; a closed
    /// path's or an open one's keeps two vertices at least).
    pub fn drop_repeats(&mut self) {
        let tol = 1e-9 * self.size();
        let mut k = 0;
        while self.vertices.len() > 2 && k < self.segments() {
            let (p, q) = self.segment_ends(k);
            if dist(p, q) <= tol {
                self.vertices.remove(k);
            } else {
                k += 1;
            }
        }
    }

    /// Its offset by `d` to the right of its direction (negative: to the
    /// left), with the outer corners run on sharp to where the offsets
    /// cross and what vanishes at the distance left out
    /// ([`compute_sharp`]); each segment's widths kept. Several paths when
    /// what vanishes splits it.
    pub fn offset(&self, d: f64) -> Result<Vec<BulgePath>, String> {
        let mut clean = self.clone();
        clean.drop_repeats();
        let n = clean.segments();
        if n == 0 {
            return Err("A polyline needs two different vertices for an offset.".to_string());
        }
        let sources: Vec<(Curve2, bool)> = (0..n)
            .map(|i| {
                let curve = clean.curve(i);
                let forward = !matches!(curve, Curve2::Arc { .. }) || clean.vertices[i].bulge > 0.0;
                (curve, forward)
            })
            .collect();
        let name = |i: usize| format!("segment {}", i + 1);
        let made = compute_sharp(&sources, d, clean.closed, &name)?;
        let m = made.made.len();
        if m == 0 {
            return Err("Nothing is left of the polyline at this distance.".to_string());
        }
        // Runs of curves that follow each other.
        let mut runs: Vec<Vec<usize>> = Vec::new();
        for j in 0..m {
            if j == 0 || made.next[j - 1] != Some(j) {
                runs.push(Vec::new());
            }
            if let Some(run) = runs.last_mut() {
                run.push(j);
            }
        }
        let closed = clean.closed && made.closed && runs.len() == 1 && made.next[m - 1] == Some(0);
        let mut out = Vec::new();
        for run in &runs {
            let mut vertices = Vec::new();
            for &j in run {
                let (start, end) = made.ends[j];
                let source = made.spans.get(j).and_then(|s| s.first()).map_or(j, |s| s.0);
                let widths = clean.vertices.get(source).map_or([0.0; 2], |v| v.widths);
                vertices.push(BulgeVertex {
                    at: start,
                    bulge: made_bulge(&made.made[j], start, end)?,
                    widths,
                });
            }
            if !closed && let Some(&j) = run.last() {
                vertices.push(BulgeVertex::at(made.ends[j].1));
            }
            out.push(BulgePath { vertices, closed });
        }
        Ok(out)
    }

    /// The vertex before and after vertex `i` when `i` is a corner between
    /// two segments.
    fn neighbours(&self, i: usize) -> Option<(usize, usize)> {
        let n = self.vertices.len();
        let inner = if self.closed {
            n >= 2 && i < n
        } else {
            i >= 1 && i + 1 < n
        };
        inner.then(|| (if i == 0 { n - 1 } else { i - 1 }, (i + 1) % n))
    }

    /// Rounds the corner at vertex `i` with an arc of radius `r` tangent to
    /// both segments (lines or arcs), cutting them back where it touches
    /// them; a radius of 0 leaves the corner as it is. Refused at an end of
    /// an open path, where the segments meet without a corner and where
    /// the arc does not fit the segments.
    pub fn fillet_vertex(&mut self, i: usize, r: f64) -> Result<(), String> {
        let (prev, next) = self
            .neighbours(i)
            .ok_or("The corner is at an end of the polyline.")?;
        if r <= 0.0 {
            return Ok(());
        }
        let corner = self.vertices[i].at;
        let (vp, vi) = (self.vertices[prev], self.vertices[i]);
        let leg_in = leg(corner, vp.at, -vp.bulge);
        let leg_out = leg(corner, self.vertices[next].at, vi.bulge);
        if !is_corner(corner, &leg_in, &leg_out) {
            return Err("The segments meet there without a corner.".to_string());
        }
        let f = fillet_at(corner, &leg_in, &leg_out, r)
            .ok_or("No arc of this radius fits the corner.")?;
        let (len_in, len_out) = (leg_in.length(), leg_out.length());
        let eps = 1e-9 * (len_in + len_out).max(1.0);
        if f.along[0] > len_in + eps || f.along[1] > len_out + eps {
            return Err("The radius is too large for these segments.".to_string());
        }
        let s_in = (1.0 - f.along[0] / len_in).clamp(0.0, 1.0);
        let s_out = (f.along[1] / len_out).clamp(0.0, 1.0);
        let wp = |s: f64| vp.widths[0] + (vp.widths[1] - vp.widths[0]) * s;
        let wi = |s: f64| vi.widths[0] + (vi.widths[1] - vi.widths[0]) * s;
        // The way the path turns at the corner gives the arc's way round.
        let travel_in = scale(leg_in.direction(corner), -1.0);
        let turn = cross(travel_in, leg_out.direction(corner));
        let (a, b) = (
            unit(sub(f.touch[0], f.center)),
            unit(sub(f.touch[1], f.center)),
        );
        let phi = cross(a, b).atan2(dot(a, b)).abs();
        self.vertices[prev].bulge = if is_arc(vp.bulge) {
            bulge_of(sweep_of(vp.bulge) * s_in)
        } else {
            0.0
        };
        self.vertices[prev].widths[1] = wp(s_in);
        let round = BulgeVertex {
            at: f.touch[0],
            bulge: bulge_of(phi.copysign(turn)),
            widths: [wp(s_in), wi(s_out)],
        };
        let rest = BulgeVertex {
            at: f.touch[1],
            bulge: if is_arc(vi.bulge) {
                bulge_of(sweep_of(vi.bulge) * (1.0 - s_out))
            } else {
                0.0
            },
            widths: [wi(s_out), vi.widths[1]],
        };
        self.vertices.splice(i..=i, [round, rest]);
        self.drop_repeats();
        Ok(())
    }

    /// Rounds every corner the radius fits ([`BulgePath::fillet_vertex`]),
    /// from the last to the first; how many it rounded.
    pub fn fillet_all(&mut self, r: f64) -> usize {
        let mut done = 0;
        for i in (0..self.vertices.len()).rev() {
            if self.neighbours(i).is_some() && self.fillet_vertex(i, r).is_ok() && r > 0.0 {
                done += 1;
            }
        }
        done
    }

    /// Cuts the corner at vertex `i` of two straight segments with a
    /// segment from `d1` back along the segment before it to `d2` along
    /// the segment after it; distances of 0 leave the corner as it is.
    pub fn chamfer_vertex(&mut self, i: usize, d1: f64, d2: f64) -> Result<(), String> {
        let (prev, next) = self
            .neighbours(i)
            .ok_or("The corner is at an end of the polyline.")?;
        let (vp, vi) = (self.vertices[prev], self.vertices[i]);
        if is_arc(vp.bulge) || is_arc(vi.bulge) {
            return Err("A chamfer joins two straight segments.".to_string());
        }
        if d1 <= 0.0 && d2 <= 0.0 {
            return Ok(());
        }
        let corner = vi.at;
        let to_prev = sub(vp.at, corner);
        let to_next = sub(self.vertices[next].at, corner);
        let (len_in, len_out) = (norm(to_prev), norm(to_next));
        if cross(unit(to_prev), unit(to_next)).abs() <= 1e-9 {
            return Err("The segments meet there without a corner.".to_string());
        }
        let eps = 1e-9 * (len_in + len_out).max(1.0);
        if d1 > len_in + eps || d2 > len_out + eps {
            return Err("The distances are too large for these segments.".to_string());
        }
        let s_in = (1.0 - d1 / len_in).clamp(0.0, 1.0);
        let s_out = (d2 / len_out).clamp(0.0, 1.0);
        let wp = |s: f64| vp.widths[0] + (vp.widths[1] - vp.widths[0]) * s;
        let wi = |s: f64| vi.widths[0] + (vi.widths[1] - vi.widths[0]) * s;
        self.vertices[prev].widths[1] = wp(s_in);
        let cut = BulgeVertex {
            at: add(corner, scale(unit(to_prev), d1)),
            bulge: 0.0,
            widths: [wp(s_in), wi(s_out)],
        };
        let rest = BulgeVertex {
            at: add(corner, scale(unit(to_next), d2)),
            bulge: 0.0,
            widths: [wi(s_out), vi.widths[1]],
        };
        self.vertices.splice(i..=i, [cut, rest]);
        self.drop_repeats();
        Ok(())
    }

    /// Chamfers every corner of two straight segments the distances fit,
    /// from the last to the first; how many it cut.
    pub fn chamfer_all(&mut self, d1: f64, d2: f64) -> usize {
        let mut done = 0;
        for i in (0..self.vertices.len()).rev() {
            if self.neighbours(i).is_some()
                && self.chamfer_vertex(i, d1, d2).is_ok()
                && (d1 > 0.0 || d2 > 0.0)
            {
                done += 1;
            }
        }
        done
    }

    /// Moves an open path's end (`at_end`, else its start) to `to` along
    /// its segment: a line's end anywhere, an arc's on its circle (its
    /// center kept, the arc going on the same way round).
    pub fn move_end(&mut self, at_end: bool, to: P2) {
        if self.closed || self.vertices.len() < 2 {
            return;
        }
        if !at_end {
            let mut back = self.reversed();
            back.move_end(true, to);
            *self = back.reversed();
            return;
        }
        let n = self.vertices.len();
        let v = self.vertices[n - 2];
        if is_arc(v.bulge) {
            let (c, _) = arc_center(v.at, self.vertices[n - 1].at, v.bulge);
            let (a0, a1) = (angle_from(c, v.at), angle_from(c, to));
            let sweep = if v.bulge > 0.0 {
                angle_after(a0, a1) - a0
            } else {
                -(angle_after(a1, a0) - a1)
            };
            self.vertices[n - 2].bulge = bulge_of(sweep);
        }
        self.vertices[n - 1].at = to;
    }

    /// Appends a path that starts where this open one ends.
    pub fn append(&mut self, other: &BulgePath) {
        self.vertices.pop();
        self.vertices.extend(other.vertices.iter().copied());
    }
}

/// The bulge of a made offset curve run from `start` to `end`.
fn made_bulge(made: &Made, start: P2, end: P2) -> Result<f64, String> {
    match made {
        Made::Line(..) => Ok(0.0),
        Made::Arc {
            center,
            start: from,
            end: to,
        } => {
            let a0 = angle_from(*center, *from);
            let sweep = angle_after(a0, angle_from(*center, *to)) - a0;
            let ccw = dist(start, *from) + dist(end, *to) <= dist(start, *to) + dist(end, *from);
            Ok(bulge_of(if ccw { sweep } else { -sweep }))
        }
        _ => Err("The offset of a polyline is lines and arcs.".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: P2, b: P2) -> bool {
        dist(a, b) < 1e-9
    }

    fn path(points: &[(P2, f64)], closed: bool) -> BulgePath {
        BulgePath::new(
            points
                .iter()
                .map(|(at, bulge)| BulgeVertex {
                    at: *at,
                    bulge: *bulge,
                    widths: [0.0; 2],
                })
                .collect(),
            closed,
        )
    }

    /// A quarter of a circle's bulge, its arc's center and points, and the
    /// way back.
    #[test]
    fn a_bulge_gives_its_arc() {
        let b = bulge_of(std::f64::consts::FRAC_PI_2);
        let (c, r) = arc_center([10.0, 0.0], [0.0, 10.0], b);
        assert!(close(c, [0.0, 0.0]) && (r - 10.0).abs() < 1e-9);
        let half = segment_point([10.0, 0.0], [0.0, 10.0], b, 0.5);
        assert!(close(half, [10.0 / 2f64.sqrt(), 10.0 / 2f64.sqrt()]));
        // Clockwise the other way: the same arc.
        let back = segment_point([0.0, 10.0], [10.0, 0.0], -b, 0.5);
        assert!(close(back, half));
        assert!((sweep_of(b) - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        let d = segment_direction([10.0, 0.0], [0.0, 10.0], b, 0.0);
        assert!(close(d, [0.0, 1.0]));
    }

    /// A line, an arc and a line: its parameters, a piece across the arc
    /// with widths, the way back, its length.
    #[test]
    fn pieces_keep_arcs_and_widths() {
        let b = bulge_of(std::f64::consts::PI);
        let mut p = path(
            &[
                ([0.0, 0.0], 0.0),
                ([10.0, 0.0], b),
                ([10.0, 10.0], 0.0),
                ([0.0, 10.0], 0.0),
            ],
            false,
        );
        p.vertices[1].widths = [2.0, 4.0];
        assert_eq!(p.segments(), 3);
        // The half circle about 10,5 of radius 5, counter-clockwise.
        assert!(close(p.point(1.5), [15.0, 5.0]));
        assert!((p.width_at(1.5) - 3.0).abs() < 1e-12);
        let (u, d) = p.closest([16.0, 5.0]);
        assert!((u - 1.5).abs() < 1e-9 && (d - 1.0).abs() < 1e-9);
        let piece = p.piece(0.5, 1.5);
        assert_eq!(piece.vertices.len(), 3);
        assert!(close(piece.vertices[0].at, [5.0, 0.0]));
        assert!(close(piece.vertices[1].at, [10.0, 0.0]));
        assert!(close(piece.vertices[2].at, [15.0, 5.0]));
        assert!((sweep_of(piece.vertices[1].bulge) - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        assert_eq!(piece.vertices[1].widths, [2.0, 3.0]);
        let len = 10.0 + 5.0 * std::f64::consts::PI + 10.0;
        assert!((p.length() - len).abs() < 1e-9);
        let back = p.reversed();
        assert!(close(back.point(1.5), [15.0, 5.0]));
        assert_eq!(back.vertices[1].widths, [4.0, 2.0]);
        assert_eq!(back.reversed(), p);
    }

    /// A closed square's piece across its seam, and where a line meets it.
    #[test]
    fn a_closed_path_wraps() {
        let sq = path(
            &[
                ([0.0, 0.0], 0.0),
                ([10.0, 0.0], 0.0),
                ([10.0, 10.0], 0.0),
                ([0.0, 10.0], 0.0),
            ],
            true,
        );
        assert_eq!(sq.segments(), 4);
        let piece = sq.piece(3.5, 4.5);
        assert_eq!(piece.vertices.len(), 3);
        assert!(close(piece.vertices[0].at, [0.0, 5.0]));
        assert!(close(piece.vertices[1].at, [0.0, 0.0]));
        assert!(close(piece.vertices[2].at, [5.0, 0.0]));
        let hits = sq.hits(
            &Curve2::Line {
                a: [5.0, -5.0],
                b: [5.0, 15.0],
            },
            1e-9,
        );
        let us: Vec<f64> = hits.iter().map(|h| h.0).collect();
        assert_eq!(us.len(), 2);
        assert!((us[0] - 0.5).abs() < 1e-9 && (us[1] - 2.5).abs() < 1e-9);
        let back = sq.reversed();
        assert!(close(back.vertices[1].at, [0.0, 10.0]));
    }

    /// A closed square with one round side offset outwards and inwards:
    /// lines and arcs, sharp corners, widths kept.
    #[test]
    fn offsets_keep_arcs_corners_and_widths() {
        let b = bulge_of(std::f64::consts::PI);
        // Counter-clockwise square whose right side bulges out as a half
        // circle (a positive bulge bulges to the right of travel).
        let mut sq = path(
            &[
                ([0.0, 0.0], 0.0),
                ([10.0, 0.0], b),
                ([10.0, 10.0], 0.0),
                ([0.0, 10.0], 0.0),
            ],
            true,
        );
        sq.vertices[0].widths = [1.0, 1.0];
        // Outwards is to the right of a counter-clockwise path.
        let out = sq.offset(1.0).unwrap();
        assert_eq!(out.len(), 1);
        let o = &out[0];
        assert!(o.closed);
        assert_eq!(o.vertices.len(), 4);
        assert!(close(o.vertices[0].at, [-1.0, -1.0]));
        assert!(close(o.vertices[1].at, [10.0, -1.0]));
        assert!(close(o.vertices[2].at, [10.0, 11.0]));
        assert!(close(o.vertices[3].at, [-1.0, 11.0]));
        assert!((sweep_of(o.vertices[1].bulge) - std::f64::consts::PI).abs() < 1e-9);
        assert_eq!(o.vertices[0].widths, [1.0, 1.0]);
        // The arc's radius grows by the distance.
        let (_, r) = arc_center(o.vertices[1].at, o.vertices[2].at, o.vertices[1].bulge);
        assert!((r - 6.0).abs() < 1e-9);
        let inner = sq.offset(-1.0).unwrap();
        assert!(close(inner[0].vertices[0].at, [1.0, 1.0]));
        // An open line's offset to its left.
        let line = path(&[([0.0, 0.0], 0.0), ([10.0, 0.0], 0.0)], false);
        let left = line.offset(-2.0).unwrap();
        assert!(
            close(left[0].vertices[0].at, [0.0, 2.0]) && close(left[0].vertices[1].at, [10.0, 2.0])
        );
    }

    /// A right-angled corner rounded and cut; a radius too large refused;
    /// every corner of a rectangle rounded.
    #[test]
    fn corners_are_rounded_and_cut() {
        let mut p = path(
            &[([0.0, 0.0], 0.0), ([10.0, 0.0], 0.0), ([10.0, 10.0], 0.0)],
            false,
        );
        p.vertices[0].widths = [2.0, 2.0];
        p.vertices[1].widths = [2.0, 2.0];
        let mut round = p.clone();
        round.fillet_vertex(1, 2.0).unwrap();
        assert_eq!(round.vertices.len(), 4);
        assert!(close(round.vertices[1].at, [8.0, 0.0]));
        assert!(close(round.vertices[2].at, [10.0, 2.0]));
        // A quarter circle turning left.
        assert!((sweep_of(round.vertices[1].bulge) - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        assert_eq!(round.vertices[1].widths, [2.0, 2.0]);
        assert!(p.clone().fillet_vertex(1, 20.0).is_err());
        assert!(p.clone().fillet_vertex(0, 1.0).is_err());
        let mut cut = p.clone();
        cut.chamfer_vertex(1, 2.0, 3.0).unwrap();
        assert!(close(cut.vertices[1].at, [8.0, 0.0]));
        assert!(close(cut.vertices[2].at, [10.0, 3.0]));
        let mut rect = path(
            &[
                ([0.0, 0.0], 0.0),
                ([10.0, 0.0], 0.0),
                ([10.0, 5.0], 0.0),
                ([0.0, 5.0], 0.0),
            ],
            true,
        );
        assert_eq!(rect.fillet_all(1.0), 4);
        assert_eq!(rect.vertices.len(), 8);
        assert!((rect.length() - (2.0 * 8.0 + 2.0 * 3.0 + std::f64::consts::TAU)).abs() < 1e-9);
    }

    /// An end moved along a line and along an arc.
    #[test]
    fn ends_move_along_their_segments() {
        let b = bulge_of(std::f64::consts::FRAC_PI_2);
        let mut p = path(
            &[([0.0, 0.0], 0.0), ([10.0, 0.0], b), ([0.0, 10.0], 0.0)],
            false,
        );
        // The arc about the origin from 10,0 to 0,10 goes on to -10,0.
        p.move_end(true, [-10.0, 0.0]);
        assert!((sweep_of(p.vertices[1].bulge) - std::f64::consts::PI).abs() < 1e-9);
        p.move_end(false, [-5.0, 0.0]);
        assert!(close(p.vertices[0].at, [-5.0, 0.0]));
        assert!((sweep_of(p.vertices[1].bulge) - std::f64::consts::PI).abs() < 1e-9);
    }
}
