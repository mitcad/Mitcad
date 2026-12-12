// SPDX-License-Identifier: MIT
//! General cones and cylinders as a sketch's face (mitcad#4290): faces made
//! of straight lines through one point (a loft from an arc to a point) or
//! all parallel (a surface extruded from an open curve). Such a face
//! unrolls flat without stretching, so a sketch on it keeps its lengths and
//! angles there, as on a cylinder or a cone of revolution.
//!
//! The face's lines are given by a curve across them (`across`, the
//! kernel's [`crate::kernel::FaceRulings`]): a general cone's line through
//! a point `p` of it runs from the apex `A` along `g = (p - A) / |p - A|`;
//! a general cylinder's runs along its direction `d`, through the point `c`
//! of the curve's section (the curve moved along `d` into the plane at
//! right angles to `d` through the sketch's origin). Unrolled, a cone's
//! line turns about the apex by the angle `phi` that `g` has swept along
//! the curve (the length of `g`'s path on the unit sphere), and a
//! cylinder's line moves across by the length `phi` of the section's curve:
//! the sketch point `(x, y)` lies on a cone at the distance
//! `hypot(x, y + rho0)` from the apex on the line at `phi0 + s atan2(x, y +
//! rho0)` (`rho0` the sketch origin's distance from the apex), and on a
//! cylinder at the height `y` along `d` on the line at `phi0 + s x`, `s`
//! the sense in which the sketch's x runs along the curve.
//!
//! `phi` is the integral of the speed of `g` (or `c`) along the curve's
//! parameter, by Gauss-Legendre over a table of equal steps of it; a `phi`
//! is taken back to the parameter by Newton steps within its step of the
//! table. Beyond the curve's ends the face is continued flat, in its
//! tangent plane along its last line (lengths kept there too), so that a
//! sketch reaching over the face's sides still has a place.

use mitcad_vec3::{add, cross, dot, norm, scale, sub, unit};

use crate::curves::{bspline_point, conic_point, helix_point};
use crate::kernel::Curve3;

// The face moved along its normals, unrolled (mitcad#4312).
mod lifted;
pub use lifted::Lifted;

/// Steps of the table of `phi` along the curve.
const STEPS: usize = 512;

/// Gauss-Legendre nodes and weights on [-1, 1], five points.
const GAUSS: [(f64, f64); 5] = [
    (0.0, 0.568_888_888_888_888_9),
    (-0.538_469_310_105_683_1, 0.478_628_670_499_366_5),
    (0.538_469_310_105_683_1, 0.478_628_670_499_366_5),
    (-0.906_179_845_938_664, 0.236_926_885_056_189_1),
    (0.906_179_845_938_664, 0.236_926_885_056_189_1),
];

/// How a face's straight lines run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lines {
    /// Through one point.
    Cone { apex: [f64; 3] },
    /// All along one unit direction, the sketch's y axis.
    Cylinder { direction: [f64; 3] },
}

/// A general cone or cylinder with the sketch's place on it (see the
/// module documentation).
#[derive(Debug, Clone, PartialEq)]
pub struct Ruled {
    pub lines: Lines,
    /// The curve across the lines, over the parameters `t0` to `t1`.
    across: Curve3,
    t0: f64,
    t1: f64,
    /// `phi` at each of the `STEPS + 1` equal steps of the parameter.
    table: Vec<f64>,
    /// A cylinder's section plane passes through it (the sketch's origin).
    section: [f64; 3],
    /// `phi` of the sketch's origin's line, and its distance from a cone's
    /// apex.
    phi0: f64,
    rho0: f64,
    /// +1 when the sketch's x runs where `phi` grows, else -1.
    sense: f64,
    /// +1 when `g × g'` (a cylinder's `c' × d`) points out of the material.
    side: f64,
    /// The curve closes on itself: `phi` goes round.
    closed: bool,
    /// A size for tolerances, at least 1 mm.
    pub size: f64,
    /// The body and the face (by its name now) the sketch lies on, which
    /// the kernel builds on ([`crate::kernel::Kernel::face_emboss`]); set by
    /// [`super::Development::ruled`].
    pub face: Option<(crate::ids::BodyUid, crate::topo::FaceName)>,
}

