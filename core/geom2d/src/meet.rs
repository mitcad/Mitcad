// SPDX-License-Identifier: MIT
//! Where two curves (lines and arcs) extended or shortened meet
//! (mitcad#2178; moved here from the sketch's Extend to Meet, mitcad#4730).
//!
//! The meeting points are found on the whole carriers: the endless line
//! through a line's ends and the whole circle of an arc (two lines: one
//! point; a line and an arc or two arcs: none, one where they touch, or
//! two). Each curve keeps the part that was picked, as Trim reads its pick:
//! the end on the meeting point's side of the pick moves, and an arc
//! reaches a meeting point in its gap either way round, the end nearer the
//! pick first. The results are ranked by how near their meeting point is to
//! the two picks (the sum of the distances; results at one point in the
//! order above). The application's tool computes the same list for its
//! preview (`app/sketch/ExtendToMeet.cpp`, which follows this file formula
//! for formula).

use std::f64::consts::TAU;

use crate::geometry::{Curve2, P2, add, cross, dot, scale, sub};

/// One curve's part of a result: whether its end (else its start) moves
/// to the meeting point, and the curve as it is then.
#[derive(Debug, Clone, PartialEq)]
pub struct MeetEnd {
    pub moves_end: bool,
    pub curve: Curve2,
}

/// A way the two curves meet: the point and each curve after.
#[derive(Debug, Clone, PartialEq)]
pub struct MeetResult {
    pub point: P2,
    pub a: MeetEnd,
    pub b: MeetEnd,
}

/// Why two curves have no meeting point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoMeet {
    /// A curve is neither a line nor an arc (or a line without length).
    NotLineOrArc,
    /// Two parallel lines.
    Parallel,
    /// Two lines on one line: no single point.
    Collinear,
    /// A line that misses an arc's circle, or two circles apart (or one
    /// inside the other).
    Apart,
    /// Two arcs about one centre.
    Concentric,
    /// Meeting points there are, but at each one a curve would shrink to
    /// nothing (it would end where it starts, or an arc close).
    Collapses,
}

/// The endless carrier of a line or an arc.
#[derive(Debug, Clone, Copy)]
enum Carrier {
    /// Through `p` along the unit direction `d`.
    Line {
        p: P2,
        d: P2,
    },
    Circle {
        c: P2,
        r: f64,
    },
}

/// The length of `v` (as the application's preview measures it).
pub fn length(v: P2) -> f64 {
    v[0].hypot(v[1])
}

/// The distance between `a` and `b` (as [`length`]).
pub fn distance(a: P2, b: P2) -> f64 {
    length(sub(a, b))
}

/// An angle in `[0, 2π)`.
fn turn(angle: f64) -> f64 {
    angle.rem_euclid(TAU)
}

fn carrier(curve: &Curve2) -> Option<Carrier> {
    match *curve {
        Curve2::Line { a, b } => {
            let l = distance(a, b);
            (l > 0.0).then(|| Carrier::Line {
                p: a,
                d: scale(sub(b, a), 1.0 / l),
            })
        }
        Curve2::Arc { center, radius, .. } => Some(Carrier::Circle {
            c: center,
            r: radius,
        }),
        _ => None,
    }
}

/// The size the tolerances are taken of: one plus the largest coordinate
/// (an arc's centre's plus its radius) of the two curves.
fn meet_size(a: &Curve2, b: &Curve2) -> f64 {
    let extent = |c: &Curve2| match *c {
        Curve2::Line { a, b } => a[0].abs().max(a[1].abs()).max(b[0].abs()).max(b[1].abs()),
        Curve2::Arc { center, radius, .. } => center[0].abs().max(center[1].abs()) + radius,
        _ => 0.0,
    };
    1.0 + extent(a).max(extent(b))
}

/// Where a line through `p` along the unit `d` meets a circle: none, the
/// foot of the centre where it touches, or two points along `d`.
fn line_circle(p: P2, d: P2, c: P2, r: f64, size: f64) -> Result<Vec<P2>, NoMeet> {
    let foot = add(p, scale(d, dot(sub(c, p), d)));
    let h = distance(foot, c);
    let touch = 1e-6 * size;
    if h > r + touch {
        return Err(NoMeet::Apart);
    }
    if h >= r - touch {
        return Ok(vec![foot]);
    }
    let k = (r * r - h * h).sqrt();
    Ok(vec![sub(foot, scale(d, k)), add(foot, scale(d, k))])
}

