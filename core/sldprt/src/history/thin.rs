// SPDX-License-Identifier: MIT
//! Thin extrusions (mitcad#2930): `moExtruThin_c` (adding) and
//! `moCutThin_c` (cutting) extrude walls along their sketch's profile
//! instead of its area. Their depth and end condition are an extrusion's
//! (`D1`, the end condition object); the wall's thickness is `D5`, a
//! second side's `D6` (10 mm where only one side is used) *(the private
//! corpus' twenty thin extrusions: a pipe's 3 mm wall, tubes' 5 mm walls,
//! a belt's 0.01 and 1 mm walls)*.
//!
//! Which side of the profile the wall lies on (inside, outside, centred on
//! it, or on both sides) was not found in the stream; the stored bodies
//! show it: of the profile's first curve, the walls at the offsets each
//! side gives (a line: planes parallel to it; an arc or circle: cylinders
//! about its centre) are looked for among the stored faces. The inside of
//! an open profile (one chain) is as MitCad takes it: the area it encloses
//! with its chord, or, when it is straight, the left of its first curve as
//! drawn.

use super::design::{Cylinder, Plane};
use super::sketch::{Curve, Frame, Sketch};

/// The side of a profile a wall lies on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Wall {
    /// Inside the area the profile encloses (towards its material).
    Inside,
    Outside,
    /// Centred on the profile.
    Center,
    /// On both sides: these thicknesses outside and inside it (m).
    Both {
        outside: f64,
        inside: f64,
    },
}

impl Wall {
    /// The dump's wall location (`thinExtrudeWallLocationOne`): side one
    /// lies inside the profile, side two outside; both sides as the
    /// `.sldprt` import gives them (the replay's `both`).
    pub fn location(self) -> &'static str {
        match self {
            Wall::Inside => "Side1",
            Wall::Outside => "Side2",
            Wall::Center => "Center",
            Wall::Both { .. } => "BothSides",
        }
    }
}

/// The points of the profile (the sketch's curves that are not
/// construction geometry) that end one curve only: none on a closed
/// profile, two on one open chain.
fn loose_ends(s: &Sketch) -> Vec<usize> {
    let mut uses = vec![0usize; s.points.len()];
    for (i, c) in s.curves.iter().enumerate() {
        if s.construction.get(i) == Some(&true) {
            continue;
        }
        if let Curve::Line { start, end }
        | Curve::Arc { start, end, .. }
        | Curve::Spline { start, end, .. } = *c
        {
            for p in [start, end] {
                if let Some(u) = uses.get_mut(p) {
                    *u += 1;
                }
            }
        }
    }
    (0..uses.len()).filter(|&p| uses[p] == 1).collect()
}

/// Whether the profile (the sketch's curves that are not construction
/// geometry) is closed: every end point is shared by two curves.
pub fn closed(s: &Sketch) -> bool {
    let mut uses = vec![0usize; s.points.len()];
    let mut any = false;
    for (i, c) in s.curves.iter().enumerate() {
        if s.construction.get(i) == Some(&true) {
            continue;
        }
        any = true;
        match *c {
            Curve::Line { start, end }
            | Curve::Arc { start, end, .. }
            | Curve::Spline { start, end, .. } => {
                for p in [start, end] {
                    if let Some(u) = uses.get_mut(p) {
                        *u += 1;
                    }
                }
            }
            Curve::Circle { .. } => {}
        }
    }
    any && uses.iter().all(|&u| u == 0 || u == 2)
}

type P2 = (f64, f64);

/// How many straight pieces an arc or circle is drawn with.
const ARC_PIECES: usize = 64;

/// How far inside a circle of radius `r` its pieces may lie (at their
/// middles), so that a point stepped in from the circle is stepped past
/// them.
fn sagitta(r: f64) -> f64 {
    r * (1.0 - (std::f64::consts::PI / ARC_PIECES as f64).cos())
}