/// A point of the curve at a parameter (as `super::parametrised` reads
/// it); the point itself for a point.
fn curve_point(curve: &Curve3, t: f64) -> [f64; 3] {
    match curve {
        Curve3::Point(p) => *p,
        Curve3::Line { start, end } => std::array::from_fn(|i| start[i] + (end[i] - start[i]) * t),
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            ..
        } => conic_point(*center, *normal, *x_axis, (*major, *minor), t),
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => bspline_point(*degree as usize, poles, weights, knots, t),
        Curve3::Helix {
            center,
            axis,
            x_axis,
            radius,
            pitch,
            ..
        } => helix_point(*center, *axis, *x_axis, (*radius, *pitch), t),
    }
}

/// Where a sketch lies on a [`Ruled`] face: its origin, its y axis (along
/// the face's line there) and the outward normal there.
pub type Place = [[f64; 3]; 3];

impl Ruled {
    /// The general cone or cylinder of `lines` across `across`, the
    /// sketch's origin on the line nearest to `point` (at `point`'s
    /// distance from a cone's apex along it, in `point`'s section plane on
    /// a cylinder), the material on the side `normal` points away from.
    /// With the place of the origin, the unit line direction there (the
    /// sketch's y axis) and the outward normal there. None for a curve of
    /// no parameter range or length, an origin at the apex, a normal along
    /// the lines or a cylinder's curve along its direction.
    pub fn new(
        lines: Lines,
        across: Curve3,
        point: [f64; 3],
        normal: [f64; 3],
    ) -> Option<(Self, Place)> {
        let (_, t0, t1) = super::parametrised(&across)?;
        if !(t0.is_finite() && t1.is_finite() && t1 > t0) {
            return None;
        }
        let lines = match lines {
            Lines::Cone { apex } => Lines::Cone { apex },
            Lines::Cylinder { direction } => Lines::Cylinder {
                direction: unit(direction)?,
            },
        };
        let start = curve_point(&across, t0);
        let end = curve_point(&across, t1);
        let mut size: f64 = 1.0;
        for k in 0..=16 {
            let p = curve_point(&across, t0 + (t1 - t0) * k as f64 / 16.0);
            size = size.max(norm(sub(p, point)));
        }
        let closed = norm(sub(start, end)) <= 1e-9 * size;
        let mut ruled = Self {
            lines,
            across,
            t0,
            t1,
            table: Vec::new(),
            section: point,
            phi0: 0.0,
            rho0: 0.0,
            sense: 1.0,
            side: 1.0,
            closed,
            size,
            face: None,
        };
        let mut table = Vec::with_capacity(STEPS + 1);
        let mut phi = 0.0;
        table.push(phi);
        for k in 0..STEPS {
            phi += ruled.integral(ruled.node(k), ruled.node(k + 1));
            table.push(phi);
        }
        if !(phi.is_finite() && phi > 1e-12) {
            return None;
        }
        ruled.table = table;
        // The origin's line: the one nearest to the point.
        let t = ruled.nearest(point)?;
        let (direction, tangent) = (ruled.line(t)?, ruled.tangent(t)?);
        let geometric = unit(match ruled.lines {
            Lines::Cone { .. } => cross(direction, tangent),
            Lines::Cylinder { direction: d } => cross(tangent, d),
        })?;
        ruled.side = if dot(geometric, normal) < 0.0 {
            -1.0
        } else {
            1.0
        };
        let outward = scale(geometric, ruled.side);
        ruled.phi0 = ruled.phi(t);
        let origin = match ruled.lines {
            Lines::Cone { apex } => {
                ruled.rho0 = dot(sub(point, apex), direction);
                if ruled.rho0 <= 1e-9 * size {
                    return None;
                }
                add(apex, scale(direction, ruled.rho0))
            }
            Lines::Cylinder { .. } => ruled.section_point(t),
        };
        // x = y × normal, as on a cylinder of revolution.
        let x_axis = cross(direction, outward);
        ruled.sense = if dot(x_axis, tangent) < 0.0 {
            -1.0
        } else {
            1.0
        };
        Some((ruled, [origin, direction, outward]))
    }

