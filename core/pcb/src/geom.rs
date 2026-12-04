// SPDX-License-Identifier: MIT
//! Plane geometry of a board in millimetres, y up: curves, closed loops
//! of them, areas with holes, the maps from the file's coordinates, and
//! the outlines of pads, tracks and drawn lines.

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

/// A point or a vector in the plane.
pub type P2 = [f64; 2];

/// Ends closer than this (mm) meet (the file's coordinates are whole
/// nanometres; an arc's computed end may be off by a few).
pub const JOIN_TOLERANCE: f64 = 1e-3;

pub(crate) fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

pub(crate) fn add(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}

pub(crate) fn scale(a: P2, s: f64) -> P2 {
    [a[0] * s, a[1] * s]
}

pub(crate) fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

/// The unit vector at `angle` radians from the x axis.
pub(crate) fn unit(angle: f64) -> P2 {
    [angle.cos(), angle.sin()]
}

pub(crate) fn angle_of(v: P2) -> f64 {
    v[1].atan2(v[0])
}

/// An affine map of the plane: `linear · p + offset`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    pub linear: [[f64; 2]; 2],
    pub offset: P2,
}

impl Affine {
    pub const IDENTITY: Self = Self {
        linear: [[1.0, 0.0], [0.0, 1.0]],
        offset: [0.0, 0.0],
    };

    pub fn apply(&self, p: P2) -> P2 {
        let m = &self.linear;
        [
            m[0][0] * p[0] + m[0][1] * p[1] + self.offset[0],
            m[1][0] * p[0] + m[1][1] * p[1] + self.offset[1],
        ]
    }

    /// This map after `first`.
    pub fn after(&self, first: &Affine) -> Affine {
        let a = &self.linear;
        let b = &first.linear;
        let linear = [
            [
                a[0][0] * b[0][0] + a[0][1] * b[1][0],
                a[0][0] * b[0][1] + a[0][1] * b[1][1],
            ],
            [
                a[1][0] * b[0][0] + a[1][1] * b[1][0],
                a[1][0] * b[0][1] + a[1][1] * b[1][1],
            ],
        ];
        Affine {
            linear,
            offset: self.apply(first.offset),
        }
    }

    pub fn translation(offset: P2) -> Self {
        Self {
            offset,
            ..Self::IDENTITY
        }
    }

    /// The file's rotation by `degrees` in its own coordinates, whose y
    /// points down: counter-clockwise as the board is seen.
    pub fn file_rotation(degrees: f64) -> Self {
        let (s, c) = degrees.to_radians().sin_cos();
        Self {
            linear: [[c, s], [-s, c]],
            offset: [0.0, 0.0],
        }
    }

    /// y negated: the file's coordinates (y down) to y up.
    pub fn flip_y() -> Self {
        Self {
            linear: [[1.0, 0.0], [0.0, -1.0]],
            offset: [0.0, 0.0],
        }
    }

    fn mirrors(&self) -> bool {
        let m = &self.linear;
        m[0][0] * m[1][1] - m[0][1] * m[1][0] < 0.0
    }
}

/// A curve of a board's outline or of a shape's boundary.
#[derive(Debug, Clone, PartialEq)]
pub enum Seg {
    Line {
        start: P2,
        end: P2,
    },
    /// Around `center` from `start` to `end`, counter-clockwise when `ccw`.
    Arc {
        center: P2,
        start: P2,
        end: P2,
        ccw: bool,
    },
    /// A whole circle.
    Circle {
        center: P2,
        radius: f64,
    },
    /// A cubic Bézier curve from its first to its last point.
    Bezier {
        points: [P2; 4],
    },
}

impl Seg {
    /// The arc through three points (a line when they are in a row).
    pub fn arc_through(start: P2, mid: P2, end: P2) -> Seg {
        let (ax, ay) = (start[0], start[1]);
        let (bx, by) = (mid[0], mid[1]);
        let (cx, cy) = (end[0], end[1]);
        let d = 2.0 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
        let size = dist(start, mid).max(dist(mid, end)).max(1e-9);
        if d.abs() < 1e-12 * size * size {
            return Seg::Line { start, end };
        }
        let a2 = ax * ax + ay * ay;
        let b2 = bx * bx + by * by;
        let c2 = cx * cx + cy * cy;
        let center = [
            (a2 * (by - cy) + b2 * (cy - ay) + c2 * (ay - by)) / d,
            (a2 * (cx - bx) + b2 * (ax - cx) + c2 * (bx - ax)) / d,
        ];
        if dist(start, end) < JOIN_TOLERANCE {
            return Seg::Circle {
                center,
                radius: dist(center, start),
            };
        }
        let ccw = cross(sub(mid, start), sub(end, mid)) > 0.0;
        Seg::Arc {
            center,
            start,
            end,
            ccw,
        }
    }