/// The profile as straight pieces (sketch coordinates): lines as they
/// are, arcs and circles in [`ARC_PIECES`] pieces.
fn pieces(s: &Sketch) -> Vec<(P2, P2)> {
    let p = |i: usize| (s.points[i].x, s.points[i].y);
    let mut out = Vec::new();
    let mut arc = |c: P2, r: f64, a0: f64, a1: f64| {
        let n = ARC_PIECES;
        for k in 0..n {
            let t = |k: usize| a0 + (a1 - a0) * k as f64 / n as f64;
            let (u, v) = (t(k), t(k + 1));
            out.push((
                (c.0 + r * u.cos(), c.1 + r * u.sin()),
                (c.0 + r * v.cos(), c.1 + r * v.sin()),
            ));
        }
    };
    let mut lines = Vec::new();
    for (i, c) in s.curves.iter().enumerate() {
        if s.construction.get(i) == Some(&true) {
            continue;
        }
        match *c {
            Curve::Line { start, end } => lines.push((p(start), p(end))),
            Curve::Arc { start, end, center } => {
                let (c, a, b) = (p(center), p(start), p(end));
                let a0 = (a.1 - c.1).atan2(a.0 - c.0);
                let mut a1 = (b.1 - c.1).atan2(b.0 - c.0);
                while a1 <= a0 {
                    a1 += std::f64::consts::TAU;
                }
                arc(c, (a.0 - c.0).hypot(a.1 - c.1), a0, a1);
            }
            Curve::Circle { center, seam } => {
                let (c, a) = (p(center), p(seam));
                arc(c, (a.0 - c.0).hypot(a.1 - c.1), 0.0, std::f64::consts::TAU);
            }
            // A spline in as many straight pieces as an arc.
            Curve::Spline { index, .. } => {
                if let Some(sp) = s.splines.get(index) {
                    let n = ARC_PIECES;
                    let at = |k: usize| {
                        let q = sp.point(k as f64 / n as f64);
                        (q.x, q.y)
                    };
                    for k in 0..n {
                        lines.push((at(k), at(k + 1)));
                    }
                }
            }
        }
    }
    out.extend(lines);
    out
}

/// A profile curve's shape for [`curves_run_along`]: a segment, or an arc
/// of a circle from angle `a0` to `a1` (`a1 > a0`; a circle runs a full
/// turn).
enum Shape {
    Segment(P2, P2),
    Round {
        center: P2,
        radius: f64,
        a0: f64,
        a1: f64,
    },
}

/// Whether two of a sketch's profile curves (those that are not
/// construction geometry) run along one another for a length: lines on
/// one line that overlap, arcs or circles on one circle whose spans
/// overlap. A loop of whole curves bounds a sketch's regions by the
/// even-odd rule with each curve counted once per copy, as the sketch's
/// contours do: a square crossed by a circle gives the regions inside an
/// odd number of them. The replay counts curves along one another once
/// (`inside` in `core/import-replay/src/profiles/curves.rs`), so where a
/// sketch draws a contour partly on another (a small rectangle drawn on
/// the corner of a plate's outline, a hole in the plate) a loop of whole
/// curves would select the hole too (mitcad#2930); such a sketch names no
/// loop.
pub fn curves_run_along(s: &Sketch) -> bool {
    let shapes = profile_shapes(s);
    shapes.iter().enumerate().any(|(i, u)| {
        shapes[i + 1..].iter().any(|v| match (u, v) {
            (&Shape::Segment(a, b), &Shape::Segment(c, d)) => segments_overlap(a, b, c, d),
            (
                &Shape::Round {
                    center: c1,
                    radius: r1,
                    a0: s1,
                    a1: e1,
                },
                &Shape::Round {
                    center: c2,
                    radius: r2,
                    a0: s2,
                    a1: e2,
                },
            ) => {
                (c1.0 - c2.0).hypot(c1.1 - c2.1) < TOLERANCE
                    && (r1 - r2).abs() < TOLERANCE
                    && spans_overlap(s1, e1, s2, e2, TOLERANCE / r1.max(TOLERANCE))
            }
            _ => false,
        })
    })
}

