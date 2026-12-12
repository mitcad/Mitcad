// SPDX-License-Identifier: MIT
//! The tops of tapered profiles on a general cone or cylinder
//! (mitcad#4312), as an emboss on a cylinder of revolution has them
//! (mitcad#1547): each loop laid out on the development of the face moved
//! by the depth along its normals ([`crate::developed::Lifted`]), moved
//! there by `depth tan(taper)` (outwards from the region when positive:
//! the outer loop grows, holes shrink), its corners where the moved
//! neighbours meet (continued straight past their ends at an outer corner,
//! cut short at an inner one) and taken back to the face: curves on the
//! face whose images along the normals bound the top
//! ([`crate::kernel::FaceRegion::tops`]). A wall then leans from the
//! face's normal by the taper angle, the top's edge lying the shift away
//! on the top surface from where the walls along the normals would end.

use crate::developed::{Development, Lifted, Ruled};
use crate::sweeps::PathCurve;

use super::LoopCurve;

/// Why a taper cannot be built where the moved face folds over.
const FOLDS: &str = "the depth is more than the face's bend allows where the profiles lie: the \
                     face moved by it along its normals would fold over";

fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn unit(v: [f64; 2]) -> Option<[f64; 2]> {
    let length = v[0].hypot(v[1]);
    (length > 1e-300).then(|| [v[0] / length, v[1] / length])
}

/// A loop's curve on the moved face's development, moved by the shift.
struct Moved<'a, 'b> {
    curve: &'b LoopCurve<'a>,
    lifted: &'b Lifted<'b>,
    /// The shift along the curve's unit normal to its right (its left when
    /// negative).
    right: f64,
}

impl Moved<'_, '_> {
    /// The curve on the moved face's development at `t` (within its
    /// range).
    fn top(&self, t: f64) -> Option<[f64; 2]> {
        let t = t.clamp(self.curve.t0, self.curve.t1);
        self.lifted.top_of(self.curve.at(t))
    }

    /// Its unit tangent at `t` (differences within the range).
    fn tangent(&self, t: f64) -> Option<[f64; 2]> {
        let (t0, t1) = (self.curve.t0, self.curve.t1);
        let delta = 1e-6 * (t1 - t0);
        let (a, b) = ((t - delta).max(t0), (t + delta).min(t1));
        let (pa, pb) = (self.top(a)?, self.top(b)?);
        unit([pb[0] - pa[0], pb[1] - pa[1]])
    }

    /// The moved curve at `t` within its range.
    fn exact(&self, t: f64) -> Option<[f64; 2]> {
        let p = self.top(t)?;
        let d = self.tangent(t)?;
        Some([p[0] + self.right * d[1], p[1] - self.right * d[0]])
    }

    /// The moved curve at `u`, continued straight past its ends.
    fn point(&self, u: f64) -> Option<[f64; 2]> {
        let (t0, t1) = (self.curve.t0, self.curve.t1);
        let delta = 1e-6 * (t1 - t0);
        let (end, inner, beyond) = if u < t0 {
            (t0, t0 + delta, u - t0)
        } else if u > t1 {
            (t1, t1 - delta, u - t1)
        } else {
            return self.exact(u);
        };
        let (p, q) = (self.exact(end)?, self.exact(inner)?);
        let rate = (end - inner).recip();
        Some([
            p[0] + (p[0] - q[0]) * rate * beyond,
            p[1] + (p[1] - q[1]) * rate * beyond,
        ])
    }

    /// Its derivative at `u` (central differences).
    fn derivative(&self, u: f64) -> Option<[f64; 2]> {
        let delta = 1e-6 * (self.curve.t1 - self.curve.t0);
        let (a, b) = (self.point(u - delta)?, self.point(u + delta)?);
        Some([(b[0] - a[0]) / (2.0 * delta), (b[1] - a[1]) / (2.0 * delta)])
    }
}

/// Where the moved curve `a` (at its end) meets the moved curve `b` (at
/// its start): their parameters there. A smooth joint stays where it is.
fn corner(a: &Moved<'_, '_>, b: &Moved<'_, '_>, size: f64) -> Option<(f64, f64)> {
    let (ta, tb) = (a.tangent(a.curve.t1)?, b.tangent(b.curve.t0)?);
    if cross(ta, tb).abs() < 1e-9 && ta[0] * tb[0] + ta[1] * tb[1] > 0.0 {
        return Some((a.curve.t1, b.curve.t0));
    }
    let (mut u, mut v) = (a.curve.t1, b.curve.t0);
    for _ in 0..60 {
        let (pa, pb) = (a.point(u)?, b.point(v)?);
        let miss = [pa[0] - pb[0], pa[1] - pb[1]];
        if miss[0].hypot(miss[1]) <= 1e-11 * size {
            return Some((u, v));
        }
        let (da, db) = (a.derivative(u)?, b.derivative(v)?);
        // da du - db dv = -miss.
        let det = db[0] * da[1] - da[0] * db[1];
        if det.abs() <= 1e-300 {
            return None;
        }
        let du = (miss[0] * db[1] - db[0] * miss[1]) / det;
        let dv = (da[0] * miss[1] - da[1] * miss[0]) / -det;
        u += du;
        v += dv;
        if !(u.is_finite() && v.is_finite()) {
            return None;
        }
    }
    None
}