    /// Its two ends; None for a whole circle.
    pub fn ends(&self) -> Option<(P2, P2)> {
        match self {
            Self::Line { start, end } | Self::Arc { start, end, .. } => Some((*start, *end)),
            Self::Bezier { points } => Some((points[0], points[3])),
            Self::Circle { .. } => None,
        }
    }

    /// The same curve run the other way.
    pub fn reversed(&self) -> Seg {
        match self {
            Self::Line { start, end } => Self::Line {
                start: *end,
                end: *start,
            },
            Self::Arc {
                center,
                start,
                end,
                ccw,
            } => Self::Arc {
                center: *center,
                start: *end,
                end: *start,
                ccw: !ccw,
            },
            Self::Circle { .. } => self.clone(),
            Self::Bezier { points } => Self::Bezier {
                points: [points[3], points[2], points[1], points[0]],
            },
        }
    }

    /// The curve mapped by `map` (rotations, translations and mirrors).
    pub fn map(&self, map: &Affine) -> Seg {
        match self {
            Self::Line { start, end } => Self::Line {
                start: map.apply(*start),
                end: map.apply(*end),
            },
            Self::Arc {
                center,
                start,
                end,
                ccw,
            } => Self::Arc {
                center: map.apply(*center),
                start: map.apply(*start),
                end: map.apply(*end),
                ccw: *ccw != map.mirrors(),
            },
            Self::Circle { center, radius } => Self::Circle {
                center: map.apply(*center),
                radius: *radius,
            },
            Self::Bezier { points } => Self::Bezier {
                points: points.map(|p| map.apply(p)),
            },
        }
    }

    /// The arc's sweep in radians: positive counter-clockwise.
    pub fn sweep(&self) -> f64 {
        match self {
            Self::Arc {
                center,
                start,
                end,
                ccw,
            } => {
                let a0 = angle_of(sub(*start, *center));
                let a1 = angle_of(sub(*end, *center));
                let mut s = a1 - a0;
                if *ccw {
                    while s <= 0.0 {
                        s += TAU;
                    }
                } else {
                    while s >= 0.0 {
                        s -= TAU;
                    }
                }
                s
            }
            Self::Circle { .. } => TAU,
            _ => 0.0,
        }
    }

    /// Points along it from its start, without its end (a circle: around).
    pub fn sample(&self, out: &mut Vec<P2>) {
        match self {
            Self::Line { start, .. } => out.push(*start),
            Self::Arc { center, start, .. } => {
                let r = dist(*center, *start);
                let a0 = angle_of(sub(*start, *center));
                let sweep = self.sweep();
                let n = ((sweep.abs() / (PI / 32.0)).ceil() as usize).max(2);
                for i in 0..n {
                    let t = a0 + sweep * i as f64 / n as f64;
                    out.push(add(*center, scale(unit(t), r)));
                }
            }
            Self::Circle { center, radius } => {
                for i in 0..64 {
                    let t = TAU * f64::from(i) / 64.0;
                    out.push(add(*center, scale(unit(t), *radius)));
                }
            }
            Self::Bezier { points } => {
                for i in 0..16 {
                    let t = f64::from(i) / 16.0;
                    out.push(bezier_point(points, t));
                }
            }
        }
    }
}

/// How far a drawn curve's pieces may lie from the curve when a stroke
/// along it is made of straight pieces (mm): the board program's own
/// accuracy for curves.
pub const STROKE_TOLERANCE: f64 = 0.005;