/// Whether two of a sketch's profile curves (not construction geometry,
/// splines left out) cross: meet at a point inside both, away from their
/// ends, not touching there (a rectangle across a circle, mitcad#2930).
/// The sketch's contours then overlap and the file's feature extrudes the
/// regions it selected among them, which the even-odd regions of whole
/// curves need not be (a block extruded as the rectangle's part inside
/// the circle, the even-odd rule giving the rest of both); such an
/// addition asks the replay to choose among all the sketch's regions those
/// the stored bodies fill (`_profile_among_all`).
pub fn closed_curves_cross(s: &Sketch) -> bool {
    use std::f64::consts::TAU;
    let shapes = profile_shapes(s);
    // A point at angle `at` of a round, away from its ends.
    let on_round = |a0: f64, a1: f64, r: f64, at: f64| {
        let span = a1 - a0;
        if span >= TAU - 1e-12 {
            return true;
        }
        let slack = TOLERANCE / r.max(TOLERANCE);
        let t = (at - a0).rem_euclid(TAU);
        t > slack && t < span - slack
    };
    // The points where segment `ab` crosses the circle about `c` of radius
    // `r` inside the segment (the line through it not touching it).
    let segment_circle = |a: P2, b: P2, c: P2, r: f64| -> Vec<P2> {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = dx.hypot(dy);
        if len < TOLERANCE {
            return Vec::new();
        }
        let (ux, uy) = (dx / len, dy / len);
        // Foot of the centre on the line, and its distance off it.
        let foot = (c.0 - a.0) * ux + (c.1 - a.1) * uy;
        let off = ((c.0 - a.0) * uy - (c.1 - a.1) * ux).abs();
        if off > r - TOLERANCE {
            return Vec::new();
        }
        let half = (r * r - off * off).sqrt();
        [foot - half, foot + half]
            .into_iter()
            .filter(|&t| t > TOLERANCE && t < len - TOLERANCE)
            .map(|t| (a.0 + t * ux, a.1 + t * uy))
            .collect()
    };
    let angle = |c: P2, q: P2| (q.1 - c.1).atan2(q.0 - c.0);
    shapes.iter().enumerate().any(|(i, u)| {
        shapes[i + 1..].iter().any(|v| match (u, v) {
            (&Shape::Segment(a, b), &Shape::Segment(c, d)) => {
                let cross =
                    |o: P2, p: P2, q: P2| (p.0 - o.0) * (q.1 - o.1) - (p.1 - o.1) * (q.0 - o.0);
                let (l1, l2) = ((b.0 - a.0).hypot(b.1 - a.1), (d.0 - c.0).hypot(d.1 - c.1));
                if l1 < TOLERANCE || l2 < TOLERANCE {
                    return false;
                }
                // Signed distances of each segment's ends off the other's
                // line: opposite sides, each beyond the tolerance.
                let (c_off, d_off) = (cross(a, b, c) / l1, cross(a, b, d) / l1);
                let (a_off, b_off) = (cross(c, d, a) / l2, cross(c, d, b) / l2);
                c_off.abs() > TOLERANCE
                    && d_off.abs() > TOLERANCE
                    && a_off.abs() > TOLERANCE
                    && b_off.abs() > TOLERANCE
                    && (c_off > 0.0) != (d_off > 0.0)
                    && (a_off > 0.0) != (b_off > 0.0)
            }
            (
                &Shape::Segment(a, b),
                &Shape::Round {
                    center,
                    radius,
                    a0,
                    a1,
                },
            )
            | (
                &Shape::Round {
                    center,
                    radius,
                    a0,
                    a1,
                },
                &Shape::Segment(a, b),
            ) => segment_circle(a, b, center, radius)
                .into_iter()
                .any(|q| on_round(a0, a1, radius, angle(center, q))),
            (
                &Shape::Round {
                    center: c1,
                    radius: r1,
                    a0: s1,
                    a1: e1,
                },
                &Shape::Round {
                    center: c2,
                    radius: r2,
                    a0: s2,
                    a1: e2,
                },
            ) => {
                let d = (c2.0 - c1.0).hypot(c2.1 - c1.1);
                if d <= (r1 - r2).abs() + TOLERANCE || d >= r1 + r2 - TOLERANCE {
                    return false;
                }
                // The two points where the circles meet.
                let along = (d * d + r1 * r1 - r2 * r2) / (2.0 * d);
                let h = (r1 * r1 - along * along).max(0.0).sqrt();
                let (ux, uy) = ((c2.0 - c1.0) / d, (c2.1 - c1.1) / d);
                let m = (c1.0 + along * ux, c1.1 + along * uy);
                [(m.0 - h * uy, m.1 + h * ux), (m.0 + h * uy, m.1 - h * ux)]
                    .into_iter()
                    .any(|q| {
                        on_round(s1, e1, r1, angle(c1, q)) && on_round(s2, e2, r2, angle(c2, q))
                    })
            }
        })
    })
}

