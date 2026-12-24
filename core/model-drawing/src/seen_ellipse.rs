// SPDX-License-Identifier: MIT
//! A circle or an arc seen tilted: the ellipse, or the part of one, that a
//! view draws for it (mitcad#6148), neither the circle of one seen end on
//! nor the straight line of one seen edge on. A click measures to that
//! outline and the pick is marked along it, exactly. A radius' or a
//! diameter's dimension lies along its long axis, where the circle's
//! diameter is seen at full length ([`SeenEllipse::long_axis`]).
//!
//! A point of it is given by its angle `t` round the circle itself, from
//! the end of the long axis that `across` points to, counter-clockwise in
//! the view: `radius * cos t` along the long axis and `minor * sin t`
//! square to it.

use std::f64::consts::{PI, TAU};

use mitcad_vec3::vec2::{self, perp};
use mitcad_vec3::vec2::{add as add2, dot as dot2, norm as len2, scale as mul2, sub as sub2};

use super::P2;
use super::annotate::{Seen, in_sweep};

/// The steps an arc is searched in for its points nearest a view point
/// before each is worked out: the square of the distance has two lowest
/// places round an ellipse at most, far more than a step apart unless they
/// are nearly one.
const ARC_STEPS: u32 = 16;

/// The most halvings that place a nearest point on an arc: from a step to
/// the last bits of an angle.
const HALVINGS: u32 = 50;

/// A circle or an arc seen tilted, in the view's coordinates (model mm).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeenEllipse {
    pub center: P2,
    /// Its half length along `across`: the circle's true radius.
    pub radius: f64,
    /// The direction of its long axis (unit).
    pub across: P2,
    /// Its half length square to `across`, more than 0.
    pub minor: f64,
    /// An arc's angles, counter-clockwise from the first to the second;
    /// none for a whole circle.
    pub arc: Option<(f64, f64)>,
}

impl SeenEllipse {
    /// Its point at an angle.
    pub fn at(&self, t: f64) -> P2 {
        let (s, c) = t.sin_cos();
        add2(
            self.center,
            add2(
                mul2(self.across, self.radius * c),
                mul2(perp(self.across), self.minor * s),
            ),
        )
    }

    /// The angle of its point nearest a view point: an arc's only where the
    /// arc is, its nearer end beyond it.
    pub fn nearest_angle(&self, q: P2) -> f64 {
        let d = sub2(q, self.center);
        let p = [dot2(d, self.across), dot2(d, perp(self.across))];
        let foot = foot_angle([p[0].abs(), p[1].abs()], self.radius, self.minor);
        let t = match (p[0] < 0.0, p[1] < 0.0) {
            (false, false) => foot,
            (true, false) => PI - foot,
            (true, true) => PI + foot,
            (false, true) => -foot,
        };
        match self.arc {
            Some((start, end)) if !in_sweep(t, start, end) => self.nearest_on_arc(p, start, end),
            _ => t,
        }
    }

    /// Its point nearest a view point.
    pub fn nearest(&self, q: P2) -> P2 {
        self.at(self.nearest_angle(q))
    }

    /// Which way it runs at its point nearest a view point (unit).
    pub fn along(&self, q: P2) -> Option<P2> {
        let (s, c) = self.nearest_angle(q).sin_cos();
        vec2::unit(add2(
            mul2(self.across, -self.radius * s),
            mul2(perp(self.across), self.minor * c),
        ))
    }

    /// How far along an arc its point nearest a view point lies, as a
    /// fraction of its turn from its first end; None for a whole circle.
    pub fn fraction(&self, q: P2) -> Option<f64> {
        let (start, end) = self.arc?;
        let sweep = end - start;
        if sweep <= 1e-12 {
            return None;
        }
        let turned = (self.nearest_angle(q) - start).rem_euclid(TAU);
        // Its first end, a whole turn on.
        let turned = if turned > sweep + 1e-9 { 0.0 } else { turned };
        Some((turned / sweep).clamp(0.0, 1.0))
    }

    /// An arc's point a fraction of the way from its first end, as
    /// [`SeenEllipse::fraction`] measures it; None for a whole circle.
    pub fn at_fraction(&self, t: f64) -> Option<P2> {
        let (start, end) = self.arc?;
        Some(self.at(start + (end - start) * t))
    }

    /// The points of its outline, no chord further than `deflection` (view
    /// mm) from it: an arc's from its first end to its second, a whole
    /// circle's once round, its first point not again at the end.
    pub fn outline(&self, deflection: f64) -> Vec<P2> {
        let (start, sweep) = self.arc.map_or((0.0, TAU), |(s, e)| (s, e - s));
        let step = 2.0 * (1.0 - deflection / self.radius).clamp(0.0, 1.0).acos();
        // At least 32 round a whole circle, at most 720.
        let step = step.clamp(TAU / 720.0, TAU / 32.0);
        let steps = (sweep / step).ceil().max(1.0) as u32;
        let last = if self.arc.is_some() { steps } else { steps - 1 };
        (0..=last)
            .map(|i| self.at(start + sweep * f64::from(i) / f64::from(steps)))
            .collect()
    }