impl Seg {
    /// Points along the curve from its start to its end, the straight
    /// pieces between them within `tolerance` of it (a line: its ends; a
    /// circle: around, back to its first point).
    pub fn flatten(&self, tolerance: f64) -> Vec<P2> {
        let tolerance = tolerance.max(1e-6);
        match self {
            Self::Line { start, end } => vec![*start, *end],
            Self::Arc { center, start, .. } => {
                let r = dist(*center, *start);
                let a0 = angle_of(sub(*start, *center));
                let sweep = self.sweep();
                let n = arc_pieces(r, sweep, tolerance);
                let mut out: Vec<P2> = (0..n)
                    .map(|i| add(*center, scale(unit(a0 + sweep * i as f64 / n as f64), r)))
                    .collect();
                if let Some((_, end)) = self.ends() {
                    out.push(end);
                }
                out
            }
            Self::Circle { center, radius } => {
                let n = arc_pieces(*radius, TAU, tolerance);
                (0..=n)
                    .map(|i| add(*center, scale(unit(TAU * i as f64 / n as f64), *radius)))
                    .collect()
            }
            Self::Bezier { points } => {
                // The pieces a cubic curve needs so that none strays more than
                // the tolerance from it: from the largest second difference of
                // its control points.
                let d1 = sub(add(points[0], points[2]), scale(points[1], 2.0));
                let d2 = sub(add(points[1], points[3]), scale(points[2], 2.0));
                let l = d1[0].hypot(d1[1]).max(d2[0].hypot(d2[1]));
                let n = ((0.75 * l / tolerance).sqrt().ceil() as usize).clamp(1, 256);
                (0..=n)
                    .map(|i| bezier_point(points, i as f64 / n as f64))
                    .collect()
            }
        }
    }
}

/// The straight pieces an arc of radius `r` and `sweep` radians needs to
/// stay within `tolerance` of it.
fn arc_pieces(r: f64, sweep: f64, tolerance: f64) -> usize {
    if r <= tolerance {
        return 4;
    }
    let step = 2.0 * (1.0 - tolerance / r).clamp(-1.0, 1.0).acos();
    ((sweep.abs() / step.max(1e-6)).ceil() as usize).clamp(4, 720)
}

fn bezier_point(p: &[P2; 4], t: f64) -> P2 {
    let u = 1.0 - t;
    let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    let mut out = [0.0; 2];
    for (wi, pi) in w.iter().zip(p) {
        out[0] += wi * pi[0];
        out[1] += wi * pi[1];
    }
    out
}

/// A closed boundary: its curves in order, each running the loop's way
/// (a whole circle alone).
#[derive(Debug, Clone, PartialEq)]
pub struct Loop {
    pub segs: Vec<Seg>,
}

impl Loop {
    /// The loop of a polygon's corners.
    pub fn polygon(points: &[P2]) -> Loop {
        let n = points.len();
        Loop {
            segs: (0..n)
                .map(|i| Seg::Line {
                    start: points[i],
                    end: points[(i + 1) % n],
                })
                .filter(|s| matches!(s, Seg::Line { start, end } if dist(*start, *end) > 1e-9))
                .collect(),
        }
    }

    /// A circle.
    pub fn circle(center: P2, radius: f64) -> Loop {
        Loop {
            segs: vec![Seg::Circle { center, radius }],
        }
    }

    /// Points around it, for areas and containment.
    pub fn points(&self) -> Vec<P2> {
        let mut out = Vec::new();
        for s in &self.segs {
            s.sample(&mut out);
        }
        out
    }

    /// Its signed area: positive when it runs counter-clockwise.
    pub fn signed_area(&self) -> f64 {
        let p = self.points();
        let n = p.len();
        (0..n).map(|i| cross(p[i], p[(i + 1) % n])).sum::<f64>() / 2.0
    }