/// The tops of a tapered region's loops (see the module documentation):
/// for each loop of `loops` (the outer one first, each its curves end to
/// end in the sketch), curves on the face as many, named as the loop's.
/// `h` the height along the normals (out of the material when positive),
/// `shift` how far the loops move on the top (outwards when positive).
pub(super) fn tops(
    development: &Development,
    ruled: &Ruled,
    loops: &[Vec<LoopCurve<'_>>],
    h: f64,
    shift: f64,
) -> Result<Vec<Vec<PathCurve>>, String> {
    let size = ruled.size;
    // The region's extent across the lines, and room for its corners.
    let samples: Vec<[f64; 2]> = loops
        .iter()
        .flatten()
        .flat_map(|c| (0..=32).map(move |k| c.at(c.t0 + (c.t1 - c.t0) * k as f64 / 32.0)))
        .collect();
    let mut from = f64::INFINITY;
    let mut to = f64::NEG_INFINITY;
    for p in &samples {
        let xi = ruled.across(*p);
        from = from.min(xi);
        to = to.max(xi);
    }
    let room = 10.0 * shift.abs() + 0.01 * size;
    let room = match ruled.apex_image() {
        Some(apex) => {
            let nearest = samples
                .iter()
                .map(|p| (p[0] - apex[0]).hypot(p[1] - apex[1]))
                .fold(f64::INFINITY, f64::min)
                .max(1e-6 * size);
            (room / nearest).min(std::f64::consts::FRAC_PI_2)
        }
        None => room,
    };
    let (from, to) = match ruled.apex_image() {
        Some(_) => (
            (from - room).max(-std::f64::consts::PI),
            (to + room).min(std::f64::consts::PI),
        ),
        None => (from - room, to + room),
    };
    let lifted = ruled.lifted(h, from, to);
    let mut tops = Vec::with_capacity(loops.len());
    for (index, curves) in loops.iter().enumerate() {
        // The loop's turn on the moved face's development: the region lies
        // to its left when it runs counter-clockwise round the outer loop.
        let mut polygon = Vec::new();
        for c in curves {
            for k in 0..32 {
                let t = c.t0 + (c.t1 - c.t0) * k as f64 / 32.0;
                polygon.push(lifted.top_of(c.at(t)).ok_or(FOLDS)?);
            }
        }
        let area: f64 = (0..polygon.len())
            .map(|i| cross(polygon[i], polygon[(i + 1) % polygon.len()]))
            .sum();
        // Outwards from the region: to the right of a counter-clockwise
        // outer loop, to the left of a counter-clockwise hole.
        let right = if (index == 0) == (area > 0.0) {
            shift
        } else {
            -shift
        };
        let moved: Vec<Moved<'_, '_>> = curves
            .iter()
            .map(|curve| Moved {
                curve,
                lifted: &lifted,
                right,
            })
            .collect();
        let count = moved.len();
        let mut ends = Vec::with_capacity(count);
        for i in 0..count {
            let next = (i + 1) % count;
            ends.push(corner(&moved[i], &moved[next], size).ok_or_else(|| {
                "the tapered profiles' moved edges do not meet at a corner".to_owned()
            })?);
        }
        let mut top = Vec::with_capacity(count);
        for (i, piece) in moved.iter().enumerate() {
            let start = ends[(i + count - 1) % count].1;
            let end = ends[i].0;
            if end - start <= 1e-9 * (piece.curve.t1 - piece.curve.t0) {
                return Err(
                    "the taper closes part of the profiles before their top: use a \
                            smaller depth or a taper angle closer to zero"
                        .to_owned(),
                );
            }
            // Under the moved curve on the face.
            let under = |u: f64| piece.point(u).and_then(|q| lifted.base_of(q));
            for k in 0..=64 {
                under(start + (end - start) * k as f64 / 64.0).ok_or(FOLDS)?;
            }
            let curve = development.curve(
                &|u| under(u).unwrap_or_else(|| piece.curve.at(u)),
                start,
                end,
            );
            top.push(PathCurve {
                name: piece.curve.name.clone(),
                curve,
            });
        }
        tops.push(top);
    }
    Ok(tops)
}