/// A sketch's profile curves (not construction geometry) as segments and
/// rounds, splines left out.
fn profile_shapes(s: &Sketch) -> Vec<Shape> {
    let p = |i: usize| (s.points[i].x, s.points[i].y);
    s.curves
        .iter()
        .enumerate()
        .filter(|(i, _)| s.construction.get(*i) != Some(&true))
        .filter(|(_, c)| !matches!(c, Curve::Spline { .. }))
        .map(|(_, c)| match *c {
            Curve::Line { start, end } | Curve::Spline { start, end, .. } => {
                Shape::Segment(p(start), p(end))
            }
            Curve::Arc { start, end, center } => {
                let (c, a, b) = (p(center), p(start), p(end));
                let a0 = (a.1 - c.1).atan2(a.0 - c.0);
                let mut a1 = (b.1 - c.1).atan2(b.0 - c.0);
                while a1 <= a0 {
                    a1 += std::f64::consts::TAU;
                }
                Shape::Round {
                    center: c,
                    radius: (a.0 - c.0).hypot(a.1 - c.1),
                    a0,
                    a1,
                }
            }
            Curve::Circle { center, seam } => {
                let (c, a) = (p(center), p(seam));
                Shape::Round {
                    center: c,
                    radius: (a.0 - c.0).hypot(a.1 - c.1),
                    a0: 0.0,
                    a1: std::f64::consts::TAU,
                }
            }
        })
        .collect()
}

/// Whether segments `ab` and `cd` lie on one line and overlap for more
/// than [`TOLERANCE`].
fn segments_overlap(a: P2, b: P2, c: P2, d: P2) -> bool {
    let r = (b.0 - a.0, b.1 - a.1);
    let len = r.0.hypot(r.1);
    if len < TOLERANCE {
        return false;
    }
    let (ux, uy) = (r.0 / len, r.1 / len);
    // Distance of c and d from ab's line, and where they lie along it.
    let off = |q: P2| ((q.0 - a.0) * uy - (q.1 - a.1) * ux).abs();
    let along = |q: P2| (q.0 - a.0) * ux + (q.1 - a.1) * uy;
    if off(c) > TOLERANCE || off(d) > TOLERANCE {
        return false;
    }
    let (t0, t1) = (along(c).min(along(d)), along(c).max(along(d)));
    t1.min(len) - t0.max(0.0) > TOLERANCE
}

/// Whether the angle spans `[s1, e1]` and `[s2, e2]` (each less than a
/// turn past its start, or a full turn) overlap for more than `slack`.
fn spans_overlap(s1: f64, e1: f64, s2: f64, e2: f64, slack: f64) -> bool {
    use std::f64::consts::TAU;
    // The second span moved by whole turns to each place it can meet the
    // first.
    (-2..=2).any(|k| {
        let shift = f64::from(k) * TAU;
        e1.min(e2 + shift) - s1.max(s2 + shift) > slack
    })
}