    /// Whether `point` is inside it.
    pub fn contains(&self, point: P2) -> bool {
        let p = self.points();
        let n = p.len();
        let mut inside = false;
        for i in 0..n {
            let (a, b) = (p[i], p[(i + 1) % n]);
            if (a[1] > point[1]) != (b[1] > point[1]) {
                let x = a[0] + (point[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                if x > point[0] {
                    inside = !inside;
                }
            }
        }
        inside
    }

    /// Whether it does not cross itself (mitcad#3193): no two of the
    /// straight pieces between its points ([`Loop::points`]) that do not
    /// follow each other cross or touch.
    pub fn is_simple(&self) -> bool {
        // A point repeated (a piece of no length) is one point.
        let mut p = self.points();
        p.dedup_by(|b, a| dist(*a, *b) < 1e-9);
        while p.len() > 1 && dist(p[0], p[p.len() - 1]) < 1e-9 {
            p.pop();
        }
        let n = p.len();
        if n < 4 {
            // A triangle, or too few points to bound anything.
            return n == 3;
        }
        let side = |a: P2, b: P2, c: P2| cross(sub(b, a), sub(c, a));
        for i in 0..n {
            let (a, b) = (p[i], p[(i + 1) % n]);
            // The pieces after the next one, up to the one before this.
            for j in i + 2..n {
                if i == 0 && j == n - 1 {
                    continue;
                }
                let (c, d) = (p[j], p[(j + 1) % n]);
                let (d1, d2) = (side(a, b, c), side(a, b, d));
                let (d3, d4) = (side(c, d, a), side(c, d, b));
                if d1 * d2 <= 0.0 && d3 * d4 <= 0.0 {
                    // Both pieces on one line (all four sides 0) meet only
                    // when they overlap.
                    if d1 == 0.0 && d2 == 0.0 {
                        let along = sub(b, a);
                        let t = |q: P2| (q[0] - a[0]) * along[0] + (q[1] - a[1]) * along[1];
                        let len = along[0] * along[0] + along[1] * along[1];
                        let (tc, td) = (t(c), t(d));
                        if tc.max(td) < 0.0 || tc.min(td) > len {
                            continue;
                        }
                    }
                    return false;
                }
            }
        }
        true
    }

    /// The loop mapped by `map`.
    pub fn map(&self, map: &Affine) -> Loop {
        Loop {
            segs: self.segs.iter().map(|s| s.map(map)).collect(),
        }
    }

    /// Its extent: the lowest and highest corner.
    pub fn bounds(&self) -> [P2; 2] {
        let p = self.points();
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for q in &p {
            for k in 0..2 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
            }
        }
        // Points sample a circle's or an arc's curve; the extremes of a
        // circle are exact.
        for s in &self.segs {
            if let Seg::Circle { center, radius } = s {
                for k in 0..2 {
                    lo[k] = lo[k].min(center[k] - radius);
                    hi[k] = hi[k].max(center[k] + radius);
                }
            }
        }
        [lo, hi]
    }
}

/// An area: its outer loop and the holes in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Area {
    pub outer: Loop,
    pub holes: Vec<Loop>,
}

impl Area {
    pub fn new(outer: Loop) -> Area {
        Area {
            outer,
            holes: Vec::new(),
        }
    }

    pub fn circle(center: P2, radius: f64) -> Area {
        Area::new(Loop::circle(center, radius))
    }

    /// A ring between two radii (a circle when the inner one is none).
    pub fn ring(center: P2, outer: f64, inner: f64) -> Area {
        let mut area = Area::circle(center, outer);
        if inner > 1e-6 {
            area.holes.push(Loop::circle(center, inner));
        }
        area
    }

    /// A band of `width` along a line, with round ends (a track, a drawn
    /// line, a slot); a circle when the line has no length.
    pub fn stadium(a: P2, b: P2, width: f64) -> Area {
        let r = width / 2.0;
        let length = dist(a, b);
        if length < 1e-9 {
            return Area::circle(a, r);
        }
        let d = scale(sub(b, a), 1.0 / length);
        let n = scale([-d[1], d[0]], r);
        let (a_lo, a_hi) = (sub(a, n), add(a, n));
        let (b_lo, b_hi) = (sub(b, n), add(b, n));
        Area::new(Loop {
            segs: vec![
                Seg::Line {
                    start: a_lo,
                    end: b_lo,
                },
                Seg::Arc {
                    center: b,
                    start: b_lo,
                    end: b_hi,
                    ccw: true,
                },
                Seg::Line {
                    start: b_hi,
                    end: a_hi,
                },
                Seg::Arc {
                    center: a,
                    start: a_hi,
                    end: a_lo,
                    ccw: true,
                },
            ],
        })
    }

    /// A stroke of `width` along points in a row: a band with round ends
    /// along each straight piece between them, as the board program
    /// strokes a curve it draws in straight pieces.
    pub fn polyline_stroke(points: &[P2], width: f64) -> Vec<Area> {
        let mut out = Vec::new();
        for pair in points.windows(2) {
            if dist(pair[0], pair[1]) > 1e-9 {
                out.push(Area::stadium(pair[0], pair[1], width));
            }
        }
        if out.is_empty()
            && let Some(p) = points.first()
        {
            out.push(Area::circle(*p, width / 2.0));
        }
        out
    }