    /// The parameter at step `k` of the table.
    fn node(&self, k: usize) -> f64 {
        self.t0 + (self.t1 - self.t0) * k as f64 / STEPS as f64
    }

    /// The curve's point at `t`, moved into a cylinder's section plane.
    fn section_point(&self, t: f64) -> [f64; 3] {
        let p = curve_point(&self.across, t);
        match self.lines {
            Lines::Cone { .. } => p,
            Lines::Cylinder { direction } => {
                sub(p, scale(direction, dot(sub(p, self.section), direction)))
            }
        }
    }

    /// The unit direction of a cone's line at `t` (from the apex), or a
    /// cylinder's direction. None at the apex.
    fn line(&self, t: f64) -> Option<[f64; 3]> {
        match self.lines {
            Lines::Cone { apex } => unit(sub(curve_point(&self.across, t), apex)),
            Lines::Cylinder { direction } => Some(direction),
        }
    }

    /// What `phi` measures at `t`: a cone's line direction, a cylinder's
    /// section point.
    fn traced(&self, t: f64) -> [f64; 3] {
        match self.lines {
            Lines::Cone { apex } => {
                unit(sub(curve_point(&self.across, t), apex)).unwrap_or([0.0, 0.0, 0.0])
            }
            Lines::Cylinder { .. } => self.section_point(t),
        }
    }

    /// The derivative of `traced` by the parameter (central differences,
    /// one-sided at the ends).
    fn velocity(&self, t: f64) -> [f64; 3] {
        let h = 1e-6 * (self.t1 - self.t0);
        let a = (t - h).max(self.t0);
        let b = (t + h).min(self.t1);
        scale(sub(self.traced(b), self.traced(a)), 1.0 / (b - a))
    }

    /// The unit direction in which `traced` moves at `t`.
    fn tangent(&self, t: f64) -> Option<[f64; 3]> {
        unit(self.velocity(t))
    }

    /// What `traced` is at the curve's end `end` and the unit direction it
    /// moves in there, made exactly square to a cone's line (the one-sided
    /// difference at an end is not), so that the flat continuation beyond
    /// the end and its inverse agree.
    fn end_frame(&self, end: f64) -> Option<([f64; 3], [f64; 3])> {
        let here = self.traced(end);
        let along = self.tangent(end)?;
        let along = match self.lines {
            Lines::Cone { .. } => unit(sub(along, scale(here, dot(along, here))))?,
            Lines::Cylinder { .. } => along,
        };
        Some((here, along))
    }

    /// `phi` from `a` to `b` (Gauss-Legendre).
    fn integral(&self, a: f64, b: f64) -> f64 {
        let (mid, half) = ((a + b) / 2.0, (b - a) / 2.0);
        GAUSS
            .iter()
            .map(|(x, w)| w * norm(self.velocity(mid + half * x)))
            .sum::<f64>()
            * half
    }

    /// The whole `phi` along the curve.
    fn total(&self) -> f64 {
        *self.table.last().unwrap_or(&0.0)
    }

    /// `phi` at the parameter `t` (within the curve's range).
    fn phi(&self, t: f64) -> f64 {
        let t = t.clamp(self.t0, self.t1);
        let k = (((t - self.t0) / (self.t1 - self.t0)) * STEPS as f64)
            .floor()
            .clamp(0.0, (STEPS - 1) as f64) as usize;
        self.table[k] + self.integral(self.node(k), t)
    }

    /// The parameter where `phi` (within 0 and the total) is reached.
    fn parameter(&self, phi: f64) -> f64 {
        let k = self
            .table
            .partition_point(|p| *p <= phi)
            .saturating_sub(1)
            .min(STEPS - 1);
        let (a, b) = (self.node(k), self.node(k + 1));
        let (pa, pb) = (self.table[k], self.table[k + 1]);
        let mut t = if pb > pa {
            a + (b - a) * (phi - pa) / (pb - pa)
        } else {
            a
        };
        for _ in 0..12 {
            let miss = self.phi(t) - phi;
            if miss.abs() <= 1e-14 * self.total().max(1.0) {
                break;
            }
            let speed = norm(self.velocity(t));
            if speed <= 1e-300 {
                break;
            }
            t = (t - miss / speed).clamp(a, b);
        }
        t
    }