/// Where the carriers meet.
fn carrier_meets(a: Carrier, b: Carrier, size: f64) -> Result<Vec<P2>, NoMeet> {
    match (a, b) {
        (Carrier::Line { p: p1, d: d1 }, Carrier::Line { p: p2, d: d2 }) => {
            let den = cross(d1, d2);
            if den.abs() <= 1e-12 {
                return Err(if cross(sub(p2, p1), d1).abs() <= 1e-9 * size {
                    NoMeet::Collinear
                } else {
                    NoMeet::Parallel
                });
            }
            let s = cross(sub(p2, p1), d2) / den;
            Ok(vec![add(p1, scale(d1, s))])
        }
        (Carrier::Line { p, d }, Carrier::Circle { c, r })
        | (Carrier::Circle { c, r }, Carrier::Line { p, d }) => line_circle(p, d, c, r, size),
        (Carrier::Circle { c: c1, r: r1 }, Carrier::Circle { c: c2, r: r2 }) => {
            let dv = sub(c2, c1);
            let d = length(dv);
            if d <= 1e-9 * size {
                return Err(NoMeet::Concentric);
            }
            let touch = 1e-6 * size;
            if d > r1 + r2 + touch || d < (r1 - r2).abs() - touch {
                return Err(NoMeet::Apart);
            }
            let along = (d * d + r1 * r1 - r2 * r2) / (2.0 * d);
            let m = add(c1, scale(dv, along / d));
            let h2 = r1 * r1 - along * along;
            if (d - (r1 + r2)).abs() <= touch || (d - (r1 - r2).abs()).abs() <= touch || h2 <= 0.0 {
                return Ok(vec![m]);
            }
            let h = h2.sqrt();
            let n = [-dv[1] / d, dv[0] / d];
            Ok(vec![sub(m, scale(n, h)), add(m, scale(n, h))])
        }
    }
}

/// The ways a curve can end at `x` keeping the part around `pick`: one
/// for a line (or none where it would shrink to nothing), one for a point
/// on an arc, and two for a point in an arc's gap (either way round, the
/// end nearer the pick first).
fn curve_ends(curve: &Curve2, pick: P2, x: P2, size: f64) -> Vec<MeetEnd> {
    match *curve {
        Curve2::Line { a, b } => {
            let l = distance(a, b);
            let u = scale(sub(b, a), 1.0 / l);
            let tp = dot(sub(pick, a), u).clamp(0.0, l);
            let tx = dot(sub(x, a), u);
            let least = 1e-9 * size;
            if tx >= tp {
                if tx > least {
                    return vec![MeetEnd {
                        moves_end: true,
                        curve: Curve2::Line { a, b: x },
                    }];
                }
            } else if l - tx > least {
                return vec![MeetEnd {
                    moves_end: false,
                    curve: Curve2::Line { a: x, b },
                }];
            }
            Vec::new()
        }
        Curve2::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let span = end - start;
            let least = 1e-9;
            let angle = |p: P2| {
                let v = sub(p, center);
                turn(v[1].atan2(v[0]) - start)
            };
            let mut fp = angle(pick);
            if fp > span {
                fp = if fp - span < TAU - fp { span } else { 0.0 };
            }
            let mut fx = angle(x);
            if fx > TAU - least {
                fx = 0.0;
            }
            let arc = |s: f64, e: f64| Curve2::Arc {
                center,
                radius,
                start: s,
                end: e,
            };
            if fx <= span + least {
                if fx >= fp {
                    if fx > least {
                        return vec![MeetEnd {
                            moves_end: true,
                            curve: arc(start, start + fx),
                        }];
                    }
                } else if span - fx > least {
                    return vec![MeetEnd {
                        moves_end: false,
                        curve: arc(start + fx, end),
                    }];
                }
                return Vec::new();
            }
            let forward = MeetEnd {
                moves_end: true,
                curve: arc(start, start + fx),
            };
            let back = MeetEnd {
                moves_end: false,
                curve: arc(start + fx - TAU, end),
            };
            if span - fp <= fp {
                vec![forward, back]
            } else {
                vec![back, forward]
            }
        }
        _ => Vec::new(),
    }
}

/// Every way the curves `a` (picked at `at_a`) and `b` (at `at_b`) can
/// meet, nearest the picks first (see the module documentation).
pub fn meet_results(a: &Curve2, at_a: P2, b: &Curve2, at_b: P2) -> Result<Vec<MeetResult>, NoMeet> {
    let (Some(ca), Some(cb)) = (carrier(a), carrier(b)) else {
        return Err(NoMeet::NotLineOrArc);
    };
    let size = meet_size(a, b);
    let points = carrier_meets(ca, cb, size)?;
    let mut results = Vec::new();
    for x in points {
        for ea in curve_ends(a, at_a, x, size) {
            for eb in curve_ends(b, at_b, x, size) {
                results.push(MeetResult {
                    point: x,
                    a: ea.clone(),
                    b: eb,
                });
            }
        }
    }
    if results.is_empty() {
        return Err(NoMeet::Collapses);
    }
    // A stable sort: results at one point keep their order.
    let key = |r: &MeetResult| distance(r.point, at_a) + distance(r.point, at_b);
    results.sort_by(|p, q| key(p).total_cmp(&key(q)));
    Ok(results)
}
