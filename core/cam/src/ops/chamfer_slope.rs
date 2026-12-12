// SPDX-License-Identifier: MIT
//! 2D Chamfer along a sloped edge chain (mitcad#4157, docs/cam.md
//! "Operations"): an edge whose height varies along it (a wall's top edge
//! along a ramp) is chamfered at every point at that point's own height.
//!
//! The tool's center runs beside the edge in plan as on a level edge
//! (Contour's offset, leads and extension); its tip follows the edge's
//! height at the nearest point of the edge, less the chamfer's depth there.
//! Along a slope the cone's flank, coming from lower down the edge, cuts
//! across the edge wider than its radius at the edge's height: with the
//! edge rising `s` per millimetre of plan and the cone's half angle `a`,
//! `k = s tan(a)`, the cones swept along a straight edge reach `1 /
//! sqrt(1 - k^2)` times their radius across it. So the cone's radius at
//! the edge is made `(offset + w) sqrt(1 - k^2)`, the tip that much
//! higher, and the chamfer is `w` wide across the edge on a face level
//! across it, as on a level edge. An edge rising as steeply as the flank
//! (`k` 1 or more) cannot be chamfered by the cone, nor one where that
//! radius falls to the center's offset: both are refused in words with the
//! place.

use super::{ChamferEdge, ChamferOp, Cone, Local, placing};
use crate::CamError;
use crate::ops::contour::PART_TOLERANCE;
use crate::ops::path::{self, Path};
use crate::tool::Tool;
use crate::toolpath::{Move, P3, Toolpath, move_points};

/// The edge rises as steeply as the cone's flank: refused in words.
const STEEP: &str = "The edge rises as steeply as the chamfer mill's cone or more: the cone would cut into the faces beside it. Use a chamfer mill with a smaller angle.";

/// The cone's radius at the edge falls to the center's offset: refused in
/// words.
const STEEP_NARROW: &str = "The edge rises too steeply for so narrow a chamfer: make the chamfer wider or the tip offset smaller, or use a chamfer mill with a smaller angle.";

/// How far apart a lifted cut's points are at most (mm), before its
/// straight runs are joined again.
const LIFT_STEP: f64 = 0.1;

/// How far a lifted cut's joined lines may leave the points they replace
/// (mm).
const JOIN_TOLERANCE: f64 = 1e-4;

/// How far apart an arc of the edge is followed (mm).
const ARC_STEP: f64 = 0.05;

/// The most heights the part is cut at along one sloped edge chain.
const MAX_LEVELS: usize = 160;

/// A sloped edge chain: its points in plan with the edge's height at each
/// (arcs followed in short steps), and the edge's slope there (its rise
/// per millimetre of plan, the mean of the pieces beside the point).
pub(super) struct Rise {
    points: Vec<P3>,
    slopes: Vec<f64>,
}

impl Rise {
    /// The chain of a sloped edge (its `heights` as many as its vertices).
    pub(super) fn of(e: &ChamferEdge) -> Rise {
        let n = e.contour.vertices.len();
        let height = |i: usize| e.heights.get(i % n.max(1)).copied().unwrap_or(e.top);
        let mut points: Vec<P3> = Vec::new();
        for (i, s) in e.contour.segments().iter().enumerate() {
            let (h0, h1) = (height(i), height(i + 1));
            let along: Vec<[f64; 2]> = match s.arc {
                None => vec![s.start, s.end],
                Some(_) => {
                    let mut p = Path::default();
                    p.push(*s, path::seg_length(s));
                    p.samples(ARC_STEP)
                }
            };
            let last = along.len().saturating_sub(1).max(1) as f64;
            for (k, q) in along.iter().enumerate() {
                let z = h0 + (h1 - h0) * k as f64 / last;
                match points.last_mut() {
                    Some(p) if path::dist2([p[0], p[1]], *q) <= 1e-9 => p[2] = z,
                    _ => points.push([q[0], q[1], z]),
                }
            }
        }
        if points.is_empty()
            && let Some(v) = e.contour.vertices.first()
        {
            points.push([v.x, v.y, height(0)]);
        }
        let pieces: Vec<f64> = points
            .windows(2)
            .map(|w| {
                let len = path::dist2([w[0][0], w[0][1]], [w[1][0], w[1][1]]);
                if len > 1e-9 {
                    (w[1][2] - w[0][2]).abs() / len
                } else {
                    0.0
                }
            })
            .collect();
        let m = points.len();
        let closed = e.contour.closed;
        let slopes = (0..m)
            .map(|i| {
                let before = match i {
                    0 if closed => pieces.last(),
                    0 => None,
                    _ => pieces.get(i - 1),
                };
                let after = match pieces.get(i) {
                    Some(p) => Some(p),
                    None if closed => pieces.first(),
                    None => None,
                };
                match (before, after) {
                    (Some(a), Some(b)) => (a + b) / 2.0,
                    (Some(a), None) | (None, Some(a)) => *a,
                    (None, None) => 0.0,
                }
            })
            .collect();
        Rise { points, slopes }
    }