    /// `phi` taken round a closed curve into its range.
    fn wrapped(&self, phi: f64) -> f64 {
        if self.closed {
            phi.rem_euclid(self.total())
        } else {
            phi
        }
    }

    /// What `traced` is at `phi`, and the unit direction it moves in:
    /// beyond the curve's ends continued flat along its last line.
    fn at_phi(&self, phi: f64) -> ([f64; 3], [f64; 3]) {
        let phi = self.wrapped(phi);
        let total = self.total();
        let (end, beyond) = if phi < 0.0 {
            (self.t0, phi)
        } else if phi > total {
            (self.t1, phi - total)
        } else {
            let t = self.parameter(phi);
            return (self.traced(t), self.tangent(t).unwrap_or([0.0, 0.0, 0.0]));
        };
        let (here, along) = self
            .end_frame(end)
            .unwrap_or((self.traced(end), [0.0, 0.0, 0.0]));
        match self.lines {
            // Turned in the tangent plane along the end line.
            Lines::Cone { .. } => {
                let g = add(scale(here, beyond.cos()), scale(along, beyond.sin()));
                let moving = add(scale(here, -beyond.sin()), scale(along, beyond.cos()));
                (g, moving)
            }
            Lines::Cylinder { .. } => (add(here, scale(along, beyond)), along),
        }
    }

    /// The point of the face at the sketch point `p`.
    pub fn point(&self, [x, y]: [f64; 2]) -> [f64; 3] {
        match self.lines {
            Lines::Cone { apex } => {
                let u = y + self.rho0;
                let rho = x.hypot(u);
                let (g, _) = self.at_phi(self.phi0 + self.sense * x.atan2(u));
                add(apex, scale(g, rho))
            }
            Lines::Cylinder { direction } => {
                let (c, _) = self.at_phi(self.phi0 + self.sense * x);
                add(c, scale(direction, y))
            }
        }
    }

    /// The face's unit normal out of the material at the sketch point `p`.
    pub fn normal(&self, [x, y]: [f64; 2]) -> [f64; 3] {
        let normal = match self.lines {
            Lines::Cone { .. } => {
                let (g, moving) = self.at_phi(self.phi0 + self.sense * x.atan2(y + self.rho0));
                cross(g, moving)
            }
            Lines::Cylinder { direction } => {
                let (_, moving) = self.at_phi(self.phi0 + self.sense * x);
                cross(moving, direction)
            }
        };
        scale(unit(normal).unwrap_or(normal), self.side)
    }

    /// The parameter of the line nearest to `point`: a cone's line whose
    /// direction is nearest to the point's from the apex, a cylinder's
    /// section point nearest to the point's. The table's best step, then
    /// the root of the distance's derivative about it by bisection (or the
    /// better end of the steps about it). None at the apex.
    fn nearest(&self, point: [f64; 3]) -> Option<f64> {
        // What the traced point should come nearest to: a cone's unit
        // direction to the point, a cylinder's point in the section plane.
        let target = match self.lines {
            Lines::Cone { apex } => unit(sub(point, apex))?,
            Lines::Cylinder { direction } => sub(
                point,
                scale(direction, dot(sub(point, self.section), direction)),
            ),
        };
        let miss = |t: f64| norm(sub(self.traced(t), target));
        // The derivative of half the squared miss, up to its sign: the
        // velocity against the way from the traced point to the target.
        let slope = |t: f64| dot(self.velocity(t), sub(self.traced(t), target));
        let best = (0..=STEPS)
            .min_by(|a, b| miss(self.node(*a)).total_cmp(&miss(self.node(*b))))
            .unwrap_or(0);
        let (mut a, mut b) = (
            self.node(best.saturating_sub(1)),
            self.node((best + 1).min(STEPS)),
        );
        let (low, high) = (slope(a), slope(b));
        if low >= 0.0 || high <= 0.0 {
            // No turn inside: the nearer of the two ends of the steps.
            return Some(if miss(a) <= miss(b) { a } else { b });
        }
        for _ in 0..100 {
            let m = (a + b) / 2.0;
            if slope(m) < 0.0 {
                a = m;
            } else {
                b = m;
            }
        }
        Some((a + b) / 2.0)
    }