    /// A stroke of `width` along a curve: a line's or an arc's band with
    /// round ends, a circle's ring; a cubic curve, and an arc wider than
    /// twice its radius, along its points within [`STROKE_TOLERANCE`].
    pub fn stroke(seg: &Seg, width: f64) -> Vec<Area> {
        match seg {
            Seg::Line { start, end } => vec![Area::stadium(*start, *end, width)],
            Seg::Arc { .. } => match Area::arc_band(seg, width) {
                Some(a) => vec![a],
                None => Area::polyline_stroke(&seg.flatten(STROKE_TOLERANCE), width),
            },
            Seg::Circle { center, radius } => {
                vec![Area::ring(
                    *center,
                    radius + width / 2.0,
                    radius - width / 2.0,
                )]
            }
            Seg::Bezier { .. } => Area::polyline_stroke(&seg.flatten(STROKE_TOLERANCE), width),
        }
    }

    /// A band of `width` along an arc, with round ends; None when it is
    /// wider than twice the arc's radius.
    pub fn arc_band(arc: &Seg, width: f64) -> Option<Area> {
        let Seg::Arc { center, .. } = arc else {
            return None;
        };
        let arc = if arc.sweep() < 0.0 {
            arc.reversed()
        } else {
            arc.clone()
        };
        let Seg::Arc { start, end, .. } = arc else {
            return None;
        };
        let radius = dist(*center, start);
        let r = width / 2.0;
        if radius - r <= 1e-6 {
            return None;
        }
        let s = angle_of(sub(start, *center));
        let e = angle_of(sub(end, *center));
        let at = |angle: f64, rr: f64| add(*center, scale(unit(angle), rr));
        let (o_s, o_e) = (at(s, radius + r), at(e, radius + r));
        let (i_s, i_e) = (at(s, radius - r), at(e, radius - r));
        Some(Area::new(Loop {
            segs: vec![
                Seg::Arc {
                    center: *center,
                    start: o_s,
                    end: o_e,
                    ccw: true,
                },
                Seg::Arc {
                    center: end,
                    start: o_e,
                    end: i_e,
                    ccw: true,
                },
                Seg::Arc {
                    center: *center,
                    start: i_e,
                    end: i_s,
                    ccw: false,
                },
                Seg::Arc {
                    center: start,
                    start: i_s,
                    end: o_s,
                    ccw: true,
                },
            ],
        }))
    }

    /// A rectangle `size` around the origin with corners rounded by
    /// `radius` (none: sharp), in its own coordinates.
    pub fn rounded_rect(size: P2, radius: f64) -> Area {
        let (hx, hy) = (size[0] / 2.0, size[1] / 2.0);
        let r = radius.clamp(0.0, hx.min(hy));
        if r < 1e-9 {
            return Area::new(Loop::polygon(&[[-hx, -hy], [hx, -hy], [hx, hy], [-hx, hy]]));
        }
        if (r - hx).abs() < 1e-9 && (r - hy).abs() < 1e-9 {
            return Area::circle([0.0, 0.0], r);
        }
        let mut segs = Vec::new();
        // Corners counter-clockwise from the lower right, each a quarter
        // arc and the side after it.
        let corners = [
            ([hx - r, -hy + r], -PI / 2.0),
            ([hx - r, hy - r], 0.0),
            ([-hx + r, hy - r], PI / 2.0),
            ([-hx + r, -hy + r], PI),
        ];
        for (i, (c, a)) in corners.iter().enumerate() {
            let start = add(*c, scale(unit(*a), r));
            let end = add(*c, scale(unit(a + PI / 2.0), r));
            segs.push(Seg::Arc {
                center: *c,
                start,
                end,
                ccw: true,
            });
            let (next_c, next_a) = corners[(i + 1) % 4];
            let next = add(next_c, scale(unit(next_a), r));
            if dist(end, next) > 1e-9 {
                segs.push(Seg::Line {
                    start: end,
                    end: next,
                });
            }
        }
        Area::new(Loop { segs })
    }