/// Whether one of a sketch's profile curves (not construction geometry)
/// ends inside another, away from that one's ends: a line run up to the
/// middle of another line or onto a circle without splitting it (a slot's
/// sides ending on a keyway's top line, mitcad#2930). The sketch's
/// contours then do not follow the even-odd rule over whole curves: the
/// curve that ends there bounds a region on one side only, and a loop of
/// whole curves would take other regions than the file's (a sprocket's
/// slot and the holes of its other teeth); such an extrusion asks the
/// replay to keep the regions the stored bodies fill
/// (`_profile_by_stored_bodies`).
pub fn curve_ends_inside_another(s: &Sketch) -> bool {
    let p = |i: usize| s.points.get(i).map(|q| (q.x, q.y));
    let profile: Vec<&Curve> = s
        .curves
        .iter()
        .enumerate()
        .filter(|(i, _)| s.construction.get(*i) != Some(&true))
        .map(|(_, c)| c)
        .collect();
    let ends = |c: &Curve| -> Vec<P2> {
        match *c {
            Curve::Line { start, end }
            | Curve::Arc { start, end, .. }
            | Curve::Spline { start, end, .. } => {
                [p(start), p(end)].into_iter().flatten().collect()
            }
            Curve::Circle { .. } => Vec::new(),
        }
    };
    let near = |a: P2, b: P2| (a.0 - b.0).hypot(a.1 - b.1) < TOLERANCE;
    // Whether `q` lies on curve `c` away from its ends.
    let inside = |q: P2, c: &Curve| -> bool {
        if ends(c).iter().any(|e| near(*e, q)) {
            return false;
        }
        match *c {
            Curve::Line { start, end } => {
                let (Some(a), Some(b)) = (p(start), p(end)) else {
                    return false;
                };
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let len = dx.hypot(dy);
                if len < TOLERANCE {
                    return false;
                }
                let t = ((q.0 - a.0) * dx + (q.1 - a.1) * dy) / (len * len);
                let off = ((q.0 - a.0) * dy - (q.1 - a.1) * dx).abs() / len;
                off < TOLERANCE && t > 0.0 && t < 1.0
            }
            Curve::Circle { center, seam } => {
                let (Some(c), Some(e)) = (p(center), p(seam)) else {
                    return false;
                };
                let r = (e.0 - c.0).hypot(e.1 - c.1);
                ((q.0 - c.0).hypot(q.1 - c.1) - r).abs() < TOLERANCE
            }
            Curve::Arc { start, end, center } => {
                let (Some(a), Some(b), Some(c)) = (p(start), p(end), p(center)) else {
                    return false;
                };
                let r = (a.0 - c.0).hypot(a.1 - c.1);
                if ((q.0 - c.0).hypot(q.1 - c.1) - r).abs() >= TOLERANCE {
                    return false;
                }
                // Counterclockwise from start to end.
                let angle = |v: P2| (v.1 - c.1).atan2(v.0 - c.0);
                let tau = std::f64::consts::TAU;
                let span = (angle(b) - angle(a)).rem_euclid(tau);
                let at = (angle(q) - angle(a)).rem_euclid(tau);
                at > 0.0 && at < span
            }
            Curve::Spline { .. } => false,
        }
    };
    profile.iter().enumerate().any(|(i, c)| {
        ends(c).into_iter().any(|q| {
            profile
                .iter()
                .enumerate()
                .any(|(j, other)| j != i && inside(q, other))
        })
    })
}

/// Whether one of a sketch's profile curves (not construction geometry)
/// has an open end: one no other profile curve's end meets (an edge of
/// the body converted into the sketch, an arc of a bore's rim across a
/// rectangle, mitcad#2930). Its loops then do not close by themselves and
/// the even-odd regions of whole curves need not be the file's; a cut of
/// such a sketch asks the replay to keep the regions it emptied
/// (`_profile_by_stored_bodies`).
pub fn curve_end_open(s: &Sketch) -> bool {
    let p = |i: usize| s.points.get(i).map(|q| (q.x, q.y));
    let ends: Vec<(usize, P2)> = s
        .curves
        .iter()
        .enumerate()
        .filter(|(i, _)| s.construction.get(*i) != Some(&true))
        .flat_map(|(i, c)| {
            let pair = match *c {
                Curve::Line { start, end }
                | Curve::Arc { start, end, .. }
                | Curve::Spline { start, end, .. } => vec![p(start), p(end)],
                Curve::Circle { .. } => Vec::new(),
            };
            pair.into_iter().flatten().map(move |q| (i, q))
        })
        .collect();
    let near = |a: P2, b: P2| (a.0 - b.0).hypot(a.1 - b.1) < TOLERANCE;
    // No other end there (another curve's, or the curve's own other end).
    ends.iter().enumerate().any(|(k, &(_, q))| {
        !ends
            .iter()
            .enumerate()
            .any(|(m, &(_, r))| m != k && near(q, r))
    })
}

/// Whether a point lies inside the closed profile (even-odd).
fn inside(pieces: &[(P2, P2)], p: P2) -> bool {
    let mut odd = false;
    for &(a, b) in pieces {
        if (a.1 > p.1) != (b.1 > p.1) {
            let x = a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0);
            if x > p.0 {
                odd = !odd;
            }
        }
    }
    odd
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// How far from a profile curve a wall's stored face is looked for.
const TOLERANCE: f64 = 1e-6;
/// The step off a curve that tells the profile's inside.
const PROBE: f64 = 1e-5;