    /// The `phi` of the line nearest to `point`, past the curve's ends
    /// where the point lies beyond them in the flat continuation.
    fn phi_of(&self, point: [f64; 3]) -> Option<f64> {
        let t = self.nearest(point)?;
        let phi = self.phi(t);
        let at_end = |end: f64| (t - end).abs() <= 1e-9 * (self.t1 - self.t0);
        if self.closed || !(at_end(self.t0) || at_end(self.t1)) {
            return Some(phi);
        }
        let end = if at_end(self.t0) { self.t0 } else { self.t1 };
        let (here, along) = self.end_frame(end)?;
        let beyond = match self.lines {
            Lines::Cone { apex } => {
                let v = sub(point, apex);
                dot(v, along).atan2(dot(v, here))
            }
            Lines::Cylinder { direction } => {
                let flat = sub(
                    point,
                    scale(direction, dot(sub(point, self.section), direction)),
                );
                dot(sub(flat, here), along)
            }
        };
        Some(if end == self.t0 && beyond < 0.0 {
            beyond
        } else if end == self.t1 && beyond > 0.0 {
            self.total() + beyond
        } else {
            phi
        })
    }

    /// The sketch point of the face's point nearest to `point`, on a closed
    /// face's turn nearest to `near` (the sketch's origin when None). None
    /// on a cone's far side beyond its apex.
    pub fn sketch_point_of(&self, point: [f64; 3], near: Option<[f64; 2]>) -> Option<[f64; 2]> {
        let phi = self.phi_of(point)?;
        let mut turn = self.sense * (phi - self.phi0);
        if self.closed {
            let total = self.total();
            let target = match (near, self.lines) {
                (Some([x, y]), Lines::Cone { .. }) => x.atan2(y + self.rho0),
                (Some([x, _]), Lines::Cylinder { .. }) => x,
                (None, _) => 0.0,
            };
            turn += total * ((target - turn) / total).round();
        }
        match self.lines {
            Lines::Cone { apex } => {
                let (g, _) = self.at_phi(phi);
                let rho = dot(sub(point, apex), g);
                if rho < 0.0 {
                    return None;
                }
                Some([rho * turn.sin(), rho * turn.cos() - self.rho0])
            }
            Lines::Cylinder { direction } => Some([turn, dot(sub(point, self.section), direction)]),
        }
    }