    /// An oval `size` around the origin: a band along its longer side.
    pub fn oval(size: P2) -> Area {
        if size[0] >= size[1] {
            let h = (size[0] - size[1]) / 2.0;
            Area::stadium([-h, 0.0], [h, 0.0], size[1])
        } else {
            let h = (size[1] - size[0]) / 2.0;
            Area::stadium([0.0, -h], [0.0, h], size[0])
        }
    }

    /// The area mapped by `map`.
    pub fn map(&self, map: &Affine) -> Area {
        Area {
            outer: self.outer.map(map),
            holes: self.holes.iter().map(|h| h.map(map)).collect(),
        }
    }
}

/// Curves joined end to end into closed loops (whole circles alone); and
/// how many curves made no closed loop.
pub fn chain(segs: &[Seg]) -> (Vec<Loop>, usize) {
    let mut loops = Vec::new();
    let mut open = Vec::new();
    for s in segs {
        match s.ends() {
            None => loops.push(Loop {
                segs: vec![s.clone()],
            }),
            Some((a, b)) if dist(a, b) < JOIN_TOLERANCE => {
                // A curve that closes on itself (a polygon's arc): its own
                // loop when it is an arc, else nothing.
                if let Seg::Arc { center, start, .. } = s {
                    loops.push(Loop::circle(*center, dist(*center, *start)));
                }
            }
            Some(_) => open.push(s.clone()),
        }
    }
    let mut used = vec![false; open.len()];
    let mut unclosed = 0;
    for first in 0..open.len() {
        if used[first] {
            continue;
        }
        used[first] = true;
        let mut path = vec![open[first].clone()];
        let (start, _) = open[first].ends().expect("open curves have ends");
        let mut closed = false;
        loop {
            let (_, end) = path.last().expect("not empty").ends().expect("ends");
            if path.len() > 1 && dist(end, start) < JOIN_TOLERANCE {
                closed = true;
                break;
            }
            let next = (0..open.len()).filter(|&i| !used[i]).find_map(|i| {
                let (a, b) = open[i].ends().expect("ends");
                if dist(a, end) < JOIN_TOLERANCE {
                    Some((i, false))
                } else if dist(b, end) < JOIN_TOLERANCE {
                    Some((i, true))
                } else {
                    None
                }
            });
            let Some((i, flip)) = next else {
                break;
            };
            used[i] = true;
            path.push(if flip {
                open[i].reversed()
            } else {
                open[i].clone()
            });
        }
        if closed {
            snap(&mut path);
            loops.push(Loop { segs: path });
        } else {
            unclosed += path.len();
        }
    }
    (loops, unclosed)
}

/// A point on the file's grid of whole nanometres, for matching ends.
type GridPoint = (i64, i64);

/// A point put on that grid.
fn grid(p: P2) -> GridPoint {
    ((p[0] * 1e6).round() as i64, (p[1] * 1e6).round() as i64)
}