/// The side of the profile the wall of `thickness` lies on, by the stored
/// faces; `second` is the second side's thickness (`D6`).
pub fn wall(
    s: &Sketch,
    frame: &Frame,
    thickness: f64,
    second: Option<f64>,
    cylinders: &[Cylinder],
    planes: &[Plane],
) -> Result<Wall, String> {
    let mut pieces = pieces(s);
    // An open profile: one chain, closed by its chord.
    let open = !closed(s);
    if open {
        let ends = loose_ends(s);
        let [a, b] = ends[..] else {
            return Err("a thin wall along several open chains is not translated yet".into());
        };
        pieces.push((
            (s.points[a].x, s.points[a].y),
            (s.points[b].x, s.points[b].y),
        ));
    }
    // A straight chain encloses nothing: its inside is the left of its
    // first curve as drawn.
    let straight = open && {
        let (a, b) = pieces[0];
        let len = (b.0 - a.0).hypot(b.1 - a.1);
        len > 0.0
            && pieces.iter().all(|&(p, q)| {
                [p, q].iter().all(|r| {
                    ((b.0 - a.0) * (r.1 - a.1) - (b.1 - a.1) * (r.0 - a.0)).abs() / len < TOLERANCE
                })
            })
    };
    let model = |x: f64, y: f64| -> [f64; 3] {
        std::array::from_fn(|r| {
            frame.rotation[r][0] * x + frame.rotation[r][1] * y + frame.origin[r]
        })
    };
    let normal = frame.axis(2);
    let first = s
        .curves
        .iter()
        .enumerate()
        .find(|(i, _)| s.construction.get(*i) != Some(&true))
        .map(|(_, c)| *c)
        .ok_or("its profile has no curve")?;
    let p = |i: usize| (s.points[i].x, s.points[i].y);
    // Whether a stored face lies at `offset` from the curve, outwards
    // positive.
    let found: Box<dyn Fn(f64) -> bool + '_> = match first {
        Curve::Spline { .. } => {
            return Err(
                "a thin wall whose profile starts with a spline is not translated yet".into(),
            );
        }
        Curve::Line { start, end } => {
            let (a, b) = (p(start), p(end));
            let len = (b.0 - a.0).hypot(b.1 - a.1);
            if len < TOLERANCE {
                return Err("its profile's first line has no length".into());
            }
            let left = (-(b.1 - a.1) / len, (b.0 - a.0) / len);
            let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            let out =
                if straight || inside(&pieces, (mid.0 + PROBE * left.0, mid.1 + PROBE * left.1)) {
                    (-left.0, -left.1)
                } else {
                    left
                };
            let o = model(mid.0, mid.1);
            let n: [f64; 3] = std::array::from_fn(|r| {
                frame.rotation[r][0] * out.0 + frame.rotation[r][1] * out.1
            });
            Box::new(move |offset: f64| {
                planes.iter().any(|q| {
                    let w: [f64; 3] = std::array::from_fn(|r| q.origin[r] - o[r] - offset * n[r]);
                    dot(q.normal, n).abs() > 1.0 - 1e-9 && dot(w, n).abs() < TOLERANCE
                })
            })
        }
        Curve::Arc {
            start: on, center, ..
        }
        | Curve::Circle { center, seam: on } => {
            let (c, a) = (p(center), p(on));
            let r = (a.0 - c.0).hypot(a.1 - c.1);
            if r < TOLERANCE {
                return Err("its profile's first arc has no radius".into());
            }
            let u = ((a.0 - c.0) / r, (a.1 - c.1) / r);
            // The profile's inside towards the centre: walls outwards grow.
            // The step clears the pieces the arc is drawn with.
            let step = PROBE + 2.0 * sagitta(r);
            let grows = if inside(&pieces, (a.0 - step * u.0, a.1 - step * u.1)) {
                1.0
            } else {
                -1.0
            };
            let centre = model(c.0, c.1);
            Box::new(move |offset: f64| {
                let radius = r + grows * offset;
                radius > TOLERANCE
                    && cylinders.iter().any(|q| {
                        let w: [f64; 3] = std::array::from_fn(|k| centre[k] - q.origin[k]);
                        let along = dot(w, q.axis);
                        let off: [f64; 3] = std::array::from_fn(|k| w[k] - along * q.axis[k]);
                        dot(q.axis, normal).abs() > 1.0 - 1e-9
                            && dot(off, off).sqrt() < TOLERANCE
                            && (q.radius - radius).abs() < TOLERANCE
                    })
            })
        }
    };
    let t = thickness;
    let sides = [
        (Wall::Inside, [0.0, -t]),
        (Wall::Outside, [0.0, t]),
        (Wall::Center, [-t / 2.0, t / 2.0]),
    ];
    let matching: Vec<Wall> = sides
        .iter()
        .filter(|(_, offsets)| offsets.iter().all(|o| found(*o)))
        .map(|(w, _)| *w)
        .collect();
    match matching[..] {
        [w] => Ok(w),
        [] => {
            // Walls on both sides: D5 on one, D6 on the other.
            let both = second.and_then(|t2| {
                let first_out = found(t) && found(-t2);
                let second_out = found(t2) && found(-t);
                match (first_out, second_out) {
                    (true, false) => Some(Wall::Both {
                        outside: t,
                        inside: t2,
                    }),
                    (false, true) => Some(Wall::Both {
                        outside: t2,
                        inside: t,
                    }),
                    _ => None,
                }
            });
            both.ok_or_else(|| "its wall was not found on the stored bodies".into())
        }
        _ => Err("its wall's side is not told apart on the stored bodies".into()),
    }
}