    /// The edge's point nearest `q` in plan (with its height) and the
    /// edge's slope there.
    fn at(&self, q: [f64; 2]) -> (P3, f64) {
        let mut best = (
            f64::INFINITY,
            self.points.first().copied().unwrap_or([q[0], q[1], 0.0]),
            self.slopes.first().copied().unwrap_or(0.0),
        );
        for (i, w) in self.points.windows(2).enumerate() {
            let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
            let len2 = d[0] * d[0] + d[1] * d[1];
            let t = if len2 > 0.0 {
                (((q[0] - w[0][0]) * d[0] + (q[1] - w[0][1]) * d[1]) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let p = [w[0][0] + t * d[0], w[0][1] + t * d[1]];
            let dist = path::dist2(p, q);
            if dist < best.0 {
                let z = w[0][2] + t * (w[1][2] - w[0][2]);
                let slope = self.slopes[i] + t * (self.slopes[i + 1] - self.slopes[i]);
                best = (dist, [p[0], p[1], z], slope);
            }
        }
        (best.1, best.2)
    }

    pub(super) fn lowest(&self) -> f64 {
        self.points
            .iter()
            .map(|p| p[2])
            .fold(f64::INFINITY, f64::min)
    }

    pub(super) fn highest(&self) -> f64 {
        self.points
            .iter()
            .map(|p| p[2])
            .fold(f64::NEG_INFINITY, f64::max)
    }
}

/// The chamfer fitted to a sloped edge chain: where its tip runs and how
/// wide its cone cuts along it ([`Local`]).
pub(super) struct Fit<'a> {
    rise: &'a Rise,
    /// The cone's radius at the edge on a level edge: the center's offset
    /// and the width.
    full: f64,
    /// The tip's radius.
    tip: f64,
    tan: f64,
}

impl<'a> Fit<'a> {
    /// The chamfer of `op` with the `cone` along `rise`; refused in words
    /// where the edge rises too steeply for it.
    pub(super) fn new(op: &ChamferOp, cone: &Cone, rise: &'a Rise) -> Result<Fit<'a>, CamError> {
        let (_, offset) = placing(op, cone);
        let tan = cone.half.tan();
        let full = offset + op.width;
        for (p, s) in rise.points.iter().zip(&rise.slopes) {
            let k = s * tan;
            if k >= 1.0 - 1e-9 {
                return Err(CamError::new(STEEP).placed_at(*p));
            }
            if full * (1.0 - k * k).sqrt() <= offset + 1e-6 {
                return Err(CamError::new(STEEP_NARROW).placed_at(*p));
            }
        }
        Ok(Fit {
            rise,
            full,
            tip: cone.tip,
            tan,
        })
    }

    /// The chamfer at the edge's point nearest `q`.
    pub(super) fn local(&self, q: [f64; 2]) -> Local {
        let (p, s) = self.rise.at(q);
        let k = (s * self.tan).min(1.0 - 1e-9);
        let c = (1.0 - k * k).sqrt();
        let radius = self.full * c;
        Local {
            top: p[2],
            tip: p[2] - (radius - self.tip) / self.tan,
            widen: 1.0 / c,
        }
    }
}

/// The heights the part is cut at to check the chamfer of a sloped edge
/// chain: from below its lowest tip up through its highest point, a
/// quarter of the chamfer's depth apart at most (up to [`MAX_LEVELS`]),
/// and up the shank as far as the tool sticks out from the lowest tip.
pub(super) fn check_heights(
    op: &ChamferOp,
    e: &ChamferEdge,
    tool: &Tool,
    cone: &Cone,
) -> Result<Vec<f64>, CamError> {
    let (depth, _) = placing(op, cone);
    let rise = Rise::of(e);
    let lo = rise.lowest() - depth;
    let hi = rise.highest();
    let step = (depth / 4.0).max(1e-3);
    let n = (((hi - lo) / step).ceil() as usize).clamp(4, MAX_LEVELS);
    let mut out: Vec<f64> = (0..=n)
        .map(|k| lo + (hi - lo) * k as f64 / n as f64 + PART_TOLERANCE)
        .collect();
    let above = (lo + tool.length - hi).max(0.0);
    let m = ((above / cone.radius.max(1.0)).ceil() as usize).clamp(1, 8);
    for k in 1..=m {
        out.push(hi + above * k as f64 / m as f64);
    }
    Ok(out)
}

/// The path run at `flat_tip` lifted onto the slope: its cuts there as
/// lines whose tip follows `tip` (at most [`LIFT_STEP`] apart, straight
/// runs joined), the moves down to it ending at `tip`, the rest as they
/// are.
pub(super) fn lift(path: &Toolpath, flat_tip: f64, tip: impl Fn([f64; 2]) -> f64) -> Toolpath {
    let at_tip = |z: f64| (z - flat_tip).abs() < 1e-6;
    let mut moves: Vec<Move> = Vec::new();
    let mut from = [f64::NAN; 3];
    for m in &path.moves {
        let to = m.to();
        let feed = match *m {
            Move::Line { feed, .. } | Move::Arc { feed, .. } => Some(feed),
            Move::Rapid { .. } => None,
        };
        match feed {
            Some(feed) if at_tip(to[2]) && at_tip(from[2]) => {
                let points: Vec<[f64; 2]> = std::iter::once([from[0], from[1]])
                    .chain(move_points(from, m, 0.001).iter().map(|q| [q[0], q[1]]))
                    .collect();
                for q in Path::polyline(&points)
                    .samples(LIFT_STEP)
                    .into_iter()
                    .skip(1)
                {
                    moves.push(Move::Line {
                        to: [q[0], q[1], tip(q)],
                        feed,
                    });
                }
            }
            _ if at_tip(to[2]) => {
                let z = tip([to[0], to[1]]);
                moves.push(match *m {
                    Move::Rapid { .. } => Move::Rapid {
                        to: [to[0], to[1], z],
                    },
                    Move::Line { feed, .. } => Move::Line {
                        to: [to[0], to[1], z],
                        feed,
                    },
                    Move::Arc {
                        center, ccw, feed, ..
                    } => Move::Arc {
                        to: [to[0], to[1], z],
                        center,
                        ccw,
                        feed,
                    },
                });
            }
            _ => moves.push(*m),
        }
        from = to;
    }
    Toolpath {
        moves: joined(moves),
        cycles: path.cycles.clone(),
        dwells: path.dwells.clone(),
    }
}

/// The moves with each run of lines at one feed that goes straight on
/// (within [`JOIN_TOLERANCE`] of every point it leaves out) as one line.
fn joined(moves: Vec<Move>) -> Vec<Move> {
    let mut out: Vec<Move> = Vec::new();
    // Where the last move kept starts, and the points it was joined over.
    let mut start = [f64::NAN; 3];
    let mut over: Vec<P3> = Vec::new();
    let mut at = [f64::NAN; 3];
    for m in moves {
        if let (
            Move::Line { to, feed },
            Some(Move::Line {
                to: mid,
                feed: before,
            }),
        ) = (m, out.last().copied())
            && before == feed
            && start.iter().all(|v| v.is_finite())
            && std::iter::once(mid)
                .chain(over.iter().copied())
                .all(|p| off_segment(p, start, to) <= JOIN_TOLERANCE)
        {
            over.push(mid);
            if let Some(last) = out.last_mut() {
                *last = Move::Line { to, feed };
            }
        } else {
            start = at;
            over.clear();
            out.push(m);
        }
        at = m.to();
    }
    out
}

/// The distance of `p` from the segment from `a` to `b`.
fn off_segment(p: P3, a: P3, b: P3) -> f64 {
    let d: [f64; 3] = std::array::from_fn(|k| b[k] - a[k]);
    let len2: f64 = d.iter().map(|v| v * v).sum();
    let t = if len2 > 0.0 {
        ((0..3).map(|k| (p[k] - a[k]) * d[k]).sum::<f64>() / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (0..3)
        .map(|k| (p[k] - a[k] - t * d[k]).powi(2))
        .sum::<f64>()
        .sqrt()
}