/// The areas of a zone fill's outline (mitcad#3009). The file writes each
/// fill as one closed outline in which every hole is joined to the rest by
/// a cut of no width: an edge run once each way. Those pairs of edges
/// bound no copper, so they are left out; the edges that remain, joined
/// end to end in the outline's order (at a corner several loops share, the
/// next edge of the outline after the one that came in), are the fill's
/// outer loop and its holes, nested as [`nest`] does; a loop that comes
/// back to a corner it passed (a hole that touches the outline there) is
/// split at that corner into loops of their own. An outline without
/// cuts that does not touch itself is one area, as written. A cut drawn
/// out in one line and back through a corner on it (where another hole's
/// cut joins it) is matched piece by piece (`split_at_corners`).
pub fn unbridged_areas(segs: &[Seg]) -> Vec<Area> {
    let split = split_at_corners(segs);
    let segs = split.as_slice();
    let n = segs.len();
    let ends: Vec<Option<(GridPoint, GridPoint)>> = segs
        .iter()
        .map(|s| s.ends().map(|(a, b)| (grid(a), grid(b))))
        .collect();
    // The cuts: a line and a later one between the same two points the
    // other way.
    let mut cut = vec![false; n];
    let mut waiting: HashMap<(GridPoint, GridPoint), Vec<usize>> = HashMap::new();
    for (i, s) in segs.iter().enumerate() {
        let (Seg::Line { .. }, Some((a, b))) = (s, ends[i]) else {
            continue;
        };
        if a == b {
            continue;
        }
        if let Some(back) = waiting.get_mut(&(b, a)).and_then(Vec::pop) {
            cut[back] = true;
            cut[i] = true;
        } else {
            waiting.entry((a, b)).or_default().push(i);
        }
    }
    // The edges that remain, by the point they start at.
    let mut starting: HashMap<GridPoint, Vec<usize>> = HashMap::new();
    for i in (0..n).filter(|&i| !cut[i]) {
        if let Some((a, _)) = ends[i] {
            starting.entry(a).or_default().push(i);
        }
    }
    let mut used = cut;
    let mut loops = Vec::new();
    for first in 0..n {
        if used[first] {
            continue;
        }
        used[first] = true;
        let Some((start, _)) = ends[first] else {
            // A whole circle is a loop alone.
            loops.push(Loop {
                segs: vec![segs[first].clone()],
            });
            continue;
        };
        let mut path = vec![first];
        let closed = loop {
            let last = *path.last().expect("not empty");
            let (_, end) = ends[last].expect("an edge with ends");
            if end == start {
                break true;
            }
            // The next edge of the outline after the last one among those
            // that start where it ends.
            let next = starting.get(&end).and_then(|list| {
                list.iter()
                    .copied()
                    .filter(|&j| !used[j])
                    .min_by_key(|&j| (j + n - last) % n)
            });
            let Some(next) = next else {
                break false;
            };
            used[next] = true;
            path.push(next);
        };
        if !closed {
            continue;
        }
        for part in split_at_repeats(&path, &ends) {
            let mut l: Vec<Seg> = part.iter().map(|&i| segs[i].clone()).collect();
            snap(&mut l);
            let l = Loop { segs: l };
            // Two edges that run out and back along one line close no area.
            if l.signed_area().abs() > 1e-9 {
                loops.push(l);
            }
        }
    }
    nest(loops)
}

/// How far (mm) a corner of an outline may lie off one of its lines and
/// still be on it ([`split_at_corners`]): the file's coordinates are whole
/// nanometres, so a corner put where a cut meets a slanted line lies up to
/// some 0.7 nm off it.
const ON_LINE: f64 = 2e-6;

/// The outline's lines cut at the corners of the outline that lie on them
/// between their ends, each line's pieces in its place in the outline's
/// order (mitcad#3009). A cut is drawn out to a hole as one line and back
/// along it; when another hole's cut joins it on the way, the line back
/// is two lines with that corner between them, and the line out has no
/// corner there. Cut at it, the line out is two pieces, each matched by
/// one of the way back. A simple outline has no corner on a line of its
/// own, so it is kept as it is.
fn split_at_corners(segs: &[Seg]) -> Vec<Seg> {
    // The corners (where curves start), sorted by x and by y.
    let mut corners: Vec<P2> = segs.iter().filter_map(|s| s.ends().map(|e| e.0)).collect();
    corners.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    corners.dedup_by(|a, b| grid(*a) == grid(*b));
    let by_x = corners.clone();
    let mut by_y = corners;
    by_y.sort_by(|a, b| a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0])));
    // The corners whose `axis` coordinate lies in [lo, hi].
    let within = |sorted: &[P2], axis: usize, lo: f64, hi: f64| -> std::ops::Range<usize> {
        let from = sorted.partition_point(|p| p[axis] < lo);
        let to = sorted.partition_point(|p| p[axis] <= hi);
        from..to.max(from)
    };
    let mut out = Vec::with_capacity(segs.len());
    for s in segs {
        let Seg::Line { start, end } = *s else {
            out.push(s.clone());
            continue;
        };
        let d = sub(end, start);
        let length = d[0].hypot(d[1]);
        if length <= ON_LINE {
            out.push(s.clone());
            continue;
        }
        // The corners in the line's box, looked for along its narrower
        // side (a cut runs along x or y: a few corners there).
        let lo = [
            start[0].min(end[0]) - ON_LINE,
            start[1].min(end[1]) - ON_LINE,
        ];
        let hi = [
            start[0].max(end[0]) + ON_LINE,
            start[1].max(end[1]) + ON_LINE,
        ];
        let (sorted, axis) = if hi[0] - lo[0] <= hi[1] - lo[1] {
            (&by_x, 0)
        } else {
            (&by_y, 1)
        };
        let (a, b) = (grid(start), grid(end));
        let mut on: Vec<(f64, P2)> = sorted[within(sorted, axis, lo[axis], hi[axis])]
            .iter()
            .filter(|p| {
                let other = 1 - axis;
                p[other] >= lo[other] && p[other] <= hi[other]
            })
            .filter(|p| grid(**p) != a && grid(**p) != b)
            .filter_map(|&p| {
                let v = sub(p, start);
                let along = (v[0] * d[0] + v[1] * d[1]) / length;
                let off = cross(d, v).abs() / length;
                (off <= ON_LINE && along > 0.0 && along < length).then_some((along, p))
            })
            .collect();
        if on.is_empty() {
            out.push(s.clone());
            continue;
        }
        on.sort_by(|x, y| x.0.total_cmp(&y.0));
        on.dedup_by(|x, y| grid(x.1) == grid(y.1));
        let mut from = start;
        for (_, p) in on {
            out.push(Seg::Line {
                start: from,
                end: p,
            });
            from = p;
        }
        out.push(Seg::Line { start: from, end });
    }
    out
}

