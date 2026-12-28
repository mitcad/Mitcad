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
//! about its centre) are looked for among the stored faces. Where only one
//! of a wall's two sides is stored (the other lay outside the body it was
//! cut from, or was cut away since), that face's own side tells it: a cut's
//! outward normal points into the space the wall emptied, an addition's out
//! of the wall *(NIST's FTC 7: four cuts along a plate's slanted edges, one
//! wall each; mitcad#6526)*. The inside of
//! an open profile (one chain) is as MitCad takes it: the area it encloses
//! with its chord, or, when it is straight, the left of its first curve as
//! drawn.

use super::design::{Cylinder, Plane};
use super::faces::StoredFace;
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

/// The points where two shapes meet: where they cross or touch, and an end
/// of one on the other. (Shapes along one another meet at more than points:
/// only their ends are found.)
fn meetings(u: &Shape, v: &Shape) -> Vec<P2> {
    use std::f64::consts::TAU;
    let near = |a: P2, b: P2| (a.0 - b.0).hypot(a.1 - b.1);
    let ends = |s: &Shape| match *s {
        Shape::Segment(a, b) => vec![a, b],
        Shape::Round { a0, a1, .. } if a1 - a0 >= TAU - 1e-12 => Vec::new(),
        Shape::Round {
            center,
            radius,
            a0,
            a1,
        } => [a0, a1]
            .map(|a| (center.0 + radius * a.cos(), center.1 + radius * a.sin()))
            .to_vec(),
    };
    let on = |q: P2, s: &Shape| match *s {
        Shape::Segment(a, b) => {
            let d = (b.0 - a.0, b.1 - a.1);
            let len2 = d.0 * d.0 + d.1 * d.1;
            let t = if len2 > 0.0 {
                (((q.0 - a.0) * d.0 + (q.1 - a.1) * d.1) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            near(q, (a.0 + t * d.0, a.1 + t * d.1)) < TOLERANCE
        }
        Shape::Round {
            center,
            radius,
            a0,
            a1,
        } => {
            let slack = TOLERANCE / radius.max(TOLERANCE);
            let t = ((q.1 - center.1).atan2(q.0 - center.0) - a0).rem_euclid(TAU);
            (near(q, center) - radius).abs() < TOLERANCE
                && (t <= a1 - a0 + slack || t >= TAU - slack)
        }
    };
    // Where the whole lines and circles meet.
    let mut points = match (u, v) {
        (&Shape::Segment(a, b), &Shape::Segment(c, d)) => {
            let (r, s) = ((b.0 - a.0, b.1 - a.1), (d.0 - c.0, d.1 - c.1));
            let across = r.0 * s.1 - r.1 * s.0;
            if across.abs() <= 1e-12 * r.0.hypot(r.1) * s.0.hypot(s.1) {
                Vec::new()
            } else {
                let t = ((c.0 - a.0) * s.1 - (c.1 - a.1) * s.0) / across;
                vec![(a.0 + t * r.0, a.1 + t * r.1)]
            }
        }
        (&Shape::Segment(a, b), &Shape::Round { center, radius, .. })
        | (&Shape::Round { center, radius, .. }, &Shape::Segment(a, b)) => {
            let len = near(a, b);
            let way = ((b.0 - a.0) / len, (b.1 - a.1) / len);
            let foot = (center.0 - a.0) * way.0 + (center.1 - a.1) * way.1;
            let off = near(center, (a.0 + foot * way.0, a.1 + foot * way.1));
            if len < TOLERANCE || off > radius + TOLERANCE {
                Vec::new()
            } else {
                let half = (radius * radius - off * off).max(0.0).sqrt();
                [foot - half, foot + half]
                    .map(|t| (a.0 + t * way.0, a.1 + t * way.1))
                    .to_vec()
            }
        }
        (
            &Shape::Round {
                center: c1,
                radius: r1,
                ..
            },
            &Shape::Round {
                center: c2,
                radius: r2,
                ..
            },
        ) => {
            let d = near(c1, c2);
            if d < TOLERANCE || d < (r1 - r2).abs() - TOLERANCE || d > r1 + r2 + TOLERANCE {
                Vec::new()
            } else {
                let t = (d * d + r1 * r1 - r2 * r2) / (2.0 * d);
                let h = (r1 * r1 - t * t).max(0.0).sqrt();
                let way = ((c2.0 - c1.0) / d, (c2.1 - c1.1) / d);
                [h, -h]
                    .map(|h| (c1.0 + t * way.0 - h * way.1, c1.1 + t * way.1 + h * way.0))
                    .to_vec()
            }
        }
    };
    points.extend(ends(u));
    points.extend(ends(v));
    let mut out: Vec<P2> = Vec::new();
    for q in points {
        if on(q, u) && on(q, v) && !out.iter().any(|&p| near(p, q) < 2.0 * TOLERANCE) {
            out.push(q);
        }
    }
    out
}

/// The profile curves (not construction geometry) that bound no area: open
/// ones that meet the others at fewer than two points, again without those
/// found, until none is left (two lines drawn across each other beside a
/// slot's outline: NIST's CTC 2, mitcad#6526). The even-odd rule over whole
/// curves would count them all the same. None where every curve is such a
/// one (an open profile), or where the sketch has splines or curves along one
/// another, whose meetings are not found here.
pub fn loose_curves(s: &Sketch) -> Vec<usize> {
    let drawn: Vec<usize> = (0..s.curves.len())
        .filter(|&k| s.construction.get(k) != Some(&true))
        .collect();
    if drawn
        .iter()
        .any(|&k| matches!(s.curves[k], Curve::Spline { .. }))
        || curves_run_along(s)
    {
        return Vec::new();
    }
    let shapes = profile_shapes(s);
    let open = |shape: &Shape| match *shape {
        Shape::Segment(..) => true,
        Shape::Round { a0, a1, .. } => a1 - a0 < std::f64::consts::TAU - 1e-12,
    };
    let mut kept: Vec<usize> = (0..shapes.len()).collect();
    loop {
        let bounds = |k: usize| {
            let mut met: Vec<P2> = Vec::new();
            for &j in kept.iter().filter(|&&j| j != k) {
                for q in meetings(&shapes[k], &shapes[j]) {
                    if !met
                        .iter()
                        .any(|p| (p.0 - q.0).hypot(p.1 - q.1) < 2.0 * TOLERANCE)
                    {
                        met.push(q);
                    }
                }
            }
            met.len() >= 2
        };
        let left: Vec<usize> = kept
            .iter()
            .copied()
            .filter(|&k| !open(&shapes[k]) || bounds(k))
            .collect();
        if left.len() == kept.len() {
            break;
        }
        kept = left;
    }
    if kept.is_empty() {
        return Vec::new();
    }
    (0..shapes.len())
        .filter(|k| !kept.contains(k))
        .map(|k| drawn[k])
        .collect()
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
/// How far from square (the cosine) a way off the outline may be.
const SQUARE: f64 = 1e-4;

/// The sketch with points that lie on one another as one point, so that its
/// curves meet by their numbers.
fn joined(s: &Sketch) -> Sketch {
    let first = |p: usize| -> usize {
        let Some(q) = s.points.get(p) else {
            return p;
        };
        (0..p)
            .find(|&k| (s.points[k].x - q.x).hypot(s.points[k].y - q.y) < TOLERANCE)
            .unwrap_or(p)
    };
    let mut out = s.clone();
    for c in &mut out.curves {
        if let Curve::Line { start, end }
        | Curve::Arc { start, end, .. }
        | Curve::Spline { start, end, .. } = c
        {
            (*start, *end) = (first(*start), first(*end));
        }
    }
    out
}

/// The profile's curves in groups that join end to end.
fn chains(s: &Sketch) -> Vec<Vec<usize>> {
    let ends = |k: usize| match s.curves[k] {
        Curve::Line { start, end }
        | Curve::Arc { start, end, .. }
        | Curve::Spline { start, end, .. } => vec![start, end],
        Curve::Circle { .. } => Vec::new(),
    };
    let mut out: Vec<(Vec<usize>, Vec<usize>)> = Vec::new();
    for k in (0..s.curves.len()).filter(|&k| s.construction.get(k) != Some(&true)) {
        let points = ends(k);
        let (mut mine, rest): (Vec<_>, Vec<_>) = out
            .into_iter()
            .partition(|(_, at)| at.iter().any(|p| points.contains(p)));
        out = rest;
        let mut chain = (vec![k], points);
        for (curves, at) in mine.drain(..) {
            chain.0.extend(curves);
            chain.1.extend(at);
        }
        chain.0.sort_unstable();
        out.push(chain);
    }
    out.sort_by_key(|(curves, _)| curves[0]);
    out.into_iter().map(|(curves, _)| curves).collect()
}

/// The sketch with only the curves `kept` drawn, the others construction
/// geometry.
pub fn only(s: &Sketch, kept: &[usize]) -> Sketch {
    Sketch {
        construction: (0..s.curves.len())
            .map(|k| s.construction.get(k) == Some(&true) || !kept.contains(&k))
            .collect(),
        ..s.clone()
    }
}

/// Whether stepping from the point `at` of the profile's outline along `way`
/// (sketch coordinates, square to the outline there) leads out of the
/// profile: None where no closed chain of it runs there square to `way`,
/// or that chain lies inside another (it may bound a hole).
pub fn leads_out(s: &Sketch, at: (f64, f64), way: (f64, f64)) -> Option<bool> {
    let s = &joined(s);
    let p = |i: usize| (s.points[i].x, s.points[i].y);
    let size = way.0.hypot(way.1);
    if size.is_nan() || size <= 0.0 {
        return None;
    }
    let way = (way.0 / size, way.1 / size);
    let square = |d: P2| (d.0 * way.0 + d.1 * way.1).abs() < SQUARE;
    let all = chains(s);
    let mut found: Option<bool> = None;
    for (n, chain) in all.iter().enumerate() {
        let own = only(s, chain);
        if !closed(&own) {
            continue;
        }
        let outline = pieces(&own);
        for &k in chain {
            // A point of the curve and one a step along `way` from it.
            let (on, step) = match s.curves[k] {
                Curve::Line { start, end } => {
                    let (a, b) = (p(start), p(end));
                    let len = (b.0 - a.0).hypot(b.1 - a.1);
                    if len < TOLERANCE {
                        continue;
                    }
                    let d = ((b.0 - a.0) / len, (b.1 - a.1) / len);
                    let v = (at.0 - a.0, at.1 - a.1);
                    let t = v.0 * d.0 + v.1 * d.1;
                    if !square(d)
                        || (v.0 * d.1 - v.1 * d.0).abs() > TOLERANCE
                        || t < -TOLERANCE
                        || t > len + TOLERANCE
                    {
                        continue;
                    }
                    (((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0), (way, PROBE))
                }
                Curve::Arc { center, .. } | Curve::Circle { center, .. } => {
                    let c = p(center);
                    let (from, to) = match s.curves[k] {
                        Curve::Arc { start, end, .. } => (p(start), p(end)),
                        Curve::Circle { seam, .. } => (p(seam), p(seam)),
                        _ => continue,
                    };
                    let r = (from.0 - c.0).hypot(from.1 - c.1);
                    let v = (at.0 - c.0, at.1 - c.1);
                    if r < TOLERANCE
                        || (v.0.hypot(v.1) - r).abs() > TOLERANCE
                        || !square((-v.1 / r, v.0 / r))
                    {
                        continue;
                    }
                    let angle = |q: P2| (q.1 - c.1).atan2(q.0 - c.0);
                    let turn = |q: P2| (angle(q) - angle(from)).rem_euclid(std::f64::consts::TAU);
                    let span = match turn(to) {
                        t if t * r > TOLERANCE => t,
                        _ => std::f64::consts::TAU,
                    };
                    let near = |q: P2| (q.0 - at.0).hypot(q.1 - at.1) < TOLERANCE;
                    if turn(at) > span && !near(from) && !near(to) {
                        continue;
                    }
                    let middle = angle(from) + span / 2.0;
                    let u = (middle.cos(), middle.sin());
                    let sign = if v.0 * way.0 + v.1 * way.1 > 0.0 {
                        1.0
                    } else {
                        -1.0
                    };
                    (
                        (c.0 + r * u.0, c.1 + r * u.1),
                        (
                            (sign * u.0, sign * u.1),
                            // (Clear of the pieces the arc is drawn with.)
                            PROBE + 2.0 * sagitta(r),
                        ),
                    )
                }
                Curve::Spline { .. } => continue,
            };
            let nested = all.iter().enumerate().any(|(m, other)| {
                let other = only(s, other);
                m != n && closed(&other) && inside(&pieces(&other), on)
            });
            if nested {
                return None;
            }
            let (d, h) = step;
            let out = !inside(&outline, (on.0 + h * d.0, on.1 + h * d.1));
            if found.is_some_and(|f| f != out) {
                return None;
            }
            found = Some(out);
        }
    }
    found
}

/// The faces a thin extrusion's own feature names on the stored bodies.
#[derive(Debug, Clone, Copy)]
pub struct Own<'a> {
    pub faces: &'a [StoredFace],
    pub feature: u32,
    pub cut: bool,
}

impl<'a> Own<'a> {
    fn named(&self) -> impl Iterator<Item = &'a StoredFace> + use<'a> {
        let id = i64::from(self.feature);
        self.faces
            .iter()
            .filter(move |f| f.ids.iter().any(|n| n.get(1) == Some(&id)))
    }
}

/// The wall whose sides `seen` are: stored faces at these offsets from the
/// curve (outwards positive), each with whether its outward normal points
/// outwards. A cut's wall lies where its faces' normals point, an
/// addition's behind them. None where no wall or several have such a side.
fn wall_by_one_side(
    seen: &[(f64, bool)],
    thickness: f64,
    second: Option<f64>,
    cut: bool,
) -> Option<Wall> {
    let t = thickness;
    let mut candidates = vec![
        (Wall::Inside, [-t, 0.0]),
        (Wall::Outside, [0.0, t]),
        (Wall::Center, [-t / 2.0, t / 2.0]),
    ];
    if let Some(t2) = second {
        for (outside, inside) in [(t, t2), (t2, t)] {
            candidates.push((Wall::Both { outside, inside }, [-inside, outside]));
        }
    }
    let mut fits = candidates.into_iter().filter(|(_, [low, high])| {
        seen.iter().any(|&(offset, outwards)| {
            let side = if outwards == cut { *low } else { *high };
            (offset - side).abs() < TOLERANCE
        })
    });
    match (fits.next(), fits.next()) {
        (Some((w, _)), None) => Some(w),
        _ => None,
    }
}

/// The side of the profile the wall of `thickness` lies on, by the stored
/// faces; `second` is the second side's thickness (`D6`), `direction` the
/// one it is extruded along where that is not square to its sketch. A
/// profile of several chains, not all closed, has a wall along each
/// (mitcad#6526: NIST's FTC 7, a cut along two lines): the same side of
/// each, as MitCad's one wall location has it. `own` are the feature's own
/// faces, for a wall of which one side only is stored.
#[allow(clippy::too_many_arguments)]
pub fn wall(
    s: &Sketch,
    frame: &Frame,
    thickness: f64,
    second: Option<f64>,
    cylinders: &[Cylinder],
    planes: &[Plane],
    direction: Option<[f64; 3]>,
    own: Own,
) -> Result<Wall, String> {
    let s = &joined(s);
    let along = |s: &Sketch| {
        chain_wall(
            s, frame, thickness, second, cylinders, planes, direction, own,
        )
    };
    let chains = chains(s);
    if closed(s) || chains.len() < 2 {
        return along(s);
    }
    let mut found: Option<Wall> = None;
    for chain in &chains {
        let own = along(&only(s, chain))?;
        if found.is_some_and(|w| w != own) {
            return Err(
                "its walls lie on different sides of its open chains: not translated yet".into(),
            );
        }
        found = Some(own);
    }
    found.ok_or_else(|| "its profile has no curve".into())
}

/// [`wall`] along one chain, or along closed ones.
#[allow(clippy::too_many_arguments)]
fn chain_wall(
    s: &Sketch,
    frame: &Frame,
    thickness: f64,
    second: Option<f64>,
    cylinders: &[Cylinder],
    planes: &[Plane],
    direction: Option<[f64; 3]>,
    own: Own,
) -> Result<Wall, String> {
    let mut pieces = pieces(s);
    // An open profile: one chain, closed by its chord.
    let open = !closed(s);
    if open {
        let ends = loose_ends(s);
        let [a, b] = ends[..] else {
            return Err("a thin wall along curves that branch is not translated yet".into());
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
    // positive; and the feature's own faces beside it (`wall_by_one_side`).
    let mut seen: Vec<(f64, bool)> = Vec::new();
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
            // The wall's own normal: across the line and the direction it
            // is extruded along.
            let l: [f64; 3] = std::array::from_fn(|r| {
                (frame.rotation[r][0] * (b.0 - a.0) + frame.rotation[r][1] * (b.1 - a.1)) / len
            });
            let d = direction.unwrap_or(normal);
            let m = [
                l[1] * d[2] - l[2] * d[1],
                l[2] * d[0] - l[0] * d[2],
                l[0] * d[1] - l[1] * d[0],
            ];
            let size = dot(m, m).sqrt();
            if size < 1e-6 {
                return Err("its profile's first line runs along its direction".into());
            }
            let m = m.map(|v| v / size);
            let across = dot(n, m);
            for (q, normal) in own.named().filter_map(|f| f.plane) {
                if dot(normal, m).abs() > 1.0 - 1e-9 {
                    let w: [f64; 3] = std::array::from_fn(|r| q[r] - o[r]);
                    seen.push((dot(w, m) / across, dot(normal, n) > 0.0));
                }
            }
            Box::new(move |offset: f64| {
                planes.iter().any(|q| {
                    let w: [f64; 3] = std::array::from_fn(|r| q.origin[r] - o[r] - offset * n[r]);
                    dot(q.normal, m).abs() > 1.0 - 1e-9 && dot(w, m).abs() < TOLERANCE
                })
            })
        }
        Curve::Arc {
            start: on, center, ..
        }
        | Curve::Circle { center, seam: on } => {
            if direction.is_some() {
                return Err(
                    "a thin wall along an arc off its sketch's normal is not translated yet".into(),
                );
            }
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
            for q in own.named().filter_map(|f| f.cone) {
                let w: [f64; 3] = std::array::from_fn(|k| centre[k] - q.origin[k]);
                let along = dot(w, q.axis);
                let off: [f64; 3] = std::array::from_fn(|k| w[k] - along * q.axis[k]);
                if q.half_angle.abs() < 1e-9
                    && dot(q.axis, normal).abs() > 1.0 - 1e-9
                    && dot(off, off).sqrt() < TOLERANCE
                {
                    seen.push((grows * (q.radius - r), q.material_inside == (grows > 0.0)));
                }
            }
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
            both.or_else(|| wall_by_one_side(&seen, t, second, own.cut))
                .ok_or_else(|| "its wall was not found on the stored bodies".into())
        }
        _ => wall_by_one_side(&seen, t, second, own.cut)
            .ok_or_else(|| "its wall's side is not told apart on the stored bodies".into()),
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

#[cfg(test)]
mod chain_tests {
    use super::super::design::Plane;
    use super::super::sketch::{Curve, Frame, Point, Sketch};
    use super::{Own, Wall, chains, leads_out, wall};

    /// No face of the feature's own.
    const NONE: Own = Own {
        faces: &[],
        feature: 7,
        cut: true,
    };

    /// NIST's FTC 7: two lines of a sketch, mirrored about its y axis, drawn
    /// one up and one down (mm), each with an end point of its own beside
    /// another in the same place.
    fn two_lines(second_down: bool) -> Sketch {
        let at = |x: f64, y: f64| Point {
            x: x / 1000.0,
            y: y / 1000.0,
        };
        let (a, b) = if second_down { (2, 3) } else { (3, 2) };
        Sketch {
            points: vec![
                at(-152.4, 120.65),
                at(-155.804, 133.35),
                at(155.804, 133.35),
                at(152.4, 120.65),
            ],
            curves: vec![
                Curve::Line { start: 0, end: 1 },
                Curve::Line { start: a, end: b },
            ],
            construction: vec![false; 2],
            ..Sketch::default()
        }
    }

    const FRONT: Frame = Frame {
        rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        origin: [0.0, 0.0, 0.0],
    };

    /// The stored wall `off` metres outwards of a line.
    fn beside(from: [f64; 2], to: [f64; 2], off: f64, along: [f64; 3]) -> Plane {
        let l = [to[0] - from[0], to[1] - from[1], 0.0];
        let m = [
            l[1] * along[2] - l[2] * along[1],
            l[2] * along[0] - l[0] * along[2],
            l[0] * along[1] - l[1] * along[0],
        ];
        let size = m.iter().map(|v| v * v).sum::<f64>().sqrt();
        let len = l[0].hypot(l[1]);
        Plane {
            origin: [from[0] - off * l[1] / len, from[1] + off * l[0] / len, 0.0],
            normal: m.map(|v| v / size),
        }
    }

    const A: ([f64; 2], [f64; 2]) = ([-0.1524, 0.12065], [-0.155804, 0.13335]);
    const B: ([f64; 2], [f64; 2]) = ([0.155804, 0.13335], [0.1524, 0.12065]);

    #[test]
    fn walls_along_two_open_chains() {
        let up = [0.0, 0.0, 1.0];
        let s = two_lines(true);
        assert_eq!(chains(&s), [vec![0], vec![1]]);
        // A wall on the left of both, as they are drawn.
        let left = [
            beside(A.0, A.1, 0.0, up),
            beside(A.0, A.1, 0.00762, up),
            beside(B.0, B.1, 0.0, up),
            beside(B.0, B.1, 0.00762, up),
        ];
        let one =
            |s: &Sketch, planes: &[Plane]| wall(s, &FRONT, 0.00762, None, &[], planes, None, NONE);
        assert_eq!(one(&s, &left), Ok(Wall::Inside));
        // The second line drawn the other way: its wall on its right.
        let other = one(&two_lines(false), &left).unwrap_err();
        assert!(other.contains("different sides"), "{other}");
        assert!(one(&s, &left[..2]).is_err());
    }

    /// Extruded along a direction off the sketch's normal, the wall's faces
    /// run along that direction.
    #[test]
    fn a_wall_along_a_direction_of_its_own() {
        let s = super::only(&two_lines(true), &[0]);
        let slanted = [0.0, 0.6, 0.8];
        let planes = [
            beside(A.0, A.1, 0.0, slanted),
            beside(A.0, A.1, 0.00762, slanted),
        ];
        let with = |d| wall(&s, &FRONT, 0.00762, None, &[], &planes, d, NONE);
        assert_eq!(with(Some(slanted)), Ok(Wall::Inside));
        assert!(with(None).is_err());
    }

    /// A step off a rectangle's side leads out or in; off a hole's inside
    /// it, or not square to the outline, is not told.
    #[test]
    fn a_step_off_the_outline() {
        let at = |x: f64, y: f64| Point { x, y };
        let mut s = Sketch {
            points: vec![at(0.0, 0.0), at(0.02, 0.0), at(0.02, 0.01), at(0.0, 0.01)],
            curves: (0..4)
                .map(|k| Curve::Line {
                    start: k,
                    end: (k + 1) % 4,
                })
                .collect(),
            construction: vec![false; 4],
            ..Sketch::default()
        };
        // At a corner: the side the way is square to.
        assert_eq!(leads_out(&s, (0.02, 0.0), (1.0, 0.0)), Some(true));
        assert_eq!(leads_out(&s, (0.02, 0.0), (-3.0, 0.0)), Some(false));
        assert_eq!(leads_out(&s, (0.02, 0.0), (0.0, -1.0)), Some(true));
        assert_eq!(leads_out(&s, (0.02, 0.0), (1.0, 1.0)), None);
        assert_eq!(leads_out(&s, (0.03, 0.0), (1.0, 0.0)), None);
        // A circle inside it, and the same one alone.
        s.points.extend([at(0.005, 0.005), at(0.007, 0.005)]);
        s.curves.push(Curve::Circle { center: 4, seam: 5 });
        s.construction.push(false);
        assert_eq!(leads_out(&s, (0.007, 0.005), (1.0, 0.0)), None);
        assert_eq!(leads_out(&s, (0.02, 0.0), (1.0, 0.0)), Some(true));
        let round = super::only(&s, &[4]);
        assert_eq!(leads_out(&round, (0.007, 0.005), (1.0, 0.0)), Some(true));
        assert_eq!(leads_out(&round, (0.005, 0.003), (0.0, 1.0)), Some(false));
    }
}