    /// Whether another is drawn on the same outline, within `tolerance`
    /// (view mm), whichever way each runs.
    pub fn same_outline(&self, other: &Self, tolerance: f64) -> bool {
        let near = |p: P2, q: P2| len2(sub2(p, q)) <= tolerance;
        if !near(self.center, other.center)
            || (self.radius - other.radius).abs() > tolerance
            || (self.minor - other.minor).abs() > tolerance
        {
            return false;
        }
        match (self.arc, other.arc) {
            (None, None) => near(self.at(0.0), other.nearest(self.at(0.0))),
            (Some((a0, a1)), Some((b0, b1))) => {
                let (a, b) = ([self.at(a0), self.at(a1)], [other.at(b0), other.at(b1)]);
                near(self.at((a0 + a1) / 2.0), other.at((b0 + b1) / 2.0))
                    && ((near(a[0], b[0]) && near(a[1], b[1]))
                        || (near(a[0], b[1]) && near(a[1], b[0])))
            }
            _ => false,
        }
    }

    /// Its long axis, over as much of it as an arc reaches, as a circle
    /// seen from the side has it ([`Seen::Circle`]): where its radius or
    /// its diameter is dimensioned at its true length.
    pub fn long_axis(&self) -> Seen {
        // An arc's reach by its points as `annotate::arc_points3` has them.
        let arc = self.arc.map(|(start, end)| {
            (0..=32)
                .map(|i| self.radius * (start + (end - start) * f64::from(i) / 32.0).cos())
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
                    (low.min(x), high.max(x))
                })
        });
        Seen::Circle {
            center: self.center,
            radius: self.radius,
            end_on: false,
            across: self.across,
            arc,
        }
    }

    /// The angle of an arc's point nearest `p` (along the long axis and
    /// square to it, from the centre) when the whole ellipse's lies off the
    /// arc: an end, or a point of the arc further off than the whole
    /// ellipse's nearest (across the long axis from it).
    fn nearest_on_arc(&self, p: P2, start: f64, end: f64) -> f64 {
        let off = |t: f64| {
            let (s, c) = t.sin_cos();
            let d = [self.radius * c - p[0], self.minor * s - p[1]];
            // The square of the distance and half its slope.
            let slope = self.minor * c * d[1] - self.radius * s * d[0];
            (dot2(d, d), slope)
        };
        let angle = |i: u32| start + (end - start) * f64::from(i) / f64::from(ARC_STEPS);
        let mut best = (off(start).0, start);
        let mut take = |t: f64| {
            let d = off(t).0;
            if d < best.0 {
                best = (d, t);
            }
        };
        take(end);
        // Between two steps where the distance turns from falling to rising
        // it is lowest: halved to there.
        let mut falls = off(start).1 < 0.0;
        for i in 1..=ARC_STEPS {
            let rises = off(angle(i)).1 >= 0.0;
            if falls && rises {
                let (mut low, mut high) = (angle(i - 1), angle(i));
                for _ in 0..HALVINGS {
                    let middle = (low + high) / 2.0;
                    if off(middle).1 >= 0.0 {
                        high = middle;
                    } else {
                        low = middle;
                    }
                }
                take((low + high) / 2.0);
            }
            falls = !rises;
        }
        best.1
    }
}

/// The angle (0 to a quarter turn) of the point of the ellipse with half
/// axes `a >= b > 0` nearest a point `x, y` of its first quarter.
///
/// The foot of the perpendicular is `a² x / (s + k), b² y / s`, with `k` =
/// `a² - b²` and `s` the one root above 0 of `(a x / (s + k))² + (b y / s)²
/// = 1`. The left side falls and is convex there, so Newton's steps from a
/// start below the root climb to it without passing it.
fn foot_angle([x, y]: P2, a: f64, b: f64) -> f64 {
    let k = (a * a - b * b).max(0.0);
    if y <= 0.0 {
        // On the long axis: square off it while within the reach of the
        // ellipse's centres of curvature, else the axis's end.
        return if a * x < k { (a * x / k).acos() } else { 0.0 };
    }
    let (u, v) = (a * x, b * y);
    // One of the squares is 1 here, so the sum is not less.
    let mut s = v.max(u - k);
    for _ in 0..60 {
        let (p, q) = (u / (s + k), v / s);
        let over = p * p + q * q - 1.0;
        let slope = 2.0 * (p * p / (s + k) + q * q / s);
        let step = over / slope;
        // Not a number, or no step up: there.
        if step.is_nan() || step <= 1e-15 * s {
            break;
        }
        s += step;
    }
    (v / s).atan2(u / (s + k))
}