/// A closed path of edges (their indices) cut where it comes back to a
/// point it passed: each part that leaves a point and returns to it is a
/// loop of its own (a hole that touches the outline at a corner, two
/// pieces that meet at one), the rest the path's own loop.
fn split_at_repeats(path: &[usize], ends: &[Option<(GridPoint, GridPoint)>]) -> Vec<Vec<usize>> {
    let end_of = |e: usize| ends[e].expect("an edge with ends").1;
    let mut parts = Vec::new();
    let mut stack: Vec<usize> = Vec::with_capacity(path.len());
    // Each point on the path so far, at the length of the path there.
    let mut at: HashMap<GridPoint, usize> = HashMap::new();
    if let Some(&first) = path.first() {
        at.insert(ends[first].expect("an edge with ends").0, 0);
    }
    for &e in path {
        stack.push(e);
        let end = end_of(e);
        match at.get(&end).copied() {
            Some(from) => {
                let part: Vec<usize> = stack.drain(from..).collect();
                for &p in &part {
                    at.remove(&end_of(p));
                }
                at.insert(end, from);
                parts.push(part);
            }
            None => {
                at.insert(end, stack.len());
            }
        }
    }
    parts
}

/// Each curve's start moved onto the end of the one before, so that the
/// loop's corners are shared points.
fn snap(path: &mut [Seg]) {
    let n = path.len();
    for i in 0..n {
        let (_, end) = path[i].ends().expect("ends");
        let next = &mut path[(i + 1) % n];
        match next {
            Seg::Line { start, .. } | Seg::Arc { start, .. } => *start = end,
            Seg::Bezier { points } => points[0] = end,
            Seg::Circle { .. } => {}
        }
    }
}

/// Loops as areas: a loop inside an even number of others (none, two, …)
/// is an area's outer loop, and the loops directly inside it its holes.
pub fn nest(loops: Vec<Loop>) -> Vec<Area> {
    let probes: Vec<P2> = loops
        .iter()
        .map(|l| l.points().first().copied().unwrap_or([0.0, 0.0]))
        .collect();
    let areas: Vec<f64> = loops.iter().map(|l| l.signed_area().abs()).collect();
    let n = loops.len();
    // The loops each lies in (only larger ones can hold it).
    let inside: Vec<Vec<usize>> = (0..n)
        .map(|i| {
            (0..n)
                .filter(|&j| j != i && areas[j] > areas[i] && loops[j].contains(probes[i]))
                .collect()
        })
        .collect();
    let mut out: Vec<(usize, Area)> = Vec::new();
    for i in 0..n {
        if inside[i].len().is_multiple_of(2) {
            out.push((i, Area::new(loops[i].clone())));
        }
    }
    for i in 0..n {
        let depth = inside[i].len();
        if !depth.is_multiple_of(2) {
            // The smallest loop around it is its parent.
            let parent = inside[i]
                .iter()
                .copied()
                .min_by(|a, b| areas[*a].total_cmp(&areas[*b]));
            if let Some(p) = parent
                && let Some((_, area)) = out.iter_mut().find(|(k, _)| *k == p)
            {
                area.holes.push(loops[i].clone());
            }
        }
    }
    out.into_iter().map(|(_, a)| a).collect()
}