    /// Where the ray from `origin` along `direction` meets the face's
    /// surface over the curve's range, ahead of it: the distances along the
    /// ray (in units of `direction`'s length) with the face's points there.
    pub fn ray_hits(&self, origin: [f64; 3], direction: [f64; 3]) -> Vec<(f64, [f64; 3])> {
        // The lines the ray's plane holds: a cone's plane through the apex
        // and the ray, a cylinder's along the lines through the ray.
        let (normal, base) = match self.lines {
            Lines::Cone { apex } => (cross(sub(origin, apex), direction), apex),
            Lines::Cylinder { direction: d } => (cross(direction, d), origin),
        };
        let Some(normal) = unit(normal) else {
            return Vec::new();
        };
        let side = |t: f64| -> f64 {
            match self.lines {
                Lines::Cone { .. } => dot(self.traced(t), normal),
                Lines::Cylinder { .. } => dot(sub(self.section_point(t), base), normal),
            }
        };
        let mut found = Vec::new();
        let mut before = side(self.t0);
        for k in 1..=STEPS {
            let (mut a, mut b) = (self.node(k - 1), self.node(k));
            let after = side(b);
            if before == 0.0 || before.signum() != after.signum() {
                let mut low = before;
                for _ in 0..60 {
                    let m = (a + b) / 2.0;
                    let value = side(m);
                    if (value < 0.0) == (low < 0.0) {
                        a = m;
                        low = value;
                    } else {
                        b = m;
                    }
                }
                found.push((a + b) / 2.0);
            }
            before = after;
        }
        let mut hits = Vec::new();
        for t in found {
            // The ray against the line through the curve's point at t.
            let (foot, along) = match self.lines {
                Lines::Cone { apex } => (apex, self.traced(t)),
                Lines::Cylinder { direction: d } => (self.section_point(t), d),
            };
            // foot + r along = origin + s direction, least squares.
            let w = sub(origin, foot);
            let (aa, ad, dd) = (
                dot(along, along),
                dot(along, direction),
                dot(direction, direction),
            );
            let det = ad * ad - aa * dd;
            if det.abs() <= 1e-14 * aa * dd {
                continue;
            }
            let (wa, wd) = (dot(w, along), dot(w, direction));
            let r = (ad * wd - dd * wa) / det;
            let s = (aa * wd - ad * wa) / det;
            if s < 0.0 || (matches!(self.lines, Lines::Cone { .. }) && r < 0.0) {
                continue;
            }
            hits.push((s, add(origin, scale(direction, s))));
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        hits.dedup_by(|a, b| (a.0 - b.0).abs() <= 1e-12 * self.size);
        hits
    }

    /// Whether the sketch's line from `a` to `b` runs along one of the
    /// face's straight lines (through a cone's apex image, or straight up a
    /// cylinder's sketch), so that it is a straight line on the face too.
    pub fn along_a_line(&self, a: [f64; 2], b: [f64; 2]) -> bool {
        let tiny = 1e-12 * self.size;
        match self.lines {
            Lines::Cone { .. } => {
                let (ua, ub) = ([a[0], a[1] + self.rho0], [b[0], b[1] + self.rho0]);
                (ua[0] * ub[1] - ua[1] * ub[0]).abs() <= tiny * self.size
                    && ua[0] * ub[0] + ua[1] * ub[1] >= 0.0
            }
            Lines::Cylinder { .. } => (a[0] - b[0]).abs() <= tiny,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An ellipse of half axes 20 and 10 about the origin in the XY plane.
    pub(super) fn ellipse(to: f64) -> Curve3 {
        Curve3::Conic {
            center: [0.0, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 20.0,
            minor: 10.0,
            start: 0.0,
            end: to,
            closed: false,
        }
    }

    fn chord(a: [f64; 3], b: [f64; 3]) -> f64 {
        norm(sub(a, b))
    }

    /// The length of the face's curve of the sketch's straight line from a
    /// to b, by chords.
    fn length(ruled: &Ruled, a: [f64; 2], b: [f64; 2]) -> f64 {
        let n = 4000;
        let at = |k: usize| {
            let f = k as f64 / n as f64;
            ruled.point([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f])
        };
        (1..=n).map(|k| chord(at(k - 1), at(k))).sum()
    }

    /// An oblique cone: the apex (5, 0, 30) over half of the ellipse, the
    /// sketch's origin halfway up its line through (0, 10, 0).
    pub(super) fn oblique_cone() -> (Ruled, Place) {
        let apex = [5.0, 0.0, 30.0];
        let foot = [0.0, 10.0, 0.0];
        let point = scale(add(apex, foot), 0.5);
        // Out of the cone, away from its inside (towards +Y there).
        Ruled::new(
            Lines::Cone { apex },
            ellipse(std::f64::consts::PI),
            point,
            [0.0, 1.0, 0.3],
        )
        .expect("a general cone")
    }

    #[test]
    fn an_oblique_cone_keeps_lengths_and_angles() {
        let (cone, [origin, y, normal]) = oblique_cone();
        // The origin halfway up the line through (0, 10, 0).
        assert!(chord(cone.point([0.0, 0.0]), origin) < 1e-9);
        assert!(chord(origin, [2.5, 5.0, 15.0]) < 1e-6, "{origin:?}");
        assert!(dot(y, normal).abs() < 1e-9);
        // Lines of the sketch keep their length on the face, along the
        // face's lines and across them.
        for (a, b) in [
            ([0.0, 0.0], [0.0, 8.0]),
            ([-4.0, 1.0], [5.0, 3.0]),
            ([3.0, -6.0], [-2.0, 7.0]),
        ] {
            let want = f64::hypot(b[0] - a[0], b[1] - a[1]);
            let got = length(&cone, a, b);
            assert!((got - want).abs() < 1e-5, "{a:?} {b:?}: {got} {want}");
        }
        // Each point goes back to its sketch point.
        for p in [[0.0, 0.0], [4.0, -3.0], [-6.0, 9.0]] {
            let back = cone.sketch_point_of(cone.point(p), None).unwrap();
            assert!(
                (back[0] - p[0]).abs() < 1e-7 && (back[1] - p[1]).abs() < 1e-7,
                "{p:?} {back:?}"
            );
        }
        // The normal is at right angles to the face's line and points out.
        let n = cone.normal([2.0, 3.0]);
        let along = unit(sub(cone.point([2.0, 3.0]), [5.0, 0.0, 30.0])).unwrap();
        assert!(dot(n, along).abs() < 1e-9);
        assert!(dot(cone.normal([0.0, 0.0]), normal) > 1.0 - 1e-9);
        // A sketch line through the apex's image is one of the face's lines.
        assert!(cone.along_a_line([0.0, 2.0], [0.0, 9.0]));
        assert!(!cone.along_a_line([0.0, 2.0], [1.0, 9.0]));
    }

    #[test]
    fn a_cone_continues_flat_beyond_its_curve() {
        let (cone, ..) = oblique_cone();
        // Far to the sides, past the half ellipse's ends: still the same
        // lengths, and back again.
        let (a, b) = ([-60.0, 2.0], [60.0, 2.0]);
        let got = length(&cone, a, b);
        assert!((got - 120.0).abs() < 1e-4, "{got}");
        for p in [[-50.0, 1.0], [45.0, 4.0]] {
            let back = cone.sketch_point_of(cone.point(p), None).unwrap();
            assert!(
                (back[0] - p[0]).abs() < 1e-6 && (back[1] - p[1]).abs() < 1e-6,
                "{p:?} {back:?}"
            );
        }
    }

    #[test]
    fn a_general_cylinder_unrolls_across_its_lines() {
        // The ellipse's half extruded along a slanted direction.
        let direction = [0.2, 0.0, 1.0];
        let (cylinder, [origin, y, normal]) = Ruled::new(
            Lines::Cylinder { direction },
            ellipse(std::f64::consts::PI),
            [0.0, 10.0, 0.0],
            [0.0, 1.0, 0.0],
        )
        .expect("a general cylinder");
        assert!(chord(origin, cylinder.point([0.0, 0.0])) < 1e-9);
        assert!(dot(y, unit(direction).unwrap()) > 1.0 - 1e-12);
        assert!(dot(y, normal).abs() < 1e-9);
        for (a, b) in [([0.0, 0.0], [0.0, 12.0]), ([-7.0, 1.0], [6.0, 5.0])] {
            let want = f64::hypot(b[0] - a[0], b[1] - a[1]);
            let got = length(&cylinder, a, b);
            assert!((got - want).abs() < 1e-5, "{a:?} {b:?}: {got} {want}");
        }
        let p = [5.0, 7.0];
        let back = cylinder.sketch_point_of(cylinder.point(p), None).unwrap();
        assert!(
            (back[0] - p[0]).abs() < 1e-7 && (back[1] - p[1]).abs() < 1e-7,
            "{back:?}"
        );
        assert!(cylinder.along_a_line([3.0, 0.0], [3.0, 9.0]));
        // A ray from outside down onto the face hits it where it was aimed.
        let target = cylinder.point([4.0, 6.0]);
        let from = add(target, scale(cylinder.normal([4.0, 6.0]), 30.0));
        let hits = cylinder.ray_hits(from, scale(cylinder.normal([4.0, 6.0]), -1.0));
        assert!(!hits.is_empty());
        assert!(chord(hits[0].1, target) < 1e-6, "{hits:?}");
        assert!((hits[0].0 - 30.0).abs() < 1e-6);
    }
}