#[cfg(test)]
mod open_end_tests {
    use super::super::sketch::{Curve, Point, Sketch};
    use super::curve_end_open;

    /// A 10 × 10 rectangle (metres): its corners each two lines' ends.
    fn rectangle() -> Sketch {
        let at = |x: f64, y: f64| Point { x, y };
        Sketch {
            points: vec![at(0.0, 0.0), at(0.01, 0.0), at(0.01, 0.01), at(0.0, 0.01)],
            curves: (0..4)
                .map(|k| Curve::Line {
                    start: k,
                    end: (k + 1) % 4,
                })
                .collect(),
            construction: vec![false; 4],
            ..Sketch::default()
        }
    }

    /// A closed rectangle has no open end; an arc across it (a bore's rim
    /// converted into the sketch) ending outside it has two; the same arc
    /// as construction geometry none.
    #[test]
    fn a_curve_with_an_end_no_other_meets() {
        let mut s = rectangle();
        assert!(!curve_end_open(&s));
        s.points.extend([
            Point { x: 0.005, y: -0.02 },
            Point { x: 0.02, y: 0.005 },
            Point { x: -0.01, y: 0.005 },
        ]);
        s.curves.push(Curve::Arc {
            start: 5,
            end: 6,
            center: 4,
        });
        s.construction.push(false);
        assert!(curve_end_open(&s));
        s.construction[4] = true;
        assert!(!curve_end_open(&s));
    }

    /// A rectangle across a circle crosses it; the same circle inside the
    /// rectangle, touching its side, or as construction geometry does not;
    /// two lines meeting at a corner do not cross, two through each other's
    /// middles do; an arc crosses only where its span reaches the line.
    #[test]
    fn curves_that_cross_one_another() {
        use super::closed_curves_cross;
        let mut s = rectangle();
        assert!(!closed_curves_cross(&s));
        // A circle of radius 6 mm about the rectangle's corner (0, 0).
        s.points
            .extend([Point { x: 0.0, y: 0.0 }, Point { x: 0.006, y: 0.0 }]);
        s.curves.push(Curve::Circle { center: 4, seam: 5 });
        s.construction.push(false);
        assert!(closed_curves_cross(&s));
        s.construction[4] = true;
        assert!(!closed_curves_cross(&s));
        // A circle of radius 5 mm about the middle, touching every side.
        s.points.push(Point { x: 0.005, y: 0.005 });
        s.points.push(Point { x: 0.01, y: 0.005 });
        s.curves.push(Curve::Circle { center: 6, seam: 7 });
        s.construction.push(false);
        assert!(!closed_curves_cross(&s));
        // An arc about (5, -3) mm of radius 5 mm, from its right through
        // its bottom to its left (below the rectangle): no crossing; from
        // its left through its top to its right: across the bottom side.
        let mut s = rectangle();
        s.points.extend([
            Point {
                x: 0.005,
                y: -0.003,
            },
            Point { x: 0.01, y: -0.003 },
            Point { x: 0.0, y: -0.003 },
        ]);
        s.curves.push(Curve::Arc {
            start: 6,
            end: 5,
            center: 4,
        });
        s.construction.push(false);
        assert!(!closed_curves_cross(&s));
        s.curves[4] = Curve::Arc {
            start: 5,
            end: 6,
            center: 4,
        };
        assert!(closed_curves_cross(&s));
        // The rectangle's diagonals cross; one alone meets the sides at
        // their ends only.
        let mut s = rectangle();
        s.curves.push(Curve::Line { start: 0, end: 2 });
        s.construction.push(false);
        assert!(!closed_curves_cross(&s));
        s.curves.push(Curve::Line { start: 1, end: 3 });
        s.construction.push(false);
        assert!(closed_curves_cross(&s));
    }
}
